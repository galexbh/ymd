//! Download queue. Owner: B.
//!
//! - bounded concurrency: a FIFO queue plus a scheduler (`pump`) that starts jobs while fewer
//!   than `limit` are running; `set_concurrency` resizes the limit and starts queued jobs;
//! - scheduled start (`set_start_at`, in memory only): `pump` starts nothing before that
//!   instant; a timer clears it then and pumps. A newer schedule (or a clear) supersedes the
//!   running timer through a generation counter;
//! - one yt-dlp child per job; stdout **and** stderr are parsed with `ytdlp::progress` (yt-dlp
//!   writes postprocessor progress to stderr in quiet mode), the last non-marker stderr lines are
//!   kept for error classification;
//! - `Job` updates go to the `JobEnv` throttled to ~4/s per job; stage changes, title / file /
//!   playlist-item changes and terminal states are always sent. They go out with the list held:
//!   otherwise a row could be announced after it was removed, or as queued once it runs;
//! - cancel kills the process tree (`process::kill_tree`) and removes the job's tmp dir (where
//!   yt-dlp keeps `*.part` / `*.ytdl` files because of `-P temp:`);
//! - pause kills it too, but keeps the tmp dir, the pending row and the entry with its secrets;
//!   `unpause` puts the job back at the front of the queue, and yt-dlp continues from its
//!   `.part` files. A paused job holds no slot. Before yt-dlp starts again in a folder it was
//!   killed in, `tmp::prepare` removes what it would take for finished files;
//! - retry re-enqueues a terminal job with the same request (new id and seq);
//! - transient secrets in `EnqueueRequest` (video password / 2FA) stay in this in-memory map
//!   only while the job is queued, running or paused; they are never copied into `Job`, emitted,
//!   persisted or logged, and they are dropped when the job ends (so a retry of such a job
//!   fails with `LoginRequired`: the link has to be added again with the secret);
//! - ymd can stay in the tray for days: only the newest [`MAX_FINISHED_JOBS`] finished jobs
//!   are kept in the list, older ones are evicted (`JobEnv::removed`). Output lines are capped
//!   at [`MAX_LINE_BYTES`] and error details at [`errors::MAX_DETAIL_BYTES`];
//! - a panic while a job runs still ends it as `Error` and frees its slot (`RunGuard`);
//! - every queued job is also saved as a `PendingJob` (`JobEnv::pending_save`) and forgotten
//!   when it ends. When ymd exits (`shutdown`), running jobs are killed but keep their row and
//!   their `tmp/<id>` dir, so `resume` can start them again with the same id and yt-dlp
//!   continues from its `.part` files;
//! - each running job is a `job{id, preset, kind}` tracing span; a stage change logs how long
//!   the previous stage took (`stage finished`) and the end logs the outcome and `ErrorCode`
//!   (`job finished`). The URL and the argv are never logged.
//!
//! This file is the queue; [`run`] is one download from start to end, [`output`] splits what
//! yt-dlp prints into lines, and [`crate::tmp`] looks after the jobs' folders.

use crate::deps::Tools;
use crate::history::albums::{AlbumName, Placed};
use crate::model::{
    AlbumChoice, CommandError, EnqueueRequest, ErrorCode, Job, JobId, JobStage, MediaKind,
    PendingJob, Preset, Settings,
};
use crate::settings;
use crate::tmp::sweep_orphan_tmp;
use crate::ytdlp::progress::SavedFile;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

mod names;
mod output;
mod run;

/// Minimum time between two throttled progress emissions of the same job (≤ 4/s).
pub const EMIT_INTERVAL: Duration = Duration::from_millis(250);
/// stderr lines kept for the error detail / classification.
pub const STDERR_TAIL: usize = 50;
/// Finished (done, canceled, failed) jobs kept in the list; older ones are evicted.
pub const MAX_FINISHED_JOBS: usize = 200;
/// Longest output line kept from yt-dlp / ffmpeg / aria2c; the rest of a longer line is dropped.
pub const MAX_LINE_BYTES: usize = 8 * 1024;
/// The same for the lines ymd asks for (`YMD_…`). They carry titles and paths, in which each
/// character can take twelve bytes, and without the one of its file a download has no entry.
pub const MAX_OWN_LINE_BYTES: usize = 256 * 1024;

/// Everything a job needs from the outside world; faked in tests.
pub trait JobEnv: Send + Sync + 'static {
    fn settings(&self) -> Arc<Settings>;
    /// Async because it may detect tools on disk.
    fn tools(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Tools> + Send + '_>>;
    /// Auth argv for this request (cookies, netrc-cmd, transient video password / 2FA).
    fn auth_args(&self, req: &EnqueueRequest) -> Vec<String>;
    fn tmp_dir(&self) -> PathBuf;
    fn archive_file(&self) -> PathBuf;
    /// Every state change (throttled for progress). This one, `schedule_changed` and `removed`
    /// are called with the list held: they must not wait for anything nor call the queue.
    fn emit(&self, job: &Job);
    /// A file is in its final place: record it. Once per file, so a playlist that fails or is
    /// canceled halfway keeps the ones it saved. An error means that it has no entry. It goes in
    /// `album` too, and the answer is what the download goes on with. May block (SQLite).
    fn saved(
        &self,
        job: &Job,
        preset: &Preset,
        file: &SavedFile,
        album: Option<&AlbumChoice>,
    ) -> anyhow::Result<Placed>;
    /// Whether this file is already recorded: one from an earlier download keeps its name. May
    /// block (SQLite).
    fn is_filed(&self, path: &str) -> bool;
    /// First accession number of this session (numbers continue across sessions).
    fn first_seq(&self) -> u64 {
        1
    }
    /// The scheduled queue start changed (RFC 3339, UTC; `None` = the queue runs freely).
    fn schedule_changed(&self, _start_at: Option<&str>) {}
    /// A job was queued: remember it so it can be resumed after a restart.
    fn pending_save(&self, _pending: &PendingJob) {}
    /// A job ended (or was removed): forget it.
    fn pending_delete(&self, _id: &JobId) {}
    /// A finished job left the list on its own (evicted beyond [`MAX_FINISHED_JOBS`]).
    fn removed(&self, _id: &JobId) {}
}

/// Whether the request carries a video password or a 2FA code.
fn has_secret(req: &EnqueueRequest) -> bool {
    let given = |s: &Option<String>| s.as_deref().is_some_and(|v| !v.is_empty());
    given(&req.video_password) || given(&req.twofactor)
}

/// The row that lets `job` be resumed later. Secrets are never copied, only flagged.
pub fn pending_of(job: &Job, req: &EnqueueRequest) -> PendingJob {
    PendingJob {
        id: job.id,
        seq: job.seq,
        url: job.url.clone(),
        preset_id: job.preset_id.clone(),
        playlist_items: req.playlist_items.clone(),
        output_dir: job.output_dir.clone(),
        title: job.title.clone(),
        thumbnail: job.thumbnail.clone(),
        kind: job.kind,
        created_at: job.created_at.clone(),
        needs_secret: has_secret(req),
        clip: req.clip,
        album: req.album.clone(),
    }
}

/// Checks a requested time range: finite, `0 <= start < end`, and a single video only.
pub fn validate_clip(req: &EnqueueRequest) -> Result<(), CommandError> {
    let Some(clip) = req.clip else {
        return Ok(());
    };
    if req.playlist_items.is_some() {
        return Err(CommandError::new(
            ErrorCode::Unknown,
            "a time range can only be downloaded from a single video, not a playlist",
        ));
    }
    let ok = clip.start.is_finite() && clip.end.is_finite() && clip.start >= 0.0;
    if !ok || clip.start >= clip.end {
        return Err(CommandError::new(
            ErrorCode::Unknown,
            format!(
                "invalid time range {}-{}: start must be at least 0 and before the end",
                clip.start, clip.end
            ),
        ));
    }
    Ok(())
}

/// Longest single sleep of the schedule timer: the wall clock is re-read after each one, so a
/// computer that slept through the scheduled time still starts the queue promptly.
const SCHEDULE_TICK: Duration = Duration::from_secs(30);

fn rfc3339(t: chrono::DateTime<chrono::Utc>) -> String {
    t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Why a running job was told to stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    Pause,
    Cancel,
}

struct Entry {
    job: Job,
    /// Shared with the running job rather than copied: it can hold a password.
    req: Arc<EnqueueRequest>,
    /// Wakes the running job up when `stop` is set.
    stopped: Arc<Notify>,
    stop: Option<Stop>,
    last_emit: Option<Instant>,
    /// When the job left the queue and when its current stage began (for the logs).
    started: Option<Instant>,
    stage_since: Option<Instant>,
    /// Order in which jobs reached a terminal state (eviction drops the lowest first).
    finished_tick: u64,
    /// A video password / 2FA code was given and dropped when the job ended.
    secret_dropped: bool,
    /// Videos with a file but no entry in the catalog (`Job::not_filed`). Resuming a playlist
    /// tries them again.
    unfiled: Vec<String>,
}

impl Entry {
    /// Tells the running job to stop. Canceling wins over pausing.
    fn request_stop(&mut self, why: Stop) {
        if self.stop != Some(Stop::Cancel) {
            self.stop = Some(why);
        }
        self.stopped.notify_one();
    }

    /// The job stops here until it is resumed.
    fn pause(&mut self) {
        self.job.stage = JobStage::Paused;
        self.job.speed = None;
        self.job.eta = None;
        self.last_emit = Some(Instant::now());
    }

    /// Back to the queue, with nothing left of the stop that paused it.
    fn unpause(&mut self) {
        self.job.stage = JobStage::Queued;
        self.stop = None;
        self.stopped = Arc::default();
    }

    /// The job reached a terminal state: forget its transient secrets.
    fn ended(&mut self, tick: u64) {
        self.finished_tick = tick;
        if has_secret(&self.req) {
            self.secret_dropped = true;
            let req = Arc::make_mut(&mut self.req);
            req.video_password = None;
            req.twofactor = None;
        }
    }
}

#[derive(Default)]
struct Inner {
    jobs: HashMap<JobId, Entry>,
    queue: VecDeque<JobId>,
    running: usize,
    /// Read lazily from settings: `JobManager::new` runs before the app state exists.
    limit: Option<usize>,
    next_seq: Option<u64>,
    /// Queued jobs wait until this instant (`None` = start as soon as a slot is free).
    start_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Bumped on every `set_start_at`; a timer whose generation is stale does nothing.
    schedule_gen: u64,
    /// Bumped each time a job ends (see `Entry::finished_tick`).
    finish_counter: u64,
    /// Job tmp dirs that could not be deleted yet (Windows handles); retried by `sweep_tmp`.
    leftovers: Vec<PathBuf>,
    /// ymd is quitting: stop starting jobs, keep the tmp dirs and rows of interrupted ones.
    exiting: bool,
}

impl Inner {
    /// Marks `id` as ended now (order for eviction) and drops its secrets.
    fn end(&mut self, id: &JobId) {
        self.finish_counter += 1;
        let tick = self.finish_counter;
        if let Some(e) = self.jobs.get_mut(id) {
            e.ended(tick);
        }
    }

    /// Drops the oldest finished jobs beyond [`MAX_FINISHED_JOBS`]; active ones are never
    /// touched. Returns the evicted ids.
    fn evict_finished(&mut self) -> Vec<JobId> {
        let mut done: Vec<(u64, JobId)> = self
            .jobs
            .values()
            .filter(|e| e.job.stage.is_terminal())
            .map(|e| (e.finished_tick, e.job.id))
            .collect();
        if done.len() <= MAX_FINISHED_JOBS {
            return Vec::new();
        }
        done.sort();
        let extra = done.len() - MAX_FINISHED_JOBS;
        done.into_iter()
            .take(extra)
            .map(|(_, id)| {
                self.jobs.remove(&id);
                id
            })
            .collect()
    }
}

/// What a resumed download keeps from the session that left it unfinished.
struct Resumed {
    id: JobId,
    seq: u64,
    created_at: String,
}

pub struct JobManager {
    env: Arc<dyn JobEnv>,
    inner: Mutex<Inner>,
    me: Weak<JobManager>,
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn cmd_err(code: ErrorCode, detail: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(CommandError::new(code, detail))
}

/// Request override → preset folder → per-kind default.
pub fn resolve_output_dir(req: &EnqueueRequest, preset: &Preset, settings: &Settings) -> String {
    let pick = |v: Option<&String>| v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    pick(req.output_dir.as_ref())
        .or_else(|| pick(preset.output_dir.as_ref()))
        .unwrap_or_else(|| match preset.kind {
            MediaKind::Video => settings.video_dir.clone(),
            MediaKind::Audio => settings.audio_dir.clone(),
        })
}

impl JobManager {
    pub fn new(env: Arc<dyn JobEnv>) -> Arc<Self> {
        Arc::new_cyclic(|me| JobManager {
            env,
            inner: Mutex::new(Inner::default()),
            me: me.clone(),
        })
    }

    fn is_exiting(&self) -> bool {
        self.lock().exiting
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Validates the preset and output dir, creates one queued `Job`, and starts it when a slot frees.
    pub async fn enqueue(self: &Arc<Self>, req: EnqueueRequest) -> anyhow::Result<Job> {
        let mut req = req;
        req.url = req.url.trim().to_string();
        if req.url.is_empty() {
            return Err(cmd_err(ErrorCode::UnsupportedUrl, "empty URL"));
        }
        validate_clip(&req)?;
        if let Some(AlbumChoice::Name(name)) = &mut req.album {
            *name = AlbumName::new(name)?.as_str().into();
        }
        let settings = self.env.settings();
        let preset = settings::preset(&settings, &req.preset_id).ok_or_else(|| {
            cmd_err(
                ErrorCode::Unknown,
                format!("unknown preset: {}", req.preset_id),
            )
        })?;
        let output_dir = resolve_output_dir(&req, &preset, &settings);
        if output_dir.trim().is_empty() {
            return Err(cmd_err(ErrorCode::PermissionDenied, "no output folder"));
        }
        let kind = preset.kind;
        let me = Arc::clone(self);
        let job = blocking(move || me.insert(req, kind, output_dir, None)).await;
        self.pump();
        Ok(job)
    }

    /// Creates the queued `Job` (a new id and number, or the ones of `resumed`), saves its
    /// pending row and emits it. The caller pumps. Uses SQLite: run it through [`blocking`].
    fn insert(
        &self,
        req: EnqueueRequest,
        kind: MediaKind,
        output_dir: String,
        resumed: Option<Resumed>,
    ) -> Job {
        let known = self.lock().next_seq;
        let first_seq = known.unwrap_or_else(|| self.env.first_seq());
        let concurrency = self.env.settings().concurrency;
        let (job, pending) = {
            let mut g = self.lock();
            if g.limit.is_none() {
                g.limit = Some(concurrency.max(1) as usize);
            }
            let next = *g.next_seq.get_or_insert(first_seq);
            let (id, seq, created_at) = match resumed {
                Some(r) => (r.id, r.seq, r.created_at),
                None => (JobId::new_v4(), next, now()),
            };
            g.next_seq = Some(next.max(seq + 1));
            let job = Job {
                id,
                seq,
                url: req.url.clone(),
                title: req.title.clone(),
                thumbnail: req.thumbnail.clone(),
                preset_id: req.preset_id.clone(),
                kind,
                stage: JobStage::Queued,
                progress: 0.0,
                downloaded_bytes: None,
                total_bytes: None,
                speed: None,
                eta: None,
                output_dir,
                filepath: None,
                error: None,
                playlist_index: None,
                playlist_count: None,
                created_at,
                finished_at: None,
                clip: req.clip,
                not_filed: false,
                no_album: false,
            };
            let pending = pending_of(&job, &req);
            g.jobs.insert(
                id,
                Entry {
                    job: job.clone(),
                    req: Arc::new(req),
                    stopped: Arc::default(),
                    stop: None,
                    last_emit: None,
                    started: None,
                    stage_since: None,
                    finished_tick: 0,
                    secret_dropped: false,
                    unfiled: Vec::new(),
                },
            );
            (job, pending)
        };
        // SQLite I/O outside the jobs lock; the job only becomes startable once its row exists.
        self.env.pending_save(&pending);
        let canceled = {
            let mut g = self.lock();
            let Inner { jobs, queue, .. } = &mut *g;
            let entry = jobs.get(&job.id);
            if let Some(e) = entry.filter(|e| e.job.stage == JobStage::Queued) {
                queue.push_back(job.id);
                self.env.emit(&e.job);
            }
            // One that was paused meanwhile keeps its row, to be resumed.
            entry.is_none_or(|e| e.job.stage.is_terminal())
        };
        if canceled {
            self.env.pending_delete(&job.id);
        }
        job
    }

    /// Pauses these jobs, all at once: a queued one leaves the queue and a running one is told
    /// to stop (it is `Paused` when yt-dlp has gone). Ended and paused ones are left alone.
    pub fn pause(&self, ids: &[JobId]) {
        let mut g = self.lock();
        let Inner { jobs, queue, .. } = &mut *g;
        for id in ids {
            let Some(e) = jobs.get_mut(id) else { continue };
            if e.job.stage == JobStage::Queued {
                e.pause();
                self.env.emit(&e.job);
            } else if e.job.stage.is_running() {
                e.request_stop(Stop::Pause);
            }
        }
        queue.retain(|id| {
            jobs.get(id)
                .is_some_and(|e| e.job.stage == JobStage::Queued)
        });
    }

    /// Puts the paused jobs among `ids` back at the front of the queue, in number order.
    /// They start when a slot is free, and not before a scheduled start.
    pub fn unpause(&self, ids: &[JobId]) -> Vec<Job> {
        let queued = {
            let mut g = self.lock();
            let Inner { jobs, queue, .. } = &mut *g;
            let mut queued = Vec::new();
            for id in ids {
                let Some(e) = jobs.get_mut(id) else { continue };
                if e.job.stage == JobStage::Paused {
                    e.unpause();
                    queued.push(e.job.clone());
                }
            }
            queued.sort_by_key(|job| job.seq);
            for job in queued.iter().rev() {
                queue.push_front(job.id);
            }
            for job in &queued {
                self.env.emit(job);
            }
            queued
        };
        self.pump();
        queued
    }

    /// Re-queues downloads left unfinished by a previous session, with their id (so yt-dlp
    /// picks up the `.part` files in `tmp/<id>`) and number. Skips the ones that need a secret
    /// and the ones already in the list. Does not check the preset: a deleted one fails the
    /// job visibly when it starts.
    pub async fn resume(self: &Arc<Self>, pending: Vec<PendingJob>) -> Vec<Job> {
        let me = Arc::clone(self);
        let jobs = blocking(move || me.insert_resumed(pending)).await;
        self.pump();
        jobs
    }

    fn insert_resumed(&self, pending: Vec<PendingJob>) -> Vec<Job> {
        let mut out = Vec::new();
        for p in pending {
            if p.needs_secret || self.lock().jobs.contains_key(&p.id) {
                continue;
            }
            let req = EnqueueRequest {
                url: p.url,
                preset_id: p.preset_id,
                playlist_items: p.playlist_items,
                output_dir: Some(p.output_dir.clone()),
                video_password: None,
                twofactor: None,
                title: p.title,
                thumbnail: p.thumbnail,
                clip: p.clip,
                album: p.album,
            };
            let resumed = Resumed {
                id: p.id,
                seq: p.seq,
                created_at: p.created_at,
            };
            out.push(self.insert(req, p.kind, p.output_dir, Some(resumed)));
        }
        out
    }

    /// Ids of jobs in this session's list (resumed rows must not be discarded under them).
    pub fn ids(&self) -> HashSet<JobId> {
        self.lock().jobs.keys().copied().collect()
    }

    /// Ids of jobs queued, running or paused: the ones whose tmp dir is in use.
    pub fn active_ids(&self) -> HashSet<JobId> {
        self.lock()
            .jobs
            .values()
            .filter(|e| !e.job.stage.is_terminal())
            .map(|e| e.job.id)
            .collect()
    }

    /// Periodic clean-up of `tmp_dir`: retries the job dirs that could not be deleted when
    /// their job ended, then removes every job dir that belongs neither to an active job nor
    /// to a resumable download (`pending`, read after the active ids so a job queued
    /// meanwhile is covered by its row). Returns how many dirs went.
    pub fn sweep_tmp(&self, pending: impl FnOnce() -> HashSet<JobId>) -> usize {
        let leftovers = std::mem::take(&mut self.lock().leftovers);
        let mut removed = 0;
        let mut still = Vec::new();
        for dir in leftovers {
            match std::fs::remove_dir_all(&dir) {
                Ok(()) => removed += 1,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => still.push(dir),
            }
        }
        self.lock().leftovers.extend(still);
        let keep = || {
            let mut keep = self.active_ids();
            keep.extend(pending());
            keep
        };
        removed + sweep_orphan_tmp(&self.env.tmp_dir(), keep)
    }

    /// Job tmp dirs waiting for a retry of their deletion.
    #[cfg(feature = "test-support")]
    pub fn leftover_dirs(&self) -> Vec<PathBuf> {
        self.lock().leftovers.clone()
    }

    /// ymd is quitting: start nothing more and pause the running downloads, so their tmp dirs
    /// and pending rows stay to resume them. Waits (bounded) for the processes to go.
    pub async fn shutdown(&self) {
        {
            let mut g = self.lock();
            if std::mem::replace(&mut g.exiting, true) {
                return;
            }
            for e in g.jobs.values_mut() {
                if e.job.stage.is_running() {
                    e.request_stop(Stop::Pause);
                }
            }
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.lock().running > 0 && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    /// Starts queued jobs while there are free slots.
    fn pump(&self) {
        let mut started = Vec::new();
        {
            let mut g = self.lock();
            if g.exiting || g.start_at.is_some_and(|t| chrono::Utc::now() < t) {
                return;
            }
            let limit = g.limit.unwrap_or(1).max(1);
            while g.running < limit {
                let Some(id) = g.queue.pop_front() else { break };
                let Some(entry) = g.jobs.get_mut(&id) else {
                    continue;
                };
                if entry.job.stage != JobStage::Queued {
                    continue;
                }
                entry.job.stage = JobStage::Downloading;
                let now = Instant::now();
                entry.last_emit = Some(now);
                entry.started = Some(now);
                entry.stage_since = Some(now);
                self.env.emit(&entry.job);
                started.push(id);
                g.running += 1;
            }
        }
        for id in started {
            match self.me.upgrade() {
                Some(me) => {
                    tokio::spawn(me.run(id));
                }
                None => self.lock().running -= 1,
            }
        }
    }

    /// Evicts the oldest finished jobs beyond [`MAX_FINISHED_JOBS`] and tells the UI.
    fn evict(&self) {
        let mut g = self.lock();
        for id in g.evict_finished() {
            self.env.removed(&id);
        }
    }

    pub async fn cancel(&self, id: &JobId) -> anyhow::Result<()> {
        let output_dir = {
            let mut g = self.lock();
            let Inner { jobs, queue, .. } = &mut *g;
            let e = jobs
                .get_mut(id)
                .ok_or_else(|| cmd_err(ErrorCode::Unknown, format!("unknown job: {id}")))?;
            if e.job.stage.is_terminal() {
                return Ok(());
            }
            if e.job.stage.is_running() {
                e.request_stop(Stop::Cancel);
                return Ok(());
            }
            queue.retain(|q| q != id);
            e.job.stage = JobStage::Canceled;
            e.job.finished_at = Some(now());
            self.env.emit(&e.job);
            let output_dir = PathBuf::from(&e.job.output_dir);
            g.end(id);
            output_dir
        };
        // One that was paused, or left unfinished by another session, has partial files.
        self.discard_files(id, &output_dir).await;
        self.forget(*id).await;
        self.evict();
        Ok(())
    }

    /// Deletes the pending row of a job.
    async fn forget(&self, id: JobId) {
        let env = Arc::clone(&self.env);
        blocking(move || env.pending_delete(&id)).await;
    }

    pub async fn retry(self: &Arc<Self>, id: &JobId) -> anyhow::Result<Job> {
        let req = {
            let g = self.lock();
            let e = g
                .jobs
                .get(id)
                .ok_or_else(|| cmd_err(ErrorCode::Unknown, format!("unknown job: {id}")))?;
            if !e.job.stage.is_terminal() {
                return Err(cmd_err(ErrorCode::Unknown, "job is still active"));
            }
            if e.secret_dropped {
                // Like a pending row with `needs_secret`: the secret is gone, ask for it again.
                return Err(cmd_err(
                    ErrorCode::LoginRequired,
                    "the video password or 2FA code is not kept after a download ends; add the link again",
                ));
            }
            EnqueueRequest::clone(&e.req)
        };
        self.enqueue(req).await
    }

    /// Removes a terminal job from the list (does not touch files).
    pub async fn remove(&self, id: &JobId) -> anyhow::Result<()> {
        {
            let mut g = self.lock();
            let e = g
                .jobs
                .get(id)
                .ok_or_else(|| cmd_err(ErrorCode::Unknown, format!("unknown job: {id}")))?;
            if !e.job.stage.is_terminal() {
                return Err(cmd_err(
                    ErrorCode::Unknown,
                    "cancel the job before removing it",
                ));
            }
            g.jobs.remove(id);
        }
        self.forget(*id).await;
        Ok(())
    }

    pub fn clear_finished(&self) -> Vec<JobId> {
        let mut g = self.lock();
        let mut done: Vec<(u64, JobId)> = g
            .jobs
            .values()
            .filter(|e| e.job.stage.is_terminal())
            .map(|e| (e.job.seq, e.job.id))
            .collect();
        done.sort();
        for (_, id) in &done {
            g.jobs.remove(id);
        }
        done.into_iter().map(|(_, id)| id).collect()
    }

    pub fn list(&self) -> Vec<Job> {
        let g = self.lock();
        let mut jobs: Vec<Job> = g.jobs.values().map(|e| e.job.clone()).collect();
        jobs.sort_by_key(|j| j.seq);
        jobs
    }

    /// A job of this session's list.
    pub fn job(&self, id: &JobId) -> Option<Job> {
        Some(self.lock().jobs.get(id)?.job.clone())
    }

    /// Path of the file a finished download saved.
    pub fn file_of(&self, id: &JobId) -> Option<String> {
        let g = self.lock();
        let job = &g.jobs.get(id)?.job;
        (job.stage == JobStage::Done).then(|| job.filepath.clone())?
    }

    /// Accession number the next enqueued job will get.
    pub async fn next_seq(&self) -> u64 {
        let known = self.lock().next_seq;
        match known {
            Some(next) => next,
            None => {
                let env = Arc::clone(&self.env);
                blocking(move || env.first_seq()).await
            }
        }
    }

    /// Jobs that use yt-dlp or are about to (queued or running; a paused one does not).
    pub fn active_count(&self) -> usize {
        self.lock()
            .jobs
            .values()
            .filter(|e| e.job.stage.is_running() || e.job.stage == JobStage::Queued)
            .count()
    }

    /// Apply a new concurrency limit to queued jobs.
    pub fn set_concurrency(&self, n: u32) {
        self.lock().limit = Some(n.max(1) as usize);
        self.pump();
    }

    /// When the queue starts (`None` = no schedule).
    pub fn start_at(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        self.lock().start_at
    }

    /// Holds queued jobs until `at` (running jobs are untouched), or clears the schedule and
    /// starts queued jobs now with `None`. An instant that already passed counts as `None`.
    /// Replaces any previous schedule and its timer.
    pub fn set_start_at(&self, at: Option<chrono::DateTime<chrono::Utc>>) {
        let at = at.filter(|t| *t > chrono::Utc::now());
        let gen = {
            let mut g = self.lock();
            g.schedule_gen += 1;
            g.start_at = at;
            self.env.schedule_changed(at.map(rfc3339).as_deref());
            g.schedule_gen
        };
        match at {
            None => self.pump(),
            Some(t) => {
                let me = self.me.clone();
                tokio::spawn(async move {
                    loop {
                        let left = (t - chrono::Utc::now()).to_std().unwrap_or_default();
                        if left.is_zero() {
                            break;
                        }
                        tokio::time::sleep(left.min(SCHEDULE_TICK)).await;
                        match me.upgrade() {
                            Some(m) if m.lock().schedule_gen == gen => {}
                            _ => return,
                        }
                    }
                    if let Some(m) = me.upgrade() {
                        m.schedule_reached(gen);
                    }
                });
            }
        }
    }

    /// Timer of generation `gen` fired: clear the schedule (unless superseded) and start jobs.
    fn schedule_reached(&self, gen: u64) {
        {
            let mut g = self.lock();
            if g.schedule_gen != gen {
                return;
            }
            g.start_at = None;
            self.env.schedule_changed(None);
        }
        self.pump();
    }
}

/// Runs `f` on tokio's blocking pool, in the current span. For SQLite, the disk and above all
/// the keychain, which can wait for the user to unlock it: they must not hold a thread that
/// moves downloads along. A panic in `f` goes on in the caller, as if it had run there.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let span = tracing::Span::current();
    match tokio::task::spawn_blocking(move || span.in_scope(f)).await {
        Ok(value) => value,
        Err(e) => match e.try_into_panic() {
            Ok(panic) => std::panic::resume_unwind(panic),
            // Never started: the runtime is shutting down, and this task goes with it.
            Err(_) => std::future::pending().await,
        },
    }
}

#[cfg(test)]
mod tests;
