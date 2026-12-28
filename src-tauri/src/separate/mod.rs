//! Separations: the voice and the music of a file of the catalog, saved next to it.
//!
//! - One run at a time, in the order they were asked for. It takes turns with the transcripts,
//!   because both need the whole computer; a download never waits for either. Asking again for a
//!   file that is being worked on returns the run it already has.
//! - `queued → audio → separating → saving → done`. What can stop a run is looked at before
//!   anything else, and before its turn: a model that is not there, and files with those names,
//!   which leave it in `conflict` until `resolve` says whether to replace them. The question comes
//!   again only if somebody makes such a file meanwhile; then what was separated waits for it.
//! - A run is in the list while there is something to do or to say about it: finished and canceled
//!   ones leave it, and a failed one stays until it is tried again or dismissed.
//! - Leaving the list is what stops the work: the run holds the only sender of a channel the work
//!   watches (`Gone`), and copying a file looks at the list as it goes. Canceling, quitting, and
//!   losing the catalog entry all do that.
//! - Everything is made in a folder of `tmp/` that goes when the run ends. Nothing is written next
//!   to the file unless its entry is still there and it has not changed since the start.
//! - The logs only get how a run ended and its error code: no titles and no paths.
//!
//! [`media`] asks FFmpeg what the file has and for its audio, [`engine`] splits it, [`media`]
//! makes the files and [`names`] says what they are called.

pub mod engine;
pub mod media;
pub mod names;

use crate::addon::files::{self as place, Body, Draft, Failure, Stamp};
use crate::addon::program::Limits;
use crate::addon::{blocking, changed, Gone, Stop, SHUTDOWN_LIMIT};
use crate::deps::catalog::Platform;
use crate::deps::separator::{self, Engine, Separator};
use crate::deps::Tools;
use crate::diagnostics::{elapsed_ms, wire_name};
use crate::history::{History, Recording};
use crate::model::{
    BestQuality, CmdResult, CommandError, ErrorCode, JobError, JobId, SeparateRequest,
    SeparationJob, SeparationOptions, SeparationOutput as Output, SeparationQuality as Quality,
    SeparationStage as Stage,
};
use names::Format;
use std::collections::HashSet;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::{watch, Semaphore};

/// What the large model leaves on the way, besides the tracks.
const BEST_EXTRA: u64 = 200 * 1024 * 1024;

/// Before this much work, how fast it goes says little.
const ETA_AFTER: Duration = Duration::from_secs(2);

/// Everything a separation needs from the outside world; faked in tests.
pub trait SeparateEnv: Send + Sync + 'static {
    fn tools(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Tools> + Send + '_>>;
    fn separator(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Separator> + Send + '_>>;
    /// Whether ymd speaks English: the names of the files do too.
    fn english(&self) -> bool;
    fn tmp_dir(&self) -> PathBuf;
    fn history(&self) -> &History;
    fn emit(&self, job: &SeparationJob);
}

struct Run {
    job: SeparationJob,
    /// Dropped with the run, which is what tells its work to stop.
    _alive: watch::Sender<()>,
    /// What to go on with, while it waits in `conflict`.
    waiting: Option<Waiting>,
}

enum Waiting {
    /// The names were taken from the start, so there is nothing made yet.
    Work(Box<Task>),
    Files(Box<Ready>),
}

/// What a run works on.
struct Task {
    run_id: JobId,
    item: Recording,
    media: PathBuf,
    quality: Quality,
    /// Each output and where it goes.
    outputs: Vec<(Output, PathBuf)>,
    english: bool,
    /// Names of the files that may be replaced.
    agreed: Vec<String>,
    /// Folder of its own, for whatever it leaves on the way.
    dir: PathBuf,
    gone: Gone,
}

/// Everything a run needs to put its files in their place.
struct Ready {
    item: Recording,
    stamp: Stamp,
    drafts: Vec<Draft>,
    /// Names of the files that may be replaced.
    agreed: Vec<String>,
    /// Where the files are until then.
    _dir: Folder,
}

/// Goes with what is in it. May block (disk).
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        // What it cannot remove now, the sweep of `tmp/` does later.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

enum Saved {
    Done,
    Conflict(Vec<String>, Waiting),
}

pub struct Separations {
    env: Arc<dyn SeparateEnv>,
    runs: Mutex<Vec<Run>>,
    /// Held by the run at work, of this list or of another add-on.
    turn: Arc<Semaphore>,
    /// Held while the answer to a `conflict` writes its files, which is out of the queue.
    answer: Semaphore,
    /// Held while the program is asked about the graphics card, which is out of the queue too.
    question: Semaphore,
    exiting: AtomicBool,
    /// The same as `exiting`, for the question of a dialog: it has no run to be stopped with.
    closing: watch::Sender<bool>,
    /// There is a graphics card for the large model. Only a yes is remembered.
    graphics: AtomicBool,
    limits: Limits,
}

/// What was separated from an entry of the catalog, to open it. May block.
pub fn file_of(history: &History, id: i64, output: Output) -> CmdResult<Option<PathBuf>> {
    let item = history.recording(id)?;
    Ok(item.and_then(|item| names::made(Path::new(&item.filepath), output)))
}

impl Separations {
    pub fn new(env: Arc<dyn SeparateEnv>, turn: Arc<Semaphore>) -> Arc<Self> {
        Self::with_limits(env, turn, Limits::default())
    }

    /// For tests: nobody waits minutes for a program that hangs.
    pub fn with_limits(
        env: Arc<dyn SeparateEnv>,
        turn: Arc<Semaphore>,
        limits: Limits,
    ) -> Arc<Self> {
        Arc::new(Self {
            env,
            runs: Mutex::default(),
            turn,
            answer: Semaphore::new(1),
            question: Semaphore::new(1),
            exiting: AtomicBool::new(false),
            closing: watch::Sender::new(false),
            graphics: AtomicBool::new(false),
            limits,
        })
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Run>> {
        self.runs.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn list(&self) -> Vec<SeparationJob> {
        self.lock().iter().map(|r| r.job.clone()).collect()
    }

    /// Folders in `tmp/` that are in use.
    pub fn ids(&self) -> HashSet<JobId> {
        self.lock().iter().map(|r| r.job.run_id).collect()
    }

    async fn recording(self: &Arc<Self>, id: i64) -> CmdResult<Recording> {
        let me = Arc::clone(self);
        blocking(move || Ok(me.env.history().recording(id)?))
            .await?
            .ok_or_else(|| changed("it is no longer in the catalog"))
    }

    /// What there is to choose from for a file.
    pub async fn options(self: &Arc<Self>, item_id: i64) -> CmdResult<SeparationOptions> {
        let item = self.recording(item_id).await?;
        let made = blocking(move || {
            let media = Path::new(&item.filepath);
            let outputs = names::offered(item.kind).iter().copied();
            Ok(outputs
                .filter(|output| names::made(media, *output).is_some())
                .collect())
        })
        .await?;
        let best = match self.env.separator().await {
            Separator::Ready(engine)
                if self.has_graphics(&engine, std::future::pending()).await =>
            {
                match engine.best {
                    Some(_) => BestQuality::Ready,
                    None => BestQuality::Missing,
                }
            }
            _ => BestQuality::Unsupported,
        };
        Ok(SeparationOptions {
            made,
            best,
            best_size: separator::best_model().bytes,
        })
    }

    /// Whether there is a graphics card for the large model. `gone` ends when who asks has no use
    /// for the answer any more; closing ymd ends the question too.
    async fn has_graphics(&self, engine: &Engine, gone: impl Future<Output = ()>) -> bool {
        let mut closing = self.closing.subscribe();
        let stop = async {
            tokio::select! {
                () = gone => {}
                _ = closing.wait_for(|closing| *closing) => {}
            }
        };
        tokio::pin!(stop);
        let _asking = tokio::select! {
            // In this order, so that nothing starts once `shutdown` has begun.
            biased;
            () = &mut stop => return false,
            asking = self.question.acquire() => asking,
        };
        if !self.graphics.load(Ordering::Relaxed) {
            let found = engine::has_graphics(&engine.exe, self.limits, stop).await;
            self.graphics.store(found, Ordering::Relaxed);
        }
        self.graphics.load(Ordering::Relaxed)
    }

    /// Queues a separation, or returns the one this file already has under way.
    pub async fn start(self: &Arc<Self>, req: SeparateRequest) -> CmdResult<SeparationJob> {
        let item = self.recording(req.item_id).await?;
        let offered = names::offered(item.kind).iter().copied();
        let outputs: Vec<Output> = offered.filter(|o| req.outputs.contains(o)).collect();
        if outputs.is_empty() {
            return Err(CommandError::unknown("there is nothing to save"));
        }
        let job = SeparationJob {
            run_id: JobId::new_v4(),
            item_id: item.id,
            title: item.title.clone(),
            outputs: outputs.clone(),
            quality: req.quality,
            stage: Stage::Queued,
            progress: None,
            eta: None,
            missing: None,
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
        let (media, english) = (PathBuf::from(&item.filepath), self.env.english());
        let place = |output| (output, names::place(&media, output, english));
        let task = Task {
            run_id: job.run_id,
            outputs: outputs.into_iter().map(place).collect(),
            media,
            item,
            quality: req.quality,
            english,
            agreed: Vec::new(),
            dir: self.env.tmp_dir().join(job.run_id.to_string()),
            gone: Gone::new(gone),
        };
        tokio::spawn(Arc::clone(self).run(task));
        Ok(job)
    }

    /// Whether something uses the separator or may still need it, so its files have to stay as
    /// they are.
    pub fn needs_separator(&self) -> bool {
        use Stage::{Audio, Queued, Separating};
        let may = |r: &Run| matches!(r.job.stage, Queued | Audio | Separating);
        self.lock().iter().any(may)
    }

    /// The quality of a run that could not go on without something to install; nothing if it
    /// doesn't miss anything.
    pub fn missing_for(&self, run_id: &JobId) -> Option<Quality> {
        let runs = self.lock();
        let run = runs.iter().find(|r| r.job.run_id == *run_id)?;
        run.job.missing.map(|_| run.job.quality)
    }

    /// Stops a run, or forgets one that failed. May block (disk).
    pub fn cancel(&self, run_id: &JobId) {
        self.drop_runs(|job| job.run_id == *run_id);
    }

    /// Answers a `conflict`: replace the files that are there, or leave them and forget it.
    pub async fn resolve(self: &Arc<Self>, run_id: &JobId, replace: bool) -> CmdResult<()> {
        if !replace {
            let (me, run_id) = (Arc::clone(self), *run_id);
            return blocking(move || {
                me.drop_runs(|job| job.run_id == run_id && job.stage == Stage::Conflict);
                Ok(())
            })
            .await;
        }
        // Before looking for the run, so that `shutdown` either waits for it or takes it away.
        let _writing = self.answer.acquire().await;
        let (waiting, agreed) = {
            let mut runs = self.lock();
            let nothing = || CommandError::unknown("there is nothing to replace");
            let run = runs
                .iter_mut()
                .find(|r| r.job.run_id == *run_id)
                .ok_or_else(nothing)?;
            let waiting = run.waiting.take().ok_or_else(nothing)?;
            run.job.stage = match &waiting {
                Waiting::Work(_) => Stage::Queued,
                Waiting::Files(_) => Stage::Saving,
            };
            // The yes is for the files it asked about, and no other.
            let agreed = std::mem::take(&mut run.job.conflicts);
            self.env.emit(&run.job);
            (waiting, agreed)
        };
        match waiting {
            Waiting::Work(mut task) => {
                task.agreed = agreed;
                tokio::spawn(Arc::clone(self).run(*task));
            }
            Waiting::Files(mut ready) => {
                ready.agreed = agreed;
                let result = self.save(run_id, *ready).await;
                self.finish(run_id, result.map_err(Stop::from)).await;
            }
        }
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
    pub async fn shutdown(self: &Arc<Self>) {
        {
            // With the lock, so that none starts in between.
            let _runs = self.lock();
            self.exiting.store(true, Ordering::SeqCst);
        }
        self.closing.send_replace(true);
        let idle = async {
            let me = Arc::clone(self);
            let dropped = blocking(move || {
                me.drop_runs(|_| true);
                Ok(())
            });
            let _ = dropped.await;
            tokio::join!(
                self.turn.acquire(),
                self.answer.acquire(),
                self.question.acquire()
            )
        };
        if tokio::time::timeout(SHUTDOWN_LIMIT, idle).await.is_err() {
            log::warn!("separation: closing without waiting any longer");
        }
    }

    /// Takes runs out of the list, which stops their work, and announces them as canceled.
    fn drop_runs(&self, which: impl Fn(&SeparationJob) -> bool) {
        let mut dropped = Vec::new();
        {
            let mut runs = self.lock();
            let mut i = 0;
            while i < runs.len() {
                if which(&runs[i].job) {
                    let mut run = runs.remove(i);
                    run.job.stage = Stage::Canceled;
                    self.env.emit(&run.job);
                    dropped.push(run);
                } else {
                    i += 1;
                }
            }
        }
        // Without the lock: what was waiting for an answer goes from the disk.
        drop(dropped);
    }

    /// Changes a run and announces it. `false` when it is no longer in the list.
    fn update(&self, run_id: &JobId, change: impl FnOnce(&mut SeparationJob)) -> bool {
        let mut runs = self.lock();
        let Some(run) = runs.iter_mut().find(|r| r.job.run_id == *run_id) else {
            return false;
        };
        change(&mut run.job);
        self.env.emit(&run.job);
        true
    }

    /// [`Self::update`] for a run at work: canceled, it goes no further.
    fn advance(&self, run_id: &JobId, change: impl FnOnce(&mut SeparationJob)) -> Result<(), Stop> {
        self.update(run_id, change)
            .then_some(())
            .ok_or(Stop::Canceled)
    }

    fn wants(&self, run_id: &JobId) -> bool {
        self.lock().iter().any(|r| r.job.run_id == *run_id)
    }

    async fn run(self: Arc<Self>, task: Task) {
        let (run_id, dir, gone) = (task.run_id, task.dir.clone(), task.gone.clone());
        let task = match self.look_first(task).await {
            Ok(Ok(task)) => task,
            Ok(Err(conflict)) => return self.finish(&run_id, Ok(conflict)).await,
            Err(e) => return self.finish(&run_id, Err(e.into())).await,
        };
        let turn = tokio::select! {
            turn = self.turn.acquire() => turn,
            () = gone.wait() => return,
        };
        let (started, quality) = (Instant::now(), task.quality);
        // In a task of its own, so that a panic ends the run like any other failure.
        let me = Arc::clone(&self);
        let work = tokio::spawn(async move { me.work(task).await });
        let result = work
            .await
            .unwrap_or_else(|e| Err(CommandError::unknown(e).into()));
        if !matches!(result, Ok(Saved::Conflict(..))) {
            crate::jobs::remove_dir_retrying(&dir).await;
        }
        let (outcome, code) = match &result {
            Ok(Saved::Done) => ("done", String::new()),
            Ok(Saved::Conflict(..)) => ("conflict", String::new()),
            Err(Stop::Canceled) => ("canceled", String::new()),
            Err(Stop::Failed(e)) => ("error", wire_name(&e.code)),
        };
        tracing::info!(
            duration_ms = elapsed_ms(started),
            outcome,
            error_code = code,
            quality = wire_name(&quality),
            "separation finished"
        );
        self.finish(&run_id, result).await;
        // Last, so that `shutdown` also waits for what `finish` removes.
        drop(turn);
    }

    /// What can be told before working for minutes: whether there is something to work with, and
    /// whether the names are taken.
    async fn look_first(&self, task: Task) -> CmdResult<Result<Task, Saved>> {
        self.engine(&task).await?;
        blocking(move || {
            let files = task.outputs.iter().map(|(_, path)| path.as_path());
            let taken = place::in_the_way(files, &task.agreed);
            if taken.is_empty() {
                return Ok(Ok(task));
            }
            Ok(Err(Saved::Conflict(taken, Waiting::Work(Box::new(task)))))
        })
        .await
    }

    /// The program and the model for the quality a run asks for.
    async fn engine(&self, task: &Task) -> CmdResult<(PathBuf, PathBuf)> {
        let best = task.quality == Quality::Best;
        let model = || best.then(separator::best_model).map(|model| model.bytes);
        let missing = match self.env.separator().await {
            Separator::Ready(engine) => {
                if best && !self.has_graphics(&engine, task.gone.clone().wait()).await {
                    let why = "there is no graphics card it can use";
                    return Err(CommandError::new(ErrorCode::SeparateFailed, why));
                }
                match if best { engine.best } else { Some(engine.fast) } {
                    Some(model) => return Ok((engine.exe, model)),
                    None => model(),
                }
            }
            Separator::Missing => {
                let program = separator::program(Platform::current()).map(|(_, pin)| pin.bytes);
                let parts = [program, Some(separator::fast_model().bytes), model()];
                Some(parts.into_iter().flatten().sum())
            }
            Separator::Unavailable => {
                let why = "there is no separator for this system";
                return Err(CommandError::new(ErrorCode::SeparateFailed, why));
            }
        };
        if let Some(run) = self.lock().iter_mut().find(|r| r.job.run_id == task.run_id) {
            run.job.missing = missing;
        }
        let why = "it is not installed";
        Err(CommandError::new(ErrorCode::SeparatorMissing, why))
    }

    /// Everything from the audio to the files next to the original.
    async fn work(self: &Arc<Self>, task: Task) -> Result<Saved, Stop> {
        let run_id = task.run_id;
        let (exe, model) = self.engine(&task).await?;
        self.advance(&run_id, |job| job.stage = Stage::Audio)?;
        let (path, folder) = (task.media.clone(), task.dir.clone());
        let (me, item_id) = (Arc::clone(self), task.item.id);
        let stamp = blocking(move || {
            // It could leave before the run was in the list, for `forget_gone` to find it.
            if me.env.history().recording(item_id)?.is_none() {
                return Ok(None);
            }
            std::fs::create_dir_all(&folder).map_err(CommandError::unknown)?;
            Stamp::of(&path)
                .map(Some)
                .map_err(|e| changed(&e.to_string()))
        });
        let stamp = stamp.await?.ok_or(Stop::Canceled)?;
        let tools = self.env.tools().await;
        let gone = || task.gone.clone().wait();
        let about = media::look(&task.media, &tools, gone()).await?;
        let needed = needed(&task, &stamp, about.duration);
        let folder = task.dir.clone();
        blocking(move || {
            if place::fits(&folder, needed) {
                return Ok(());
            }
            let why = format!("it takes {} MB while it works", needed / 1_000_000);
            Err(CommandError::new(ErrorCode::DiskFull, why))
        })
        .await?;

        let audio = task.dir.join("audio.pcm");
        let samples = &media::AUDIO;
        let total = about.duration;
        crate::addon::media::samples(&task.media, &audio, total, samples, &tools, gone()).await?;
        self.advance(&run_id, |job| job.stage = Stage::Separating)?;
        let request = engine::Request {
            exe: &exe,
            model: &model,
            audio: &audio,
            out: &task.dir,
            limits: self.limits,
        };
        let tracks = engine::separate(&request, self.progress(&run_id), gone()).await?;

        self.advance(&run_id, |job| {
            job.stage = Stage::Saving;
            job.progress = None;
            job.eta = None;
        })?;
        let sources = media::Sources {
            original: &task.media,
            about: &about,
            voice: &tracks.voice,
            music: &tracks.music,
            dir: &task.dir,
            english: task.english,
        };
        let mut drafts = Vec::new();
        for (output, place) in &task.outputs {
            let made = media::make(*output, &sources, &tools, gone).await?;
            drafts.push(Draft {
                path: place.clone(),
                body: Body::File(made),
            });
        }
        let ready = Ready {
            drafts,
            stamp,
            item: task.item,
            agreed: task.agreed,
            _dir: Folder(task.dir),
        };
        Ok(self.save(&run_id, ready).await?)
    }

    /// Tells how much is done and how long is left, not more than needed.
    fn progress<'a>(&'a self, run_id: &'a JobId) -> impl FnMut(f64) + 'a {
        let mut began = None;
        let mut shown = (None, None);
        move |done: f64| {
            let took = began.get_or_insert_with(Instant::now).elapsed();
            let eta = (done > 0.0 && took >= ETA_AFTER)
                .then(|| (took.as_secs_f64() * (1.0 - done) / done).ceil() as u64);
            let now = (Some((done * 100.0).floor()), eta);
            if shown != now {
                shown = now;
                self.update(run_id, |job| {
                    job.progress = now.0.map(|percent| percent / 100.0);
                    job.eta = eta;
                });
            }
        }
    }

    /// Puts the files in their place, if the original is still the one they come from. Canceled
    /// while it copies them, it leaves nothing.
    async fn save(self: &Arc<Self>, run_id: &JobId, ready: Ready) -> CmdResult<Saved> {
        let (me, run_id) = (Arc::clone(self), *run_id);
        blocking(move || {
            let entry = me.env.history().recording(ready.item.id)?;
            if entry.is_none_or(|now| now.filepath != ready.item.filepath) {
                return Err(changed("it is no longer in the catalog"));
            }
            let now = Stamp::of(Path::new(&ready.item.filepath));
            if now.map_err(|e| changed(&e.to_string()))? != ready.stamp {
                return Err(changed("the file is not the one there was at the start"));
            }
            let wanted = || me.wants(&run_id);
            match place::put(&ready.drafts, &ready.agreed, &run_id.to_string(), &wanted) {
                Ok(()) => {}
                Err(Failure::Taken(names)) => {
                    return Ok(Saved::Conflict(names, Waiting::Files(Box::new(ready))))
                }
                Err(Failure::Error(e)) => return Err(e),
            }
            if ready.agreed.is_empty() && !wanted() {
                place::take_back(&ready.drafts);
            }
            Ok(Saved::Done)
        })
        .await
    }

    /// Announces how a run ended. Only a failure or a question keeps it in the list.
    async fn finish(&self, run_id: &JobId, result: Result<Saved, Stop>) {
        if let Some(waiting) = self.announce(run_id, result) {
            let removed = blocking(move || {
                drop(waiting);
                Ok(())
            });
            let _ = removed.await;
        }
    }

    /// [`Self::finish`], but for the files of a question nobody will answer, because its run was
    /// canceled meanwhile: they come back, and letting go of them may block (disk).
    fn announce(&self, run_id: &JobId, result: Result<Saved, Stop>) -> Option<Waiting> {
        let mut runs = self.lock();
        let Some(at) = runs.iter().position(|r| r.job.run_id == *run_id) else {
            return match result {
                Ok(Saved::Conflict(_, waiting)) => Some(waiting),
                _ => None,
            };
        };
        let run = &mut runs[at];
        run.job.progress = None;
        run.job.eta = None;
        match result {
            Ok(Saved::Done) => run.job.stage = Stage::Done,
            Ok(Saved::Conflict(names, waiting)) => {
                run.job.stage = Stage::Conflict;
                run.job.conflicts = names;
                run.waiting = Some(waiting);
            }
            Err(Stop::Canceled) => run.job.stage = Stage::Canceled,
            Err(Stop::Failed(CommandError { code, detail })) => {
                // `Unknown` talks about a download.
                let code = match code {
                    ErrorCode::Unknown => ErrorCode::SeparateFailed,
                    code => code,
                };
                run.job.stage = Stage::Error;
                run.job.error = Some(JobError { code, detail });
            }
        }
        self.env.emit(&run.job);
        if matches!(run.job.stage, Stage::Done | Stage::Canceled) {
            runs.remove(at);
        }
        None
    }
}

/// Bytes a run takes in `tmp/`, at most: the audio, the two tracks and the files made from them.
fn needed(task: &Task, stamp: &Stamp, duration: u64) -> u64 {
    let track = media::track_size(duration);
    let on_the_way = track.saturating_mul(3);
    let extra = match task.quality {
        Quality::Best => BEST_EXTRA,
        Quality::Fast => 0,
    };
    let output = |output: &Output| match (output, Format::of(&task.media, *output)) {
        (Output::Karaoke, _) => stamp.size().saturating_add(track / 4),
        (_, Format::Flac) => track,
        _ => track / 4,
    };
    let made = task.outputs.iter().map(|(which, _)| output(which));
    made.fold(on_the_way.saturating_add(extra), u64::saturating_add)
}

#[cfg(test)]
mod tests;
