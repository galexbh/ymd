//! One download, from the free slot to its end: the yt-dlp process, its output and what it
//! leaves behind.

use super::names;
use super::output::{read_lines, LINES_WAITING};
use super::{blocking, now, JobEnv, JobManager, Stop, EMIT_INTERVAL, STDERR_TAIL};
use crate::diagnostics::{elapsed_ms, kind_name, stage_name, wire_name, MSG_JOB, MSG_STAGE};
use crate::history::albums::Placed;
use crate::model::{ErrorCode, JobError, JobId, JobStage, MediaKind, Preset};
use crate::paths::without_home;
use crate::process;
use crate::settings;
use crate::tmp::{self, job_dir, remove_dir_retrying};
use crate::ytdlp::progress::{self, Event, SavedFile};
use crate::ytdlp::{args, errors};
use futures_util::FutureExt;
use std::collections::VecDeque;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::mpsc;
use tracing::Instrument;

enum Outcome {
    Done,
    /// Told to stop, to pause it or to cancel it (`Entry::stop`).
    Stopped,
    Failed(JobError),
}

/// How the files of a download are recorded.
struct Filing {
    preset: Preset,
    /// Their names carry the id only because ymd added it.
    marked: bool,
    /// The list of what was downloaded once, if it is in use.
    archive: Option<PathBuf>,
}

impl JobManager {
    pub(super) async fn run(self: Arc<Self>, id: JobId) {
        let span = {
            let g = self.lock();
            let (preset, kind) = g
                .jobs
                .get(&id)
                .map(|e| (e.job.preset_id.as_str(), kind_name(e.job.kind)))
                .unwrap_or_default();
            tracing::info_span!("job", id = %id, preset, kind)
        };
        async move {
            // Frees the slot (and fails the job) even if something below panics.
            let mut guard = RunGuard {
                mgr: self.clone(),
                id,
                settled: false,
            };
            tracing::info!("job started");
            let outcome = AssertUnwindSafe(self.execute(&id))
                .catch_unwind()
                .await
                .unwrap_or_else(|panic| Outcome::Failed(panic_error(panic.as_ref())));
            if matches!(outcome, Outcome::Stopped) && self.park(&id) {
                guard.settled = true;
                return;
            }
            // Failed because the whole session is ending: keep `tmp/<id>` and the pending row.
            let keep = self.is_exiting() && matches!(outcome, Outcome::Failed(_));
            if matches!(outcome, Outcome::Done) {
                self.discard_tmp(&id).await;
            } else if !keep {
                let output_dir = self
                    .lock()
                    .jobs
                    .get(&id)
                    .map(|e| PathBuf::from(&e.job.output_dir))
                    .unwrap_or_default();
                self.discard_files(&id, &output_dir).await;
            }
            let me = Arc::clone(&self);
            let finished = blocking(move || me.finish(&id, outcome, keep));
            match AssertUnwindSafe(finished).catch_unwind().await {
                Ok(()) => guard.settled = true,
                Err(panic) => {
                    tracing::error!(detail = %panic_error(panic.as_ref()).detail, "job finish failed");
                }
            }
        }
        .instrument(span)
        .await
    }

    /// Deletes the job's tmp dir; one that is still in use is left for `sweep_tmp`.
    async fn discard_tmp(&self, id: &JobId) {
        let dir = job_dir(&self.env.tmp_dir(), id);
        if !remove_dir_retrying(&dir).await {
            self.lock().leftovers.push(dir);
        }
    }

    /// Deletes everything a job that will not go on leaves behind: its tmp dir and, in the
    /// output folder, a file it was still copying there.
    pub(super) async fn discard_files(&self, id: &JobId, output_dir: &Path) {
        let (dir, output_dir) = (job_dir(&self.env.tmp_dir(), id), output_dir.to_path_buf());
        if let Err(e) = blocking(move || tmp::drop_partial_copies(&dir, &output_dir)).await {
            tracing::warn!(error = %e, "could not check for a half-copied file");
        }
        self.discard_tmp(id).await;
    }

    /// Turns a job that stopped because the user paused it into a paused one. Not one that was
    /// canceled, even if that came after the pause.
    fn park(&self, id: &JobId) -> bool {
        let (last_stage, stage_ms, total_ms) = {
            let mut g = self.lock();
            let Some(e) = g.jobs.get_mut(id) else {
                return false;
            };
            if e.stop != Some(Stop::Pause) {
                return false;
            }
            let last_stage = e.job.stage;
            let stage_ms = e.stage_since.take().map_or(0, elapsed_ms);
            let total_ms = e.started.map_or(0, elapsed_ms);
            e.pause();
            self.env.emit(&e.job);
            (last_stage, stage_ms, total_ms)
        };
        let outcome = stage_name(JobStage::Paused);
        tracing::info!(
            stage = stage_name(last_stage),
            duration_ms = stage_ms,
            outcome,
            "{MSG_STAGE}"
        );
        tracing::info!(duration_ms = total_ms, outcome, "{MSG_JOB}");
        true
    }

    async fn execute(&self, id: &JobId) -> Outcome {
        let (req, output_dir, stopped) = {
            let g = self.lock();
            let Some(e) = g.jobs.get(id) else {
                return Outcome::Stopped;
            };
            if e.stop.is_some() {
                return Outcome::Stopped;
            }
            (
                Arc::clone(&e.req),
                PathBuf::from(&e.job.output_dir),
                Arc::clone(&e.stopped),
            )
        };
        let settings = self.env.settings();
        let Some(preset) = settings::preset(&settings, &req.preset_id) else {
            return Outcome::Failed(JobError {
                code: ErrorCode::Unknown,
                detail: format!("unknown preset: {}", req.preset_id),
            });
        };
        let tools = self.env.tools().await;
        let Some(ytdlp) = tools.ytdlp.as_deref() else {
            return Outcome::Failed(JobError {
                code: ErrorCode::BinaryMissing,
                detail: "yt-dlp is not installed".into(),
            });
        };
        let tmp_dir = job_dir(&self.env.tmp_dir(), id);
        for dir in [&tmp_dir, &output_dir] {
            if let Err(e) = tokio::fs::create_dir_all(dir).await {
                return Outcome::Failed(io_job_error(&e, dir));
            }
        }
        let use_aria2c = settings.use_aria2c;
        // The archive knows the video, and not that this is another format of it.
        let archived = settings.use_download_archive && settings::mark(&preset).is_none();
        let archive = archived.then(|| self.env.archive_file());
        let resumed = {
            let (dir, output_dir) = (tmp_dir.clone(), output_dir.clone());
            let audio = (preset.kind == MediaKind::Audio).then_some(preset.audio.format);
            let aria2c = use_aria2c && tools.aria2c.is_some() && req.clip.is_none();
            let chosen = req.playlist_items.is_some();
            let saved = archive.clone();
            let saved = saved.or_else(|| chosen.then(|| tmp::saved_items(&dir)));
            blocking(move || {
                tmp::prepare(&dir, &output_dir, audio, aria2c)?;
                saved.map_or(Ok(None), |saved| tmp::skip_list(&dir, &saved))
            })
            .await
        };
        let archive_file = match resumed {
            Ok(archive_file) => archive_file,
            Err(e) => return Outcome::Failed(io_job_error(&e, &tmp_dir)),
        };
        // yt-dlp rewrites the `--cookies` jar on exit: give it a copy inside the job's tmp dir
        // (removed with it) so it never clobbers cookies synced while the job ran.
        let auth = {
            let (env, req, dir) = (Arc::clone(&self.env), Arc::clone(&req), tmp_dir.clone());
            blocking(move || crate::auth::cookies::ephemeral_args(&env.auth_args(&req), &dir)).await
        };
        let (auth_args, _jar) = match auth {
            Ok(v) => v,
            Err(e) => {
                return Outcome::Failed(JobError {
                    code: e.code,
                    detail: e.detail,
                })
            }
        };
        let marked = args::marks_id(&settings.filename_template);
        let argv = args::download_args(&args::DownloadSpec {
            url: &req.url,
            preset: &preset,
            tools: &tools,
            output_dir,
            tmp_dir,
            filename_template: &settings.filename_template,
            playlist_items: req.playlist_items.as_deref(),
            archive_file,
            use_aria2c,
            limit_rate_mbps: settings.limit_rate_mbps,
            clip: req.clip,
            network: &settings.network,
            auth_args,
        });
        drop(req);

        if self.lock().jobs.get(id).is_none_or(|e| e.stop.is_some()) {
            return Outcome::Stopped;
        }
        let mut command = process::command(ytdlp);
        command
            .args(&argv)
            .envs(args::child_env(&tools))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match process::spawn(&mut command) {
            Ok(c) => c,
            Err(e) => {
                let mut err = io_job_error(&e, ytdlp);
                if e.kind() == std::io::ErrorKind::NotFound {
                    err.code = ErrorCode::BinaryMissing;
                }
                return Outcome::Failed(err);
            }
        };

        let (tx, mut rx) = mpsc::channel::<(bool, String)>(LINES_WAITING);
        if let Some(out) = child.stdout.take() {
            read_lines(out, false, tx.clone());
        }
        if let Some(err) = child.stderr.take() {
            read_lines(err, true, tx);
        }

        let filing = Arc::new(Filing {
            preset: preset.into_owned(),
            marked,
            archive,
        });
        let mut tail: VecDeque<String> = VecDeque::with_capacity(STDERR_TAIL);
        // The output normally ends with yt-dlp. If something it started outlives it and keeps
        // the pipes open, only `PIPE_GRACE` is waited after the exit.
        let mut exited = None;
        let mut grace = std::pin::pin!(tokio::time::sleep(process::PIPE_GRACE));
        loop {
            tokio::select! {
                biased;
                _ = stopped.notified() => {
                    child.kill().await;
                    self.save_last_files(id, &filing, &mut rx).await;
                    return Outcome::Stopped;
                }
                msg = rx.recv() => match msg {
                    Some((is_stderr, line)) => match read_line(&line) {
                        Some(Event::File(file)) => self.file_saved(id, &filing, file).await,
                        Some(ev) => self.apply(id, ev),
                        None if is_stderr && !line.trim().is_empty() => {
                            if tail.len() == STDERR_TAIL {
                                tail.pop_front();
                            }
                            tail.push_back(line);
                        }
                        None => {}
                    },
                    None => break,
                },
                status = child.wait(), if exited.is_none() => {
                    exited = Some(status);
                    grace
                        .as_mut()
                        .reset(tokio::time::Instant::now() + process::PIPE_GRACE);
                }
                () = &mut grace, if exited.is_some() => {
                    tracing::warn!("yt-dlp exited but its output is still open; not waiting");
                    break;
                }
            }
        }
        let status = match exited {
            Some(status) => status,
            None => tokio::select! {
                biased;
                _ = stopped.notified() => {
                    child.kill().await;
                    self.save_last_files(id, &filing, &mut rx).await;
                    return Outcome::Stopped;
                }
                status = child.wait() => status,
            },
        };
        match status {
            Ok(s) if s.success() => Outcome::Done,
            Ok(s) => {
                let stderr = tail.into_iter().collect::<Vec<_>>().join("\n");
                let mut err = errors::to_job_error(&stderr);
                if err.detail.is_empty() {
                    err.detail = format!("yt-dlp exited with {s}");
                }
                Outcome::Failed(err)
            }
            Err(e) => Outcome::Failed(JobError {
                code: ErrorCode::Unknown,
                detail: e.to_string(),
            }),
        }
    }

    /// Records the files yt-dlp had already announced when it was stopped.
    async fn save_last_files(
        &self,
        id: &JobId,
        filing: &Arc<Filing>,
        rx: &mut mpsc::Receiver<(bool, String)>,
    ) {
        let grace = tokio::time::Instant::now() + process::PIPE_GRACE;
        while let Ok(Some((_, line))) = tokio::time::timeout_at(grace, rx.recv()).await {
            if let Some(Event::File(file)) = read_line(&line) {
                self.file_saved(id, filing, file).await;
            }
        }
    }

    /// Notes the file on the job, emits it and records it; if the catalog can't store it, or there is
    /// no room for its album, the job says so.
    async fn file_saved(&self, id: &JobId, filing: &Arc<Filing>, mut file: SavedFile) {
        if filing.marked {
            let env = Arc::clone(&self.env);
            file = blocking(move || settle_name(&*env, file)).await;
        }
        let (job, album) = {
            let mut g = self.lock();
            let Some(e) = g.jobs.get_mut(id) else { return };
            e.job.filepath = Some(file.path.clone());
            e.last_emit = Some(Instant::now());
            self.env.emit(&e.job);
            (e.job.clone(), e.req.album.clone())
        };
        let (env, filing) = (Arc::clone(&self.env), Arc::clone(filing));
        let (file, placed) = blocking(move || {
            let placed = env.saved(&job, &filing.preset, &file, album.as_ref());
            if let Err(e) = &placed {
                tracing::warn!(error = %format!("{e:#}"), "a file could not be stored in the catalog");
            }
            // Only now: what is noted is skipped from then on.
            if placed.is_ok() {
                let of_list = job.playlist_count.is_some();
                let items = of_list.then(|| tmp::saved_items(&job_dir(&env.tmp_dir(), &job.id)));
                let (site, id) = (file.site.as_deref(), file.video_id.as_deref());
                for list in items.iter().chain(&filing.archive) {
                    if let Err(e) = tmp::note_saved(list, site, id) {
                        tracing::warn!(error = %e, "could not note a saved item");
                    }
                }
            }
            (file, placed.ok())
        })
        .await;
        let video = file.video_id.unwrap_or(file.path);
        let mut g = self.lock();
        let Some(e) = g.jobs.get_mut(id) else { return };
        e.unfiled.retain(|v| *v != video);
        match placed {
            // Without the file in the catalog, the next one asks for the same.
            None => e.unfiled.push(video),
            Some(placed) => {
                let next = placed.next();
                if e.req.album != next {
                    // yt-dlp is running, so nobody else has the request: it is not copied.
                    Arc::make_mut(&mut e.req).album = next;
                }
            }
        }
        let told = (e.job.not_filed, e.job.no_album);
        e.job.not_filed = !e.unfiled.is_empty();
        e.job.no_album |= placed == Some(Placed::NoRoom);
        if told != (e.job.not_filed, e.job.no_album) {
            e.last_emit = Some(Instant::now());
            self.env.emit(&e.job);
        }
    }

    /// Applies one parsed event and emits (throttled unless the change is significant).
    fn apply(&self, id: &JobId, ev: Event) {
        let mut stage_ended: Option<(JobStage, u64)> = None;
        {
            let mut g = self.lock();
            let Some(e) = g.jobs.get_mut(id) else { return };
            if e.stop.is_some() || e.job.stage.is_terminal() {
                return;
            }
            let before = e.job.stage;
            let job = &mut e.job;
            let mut force = false;
            match ev {
                Event::Progress {
                    stage,
                    downloaded,
                    total,
                    speed,
                    eta,
                    fraction,
                } => {
                    force |= job.stage != stage;
                    job.stage = stage;
                    if let Some(f) = fraction {
                        job.progress = f;
                    }
                    job.downloaded_bytes = downloaded.or(job.downloaded_bytes);
                    job.total_bytes = total.or(job.total_bytes);
                    job.speed = speed;
                    job.eta = eta;
                }
                Event::Stage(stage) => {
                    force |= job.stage != stage;
                    job.stage = stage;
                    job.speed = None;
                    job.eta = None;
                }
                // Handled by `file_saved`, which also records it.
                Event::File(_) => return,
                Event::Title(title) => {
                    force |= job.title.as_deref() != Some(title.as_str());
                    job.title = Some(title);
                }
                Event::PlaylistItem { index, count } => {
                    if job.playlist_index != Some(index) || job.playlist_count != Some(count) {
                        force = true;
                        job.progress = 0.0;
                        job.downloaded_bytes = None;
                        job.total_bytes = None;
                    }
                    job.playlist_index = Some(index);
                    job.playlist_count = Some(count);
                }
            }
            if e.job.stage != before {
                let since = e.stage_since.replace(Instant::now());
                stage_ended = Some((before, since.map_or(0, elapsed_ms)));
            }
            let due = e.last_emit.is_none_or(|t| t.elapsed() >= EMIT_INTERVAL);
            if force || due {
                e.last_emit = Some(Instant::now());
                self.env.emit(&e.job);
            }
        }
        if let Some((stage, duration_ms)) = stage_ended {
            tracing::info!(
                stage = stage_name(stage),
                duration_ms,
                outcome = "ok",
                "{MSG_STAGE}"
            );
        }
    }

    fn finish(&self, id: &JobId, outcome: Outcome, keep_pending: bool) {
        let (job, last_stage, stage_ms, total_ms) = {
            let mut g = self.lock();
            let Some(e) = g.jobs.get_mut(id) else { return };
            let last_stage = e.job.stage;
            let stage_ms = e.stage_since.take().map_or(0, elapsed_ms);
            let total_ms = e.started.map_or(0, elapsed_ms);
            let job = &mut e.job;
            job.speed = None;
            job.eta = None;
            job.finished_at = Some(now());
            match outcome {
                Outcome::Done => {
                    job.stage = JobStage::Done;
                    job.progress = 1.0;
                }
                Outcome::Stopped => job.stage = JobStage::Canceled,
                Outcome::Failed(mut err) => {
                    job.stage = JobStage::Error;
                    err.detail = errors::cap_detail(&without_home(&err.detail));
                    job.error = Some(err);
                }
            }
            e.last_emit = Some(Instant::now());
            self.env.emit(&e.job);
            let snapshot = (e.job.clone(), last_stage, stage_ms, total_ms);
            g.end(id);
            snapshot
        };
        let outcome = stage_name(job.stage);
        tracing::info!(
            stage = stage_name(last_stage),
            duration_ms = stage_ms,
            outcome = if job.stage == JobStage::Done {
                "ok"
            } else {
                outcome
            },
            "{MSG_STAGE}"
        );
        match &job.error {
            Some(err) => tracing::warn!(
                duration_ms = total_ms,
                outcome,
                error_code = %wire_name(&err.code),
                detail = %truncate(&err.detail, 300),
                "{MSG_JOB}"
            ),
            None => tracing::info!(duration_ms = total_ms, outcome, "{MSG_JOB}"),
        }
        if !keep_pending {
            self.env.pending_delete(id);
        }
        self.evict();
    }
}

/// What a line of yt-dlp says. Of ymd's own, only the one of a file always says something: the
/// others may be about what a site doesn't give.
pub(super) fn read_line(line: &str) -> Option<Event> {
    let event = progress::parse_line(line);
    if event.is_none() && line.starts_with(args::FILE_PREFIX) {
        tracing::warn!("yt-dlp saved a file, but the line about it can't be read");
    }
    event
}

/// Takes the id ymd added off the name of a file that has just been saved.
fn settle_name(env: &dyn JobEnv, mut file: SavedFile) -> SavedFile {
    let Some(video_id) = file.video_id.as_deref() else {
        return file;
    };
    // yt-dlp found it there, from before: its entry and its transcript go by this name.
    if env.is_filed(&file.path) {
        return file;
    }
    match names::without_id(Path::new(&file.path), video_id) {
        Ok(Some(path)) => file.path = path.to_string_lossy().into_owned(),
        Ok(None) => {}
        Err(e) => tracing::warn!(error = %e, "the file keeps the id in its name"),
    }
    file
}

fn io_job_error(e: &std::io::Error, what: &Path) -> JobError {
    let code = match (e.kind(), e.raw_os_error()) {
        (std::io::ErrorKind::PermissionDenied, _) => ErrorCode::PermissionDenied,
        (_, Some(28)) if cfg!(unix) => ErrorCode::DiskFull,
        (_, Some(112)) if cfg!(windows) => ErrorCode::DiskFull,
        _ => ErrorCode::Unknown,
    };
    JobError {
        code,
        detail: format!("{}: {e}", what.display()),
    }
}

/// At most `max` characters (logs keep error lines short).
pub(super) fn truncate(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

/// A panic payload as a job error (the message only; it never holds a secret).
pub(super) fn panic_error(panic: &(dyn std::any::Any + Send)) -> JobError {
    let msg = panic
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".into());
    JobError {
        code: ErrorCode::Unknown,
        detail: errors::cap_detail(&format!("internal error: {msg}")),
    }
}

/// Held by a running job: when it goes (normally or while unwinding from a panic) the slot is
/// freed and, if the run never settled the job, it is failed and its row forgotten.
struct RunGuard {
    mgr: Arc<JobManager>,
    id: JobId,
    /// The job ended or was paused. Its stage says nothing by then: it may be resumed already.
    settled: bool,
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        let mgr = &self.mgr;
        // Nothing here may panic again (a panic while unwinding aborts the process).
        let guarded = |f: &dyn Fn()| drop(std::panic::catch_unwind(AssertUnwindSafe(f)));
        let failed = {
            let mut g = mgr.lock();
            g.running = g.running.saturating_sub(1);
            let unsettled = g
                .jobs
                .get_mut(&self.id)
                .filter(|e| !self.settled && !e.job.stage.is_terminal());
            let failed = unsettled.is_some();
            if let Some(e) = unsettled {
                e.job.stage = JobStage::Error;
                e.job.speed = None;
                e.job.eta = None;
                e.job.finished_at = Some(now());
                e.job.error = Some(JobError {
                    code: ErrorCode::Unknown,
                    detail: "internal error: the download stopped unexpectedly".into(),
                });
                guarded(&|| mgr.env.emit(&e.job));
                g.end(&self.id);
            }
            failed
        };
        guarded(&|| {
            if failed {
                if !mgr.is_exiting() {
                    mgr.env.pending_delete(&self.id);
                }
                mgr.evict();
            }
            if tokio::runtime::Handle::try_current().is_ok() {
                mgr.pump();
            }
        });
    }
}
