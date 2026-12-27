//! Transcripts: the captions and the text of a file of the catalog, saved next to it.
//!
//! - One run at a time, in the order they were asked for; a run never takes the slot of a
//!   download. Asking again for a file that is being worked on returns the run it already has.
//! - `queued → captions → saving → done`. When there are files with those names the run stops in
//!   `conflict`, out of the queue, until `resolve` says whether to replace them.
//! - A run is in the list while there is something to do or to say about it: finished and
//!   canceled ones leave it, and a failed one stays until it is tried again or dismissed.
//! - Leaving the list is what stops the work: the run holds the only sender of a channel the
//!   work watches (`Gone`). Canceling, quitting, and losing the catalog entry (deleted, or
//!   replaced by a new download of the same file) all do that.
//! - Nothing is written unless the entry is still there and the file has not changed since the
//!   start. The catalog is updated last.
//! - The logs only get how a run ended and its error code: no titles, paths or text.
//!
//! [`captions`] gets them from the site, [`cues`] turns them into the two files, [`files`]
//! writes them and [`media`] asks FFmpeg about the video.

pub mod captions;
pub mod cues;
pub mod files;
pub mod media;

use crate::deps::Tools;
use crate::diagnostics::{elapsed_ms, wire_name};
use crate::history::{History, Recording};
use crate::model::{
    CmdResult, CommandError, ErrorCode, JobError, JobId, Settings, TranscribeRequest,
    TranscriptJob, TranscriptStage as Stage,
};
use files::{Draft, Failure, Stamp};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::{watch, Semaphore};

/// How long quitting waits for yt-dlp to go and for files being replaced. A folder that doesn't
/// answer, such as one of a network drive, must not keep ymd open.
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(5);

/// Everything a transcript needs from the outside world; faked in tests.
pub trait TranscriptEnv: Send + Sync + 'static {
    fn settings(&self) -> Arc<Settings>;
    fn tools(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Tools> + Send + '_>>;
    /// Cookies and stored accounts. May wait for the keychain.
    fn auth_args(&self) -> Vec<String>;
    fn tmp_dir(&self) -> PathBuf;
    fn history(&self) -> &History;
    fn emit(&self, job: &TranscriptJob);
}

struct Run {
    job: TranscriptJob,
    /// Dropped with the run, which is what tells its work to stop.
    _alive: watch::Sender<()>,
    /// What to write, while it waits in `conflict`.
    waiting: Option<Ready>,
}

/// Everything a run needs to write its files.
struct Ready {
    item: Recording,
    stamp: Stamp,
    drafts: Vec<Draft>,
}

/// Tells a run's work that the run is no longer in the list.
#[derive(Clone)]
struct Gone(watch::Receiver<()>);

impl Gone {
    async fn wait(mut self) {
        while self.0.changed().await.is_ok() {}
    }
}

enum Saved {
    Done,
    Conflict(Vec<String>, Ready),
}

pub struct Transcripts {
    env: Arc<dyn TranscriptEnv>,
    runs: Mutex<Vec<Run>>,
    /// Held by the run at work.
    turn: Semaphore,
    /// Held while the answer to a `conflict` writes its files, which is out of the queue.
    answer: Semaphore,
    exiting: AtomicBool,
}

fn changed(why: &str) -> CommandError {
    CommandError::new(ErrorCode::FileChanged, why)
}

/// Runs `f` where it may block: disk, SQLite, keychain.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> CmdResult<T> + Send + 'static,
) -> CmdResult<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(CommandError::unknown)?
}

/// `es`, from what the UI sends. `None` asks to tell it from the site.
fn language_of(asked: Option<&str>) -> CmdResult<Option<String>> {
    let Some(code) = asked.map(str::trim).filter(|l| !l.is_empty()) else {
        return Ok(None);
    };
    let ok = matches!(code.len(), 2 | 3) && code.chars().all(|c| c.is_ascii_alphabetic());
    if !ok {
        return Err(CommandError::unknown(format!("invalid language {code:?}")));
    }
    Ok(Some(code.to_ascii_lowercase()))
}

impl Transcripts {
    pub fn new(env: Arc<dyn TranscriptEnv>) -> Arc<Self> {
        Arc::new(Self {
            env,
            runs: Mutex::default(),
            turn: Semaphore::new(1),
            answer: Semaphore::new(1),
            exiting: AtomicBool::new(false),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Run>> {
        self.runs.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn list(&self) -> Vec<TranscriptJob> {
        self.lock().iter().map(|r| r.job.clone()).collect()
    }

    /// Folders in `tmp/` that are in use.
    pub fn ids(&self) -> HashSet<JobId> {
        self.lock().iter().map(|r| r.job.run_id).collect()
    }

    /// Queues a transcript, or returns the one this file already has under way.
    pub async fn start(self: &Arc<Self>, req: TranscribeRequest) -> CmdResult<TranscriptJob> {
        let language = language_of(req.language.as_deref())?;
        let me = Arc::clone(self);
        let item = blocking(move || Ok(me.env.history().recording(req.item_id)?))
            .await?
            .ok_or_else(|| changed("it is no longer in the catalog"))?;
        let job = TranscriptJob {
            run_id: JobId::new_v4(),
            item_id: item.id,
            title: item.title.clone(),
            stage: Stage::Queued,
            source: None,
            language: language.clone(),
            conflicts: Vec::new(),
            error: None,
        };
        let (alive, gone) = watch::channel(());
        {
            let mut runs = self.lock();
            if self.exiting.load(Ordering::SeqCst) {
                return Err(CommandError::unknown("ymd is closing"));
            }
            let mine = |r: &Run| r.job.item_id == item.id;
            if let Some(run) = runs.iter().find(|r| mine(r) && r.job.stage != Stage::Error) {
                return Ok(run.job.clone());
            }
            runs.retain(|r| !mine(r));
            runs.push(Run {
                job: job.clone(),
                _alive: alive,
                waiting: None,
            });
            self.env.emit(&job);
        }
        tokio::spawn(Arc::clone(self).run(job.run_id, item, language, Gone(gone)));
        Ok(job)
    }

    /// Stops a run, or forgets one that failed.
    pub fn cancel(&self, run_id: &JobId) {
        self.drop_runs(|job| job.run_id == *run_id);
    }

    /// Answers a `conflict`: replace the files that are there, or leave them and drop the text.
    pub async fn resolve(self: &Arc<Self>, run_id: &JobId, replace: bool) -> CmdResult<()> {
        if !replace {
            self.drop_runs(|job| job.run_id == *run_id && job.stage == Stage::Conflict);
            return Ok(());
        }
        // Before looking for the run, so that `shutdown` either waits for it or takes it away.
        let _writing = self.answer.acquire().await;
        let ready = {
            let mut runs = self.lock();
            let nothing = || CommandError::unknown("there is nothing to replace");
            let run = runs
                .iter_mut()
                .find(|r| r.job.run_id == *run_id)
                .ok_or_else(nothing)?;
            let ready = run.waiting.take().ok_or_else(nothing)?;
            // Under the same lock: from here on it can no longer be canceled.
            run.job.stage = Stage::Saving;
            run.job.conflicts.clear();
            self.env.emit(&run.job);
            ready
        };
        let result = self.save(run_id, ready, true).await;
        self.finish(run_id, result);
        Ok(())
    }

    /// Stops the runs whose entry is no longer in the catalog. May block (SQLite).
    pub fn forget_gone(&self) {
        let items: HashSet<i64> = self.lock().iter().map(|r| r.job.item_id).collect();
        for id in items {
            if matches!(self.env.history().recording(id), Ok(None)) {
                self.drop_runs(|job| job.item_id == id);
            }
        }
    }

    /// Stops everything and waits, not for long, until nothing is running.
    pub async fn shutdown(&self) {
        {
            // With the lock, so that none starts in between.
            let _runs = self.lock();
            self.exiting.store(true, Ordering::SeqCst);
        }
        self.drop_runs(|_| true);
        let idle = async { tokio::join!(self.turn.acquire(), self.answer.acquire()) };
        if tokio::time::timeout(SHUTDOWN_LIMIT, idle).await.is_err() {
            log::warn!("transcript: closing without waiting any longer");
        }
    }

    /// Takes runs out of the list, which stops their work, and announces them as canceled. One
    /// that is writing its files is left alone: it ends at once.
    fn drop_runs(&self, which: impl Fn(&TranscriptJob) -> bool) {
        self.lock().retain_mut(|run| {
            if run.job.stage == Stage::Saving || !which(&run.job) {
                return true;
            }
            run.job.stage = Stage::Canceled;
            self.env.emit(&run.job);
            false
        });
    }

    /// Changes a run and announces it. `false` when it is no longer in the list.
    fn update(&self, run_id: &JobId, change: impl FnOnce(&mut TranscriptJob)) -> bool {
        let mut runs = self.lock();
        let Some(run) = runs.iter_mut().find(|r| r.job.run_id == *run_id) else {
            return false;
        };
        change(&mut run.job);
        self.env.emit(&run.job);
        true
    }

    async fn run(
        self: Arc<Self>,
        run_id: JobId,
        item: Recording,
        language: Option<String>,
        gone: Gone,
    ) {
        let turn = tokio::select! {
            turn = self.turn.acquire() => turn,
            () = gone.clone().wait() => return,
        };
        let started = Instant::now();
        let dir = self.env.tmp_dir().join(run_id.to_string());
        // In a task of its own, so that a panic ends the run like any other failure.
        let work = {
            let (me, dir) = (Arc::clone(&self), dir.clone());
            tokio::spawn(async move { me.work(&run_id, item, language, &dir, gone).await })
        };
        let result = work.await.unwrap_or_else(|e| Err(CommandError::unknown(e)));
        crate::jobs::remove_dir_retrying(&dir).await;
        drop(turn);
        let (outcome, code) = match &result {
            Ok(Saved::Done) => ("done", String::new()),
            Ok(Saved::Conflict(..)) => ("conflict", String::new()),
            Err(e) => ("error", wire_name(&e.code)),
        };
        tracing::info!(
            duration_ms = elapsed_ms(started),
            outcome,
            error_code = code,
            "transcript finished"
        );
        self.finish(&run_id, result);
    }

    /// Everything from the site to the disk.
    async fn work(
        self: &Arc<Self>,
        run_id: &JobId,
        item: Recording,
        language: Option<String>,
        dir: &Path,
        gone: Gone,
    ) -> CmdResult<Saved> {
        let canceled = || CommandError::unknown("canceled");
        if !self.update(run_id, |job| job.stage = Stage::Captions) {
            return Err(canceled());
        }
        if item.clip {
            return Err(CommandError::new(
                ErrorCode::NoCaptions,
                "it is a section, and the captions are for the whole video",
            ));
        }
        let media = PathBuf::from(&item.filepath);
        let (path, folder) = (media.clone(), dir.to_path_buf());
        let stamp = blocking(move || {
            std::fs::create_dir_all(&folder).map_err(CommandError::unknown)?;
            Stamp::of(&path).map_err(|e| changed(&e.to_string()))
        })
        .await?;
        let tools = self.env.tools().await;
        let duration = media::duration(&media, &tools, gone.clone().wait()).await?;

        let me = Arc::clone(self);
        // yt-dlp gets a throwaway copy of the jar (deleted when `_jar` drops).
        let (auth_args, _jar) = blocking(move || {
            crate::auth::cookies::ephemeral_args(&me.env.auth_args(), &me.env.tmp_dir())
        })
        .await?;
        let settings = self.env.settings();
        let request = captions::Request {
            item: &item,
            spoken: language.as_deref(),
            duration,
            dir,
            tools: &tools,
            network: &settings.network,
            auth_args: &auth_args,
        };
        let found = captions::fetch(&request, || gone.clone().wait()).await?;
        let cues = found.cues;
        let (srt, text) = blocking(move || Ok((cues::srt(&cues), cues::plain(&cues)))).await?;
        if text.is_empty() {
            return Err(CommandError::new(
                ErrorCode::NoCaptions,
                "the captions of the site have no words",
            ));
        }
        let language = found.language.or(language);
        let ready = Ready {
            drafts: files::drafts(&media, item.kind, language.as_deref(), srt, text),
            item,
            stamp,
        };
        let there = self.update(run_id, |job| {
            job.stage = Stage::Saving;
            job.source = Some(found.source);
            job.language = language;
        });
        if !there {
            return Err(canceled());
        }
        self.save(run_id, ready, false).await
    }

    /// Writes the files, if the video is still the one the text is for.
    async fn save(self: &Arc<Self>, run_id: &JobId, ready: Ready, over: bool) -> CmdResult<Saved> {
        let me = Arc::clone(self);
        let tag = run_id.to_string();
        blocking(move || {
            let history = me.env.history();
            let entry = history.recording(ready.item.id)?;
            if entry.is_none_or(|now| now.filepath != ready.item.filepath) {
                return Err(changed("it is no longer in the catalog"));
            }
            let now = Stamp::of(Path::new(&ready.item.filepath));
            if now.map_err(|e| changed(&e.to_string()))? != ready.stamp {
                return Err(changed("the file is not the one there was at the start"));
            }
            if over {
                files::replace(&ready.drafts, &tag)?;
            } else {
                match files::create(&ready.drafts) {
                    Ok(()) => {}
                    Err(Failure::Taken(names)) => return Ok(Saved::Conflict(names, ready)),
                    Err(Failure::Error(e)) => return Err(e),
                }
            }
            if let Some(text) = ready.drafts.last() {
                history.set_transcript(ready.item.id, &text.path)?;
            }
            Ok(Saved::Done)
        })
        .await
    }

    /// Announces how a run ended. Only a failure or a question keeps it in the list.
    fn finish(&self, run_id: &JobId, result: CmdResult<Saved>) {
        let mut runs = self.lock();
        let Some(at) = runs.iter().position(|r| r.job.run_id == *run_id) else {
            return;
        };
        let run = &mut runs[at];
        match result {
            Ok(Saved::Done) => run.job.stage = Stage::Done,
            Ok(Saved::Conflict(names, ready)) => {
                run.job.stage = Stage::Conflict;
                run.job.conflicts = names;
                run.waiting = Some(ready);
            }
            Err(CommandError { code, detail }) => {
                // `Unknown` talks about a download.
                let code = match code {
                    ErrorCode::Unknown => ErrorCode::TranscribeFailed,
                    code => code,
                };
                run.job.stage = Stage::Error;
                run.job.error = Some(JobError { code, detail });
            }
        }
        self.env.emit(&run.job);
        if run.job.stage == Stage::Done {
            runs.remove(at);
        }
    }
}
