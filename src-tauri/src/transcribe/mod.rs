//! Transcripts: the captions and the text of a file of the catalog, saved next to it.
//!
//! - One run at a time, in the order they were asked for; a run never takes the slot of a
//!   download. Asking again for a file that is being worked on returns the run it already has.
//! - `queued → captions → audio → transcribing → translating → saving → done`. The captions of the
//!   site come first, unless the person doesn't want them; with good ones the transcriber never
//!   starts. When there are files with those names the run stops in `conflict`, out of the queue,
//!   until `resolve` says whether to replace them.
//! - A translation is saved next to the original, never in its place. What a person wrote in that
//!   language comes first, and a file that has its text already goes straight to `translating`.
//!   When the translation fails the original is saved all the same, so trying again only
//!   translates.
//! - A run is in the list while there is something to do or to say about it: finished and
//!   canceled ones leave it, and a failed one stays until it is tried again or dismissed.
//! - Leaving the list is what stops the work: the run holds the only sender of a channel the
//!   work watches (`Gone`). Canceling, quitting, and losing the catalog entry (deleted, or
//!   replaced by a new download of the same file) all do that.
//! - Nothing is written unless the entry is still there and the file has not changed since the
//!   start. The catalog is updated last.
//! - The logs only get how a run ended and its error code: no titles, paths or text.
//!
//! [`captions`] gets them from the site, [`crate::addon::media`] asks FFmpeg about the file and for its audio,
//! [`engine`] turns that audio into words, [`cues`] makes the text of the two files,
//! [`sentences`] and [`translate`] put it in another language and [`files`] writes them.

pub mod captions;
pub mod cues;
pub mod engine;
pub mod files;
pub mod sentences;
pub mod translate;

use crate::addon::files::{self as place, Draft, Failure, Stamp};
use crate::addon::program::Limits;
use crate::addon::{blocking, changed, media, Gone, Stop, SHUTDOWN_LIMIT};
use crate::deps::catalog::Platform;
use crate::deps::transcriber::{self, Transcriber};
use crate::deps::translator::{self, Translator};
use crate::deps::Tools;
use crate::diagnostics::{elapsed_ms, wire_name};
use crate::history::{History, Recording};
use crate::model::{
    CmdResult, CommandError, ErrorCode, JobError, JobId, MediaKind, MissingModels, Settings,
    TranscribeRequest, TranscriptJob, TranscriptSource, TranscriptStage as Stage,
};
use captions::{Captions, Found, Miss};
use cues::Cue;
use files::Earlier;
use sentences::Sentence;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;
use tokio::sync::{watch, Semaphore};

/// The audio the transcriber takes: 115 MB an hour.
pub const AUDIO: media::Samples = media::Samples {
    channels: 1,
    rate: 16_000,
    silent: ErrorCode::NoSpeech,
    failed: ErrorCode::TranscribeFailed,
};

/// Everything a transcript needs from the outside world; faked in tests.
pub trait TranscriptEnv: Send + Sync + 'static {
    fn settings(&self) -> Arc<Settings>;
    fn tools(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Tools> + Send + '_>>;
    fn transcriber(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Transcriber> + Send + '_>>;
    fn translator(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Translator> + Send + '_>>;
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

/// What a run works on.
struct Task {
    run_id: JobId,
    item: Recording,
    media: PathBuf,
    /// The language the person says is spoken.
    language: Option<String>,
    use_captions: bool,
    translate_to: Option<String>,
    /// Folder of its own, for whatever it leaves on the way.
    dir: PathBuf,
    gone: Gone,
}

/// Everything a run needs to write its files.
struct Ready {
    item: Recording,
    stamp: Stamp,
    drafts: Vec<Draft>,
    /// The text the catalog remembers: the original. A translation of it changes nothing there.
    text: Option<PathBuf>,
    /// Why there is no translation among them, to tell it once they are saved.
    failed: Option<CommandError>,
}

/// What a file says.
enum Text {
    Captions(Vec<Cue>),
    /// Of a song, which has no use for the times.
    Plain(String),
}

impl Text {
    fn sentences(&self) -> Vec<Sentence> {
        match self {
            Text::Captions(cues) => sentences::of_cues(cues),
            Text::Plain(text) => sentences::of_text(text),
        }
    }

    /// The same in another language, given each of its `sentences`.
    fn translated(&self, sentences: &[Sentence], texts: &[String]) -> Self {
        match self {
            Text::Captions(cues) => {
                let end = cues.iter().map(|cue| cue.end).max().unwrap_or_default();
                Text::Captions(sentences::captions(sentences, texts, end))
            }
            Text::Plain(_) => Text::Plain(sentences::text(sentences, texts)),
        }
    }

    fn drafts(&self, media: &Path, kind: MediaKind, language: Option<&str>) -> Vec<Draft> {
        let (srt, text) = match self {
            Text::Captions(cues) => (cues::srt(cues), cues::plain(cues)),
            Text::Plain(text) => (String::new(), text.clone()),
        };
        files::drafts(media, kind, language, srt, text)
    }
}

/// The files with what `text` says. That of hours of speech takes a while to put together.
async fn written(
    text: Arc<Text>,
    media: &Path,
    kind: MediaKind,
    language: Option<String>,
) -> CmdResult<Vec<Draft>> {
    let media = media.to_path_buf();
    blocking(move || Ok(text.drafts(&media, kind, language.as_deref()))).await
}

/// What a translation ended in.
#[derive(Default)]
struct Translation {
    /// None when it failed.
    drafts: Vec<Draft>,
    failed: Option<CommandError>,
    /// The language of the original, if it is known by now.
    from: Option<String>,
}

enum Saved {
    Done,
    Conflict(Vec<String>, Box<Ready>),
}

pub struct Transcripts {
    env: Arc<dyn TranscriptEnv>,
    runs: Mutex<Vec<Run>>,
    /// Held by the run at work, of this list or of another add-on.
    turn: Arc<Semaphore>,
    /// Held while the answer to a `conflict` writes its files, which is out of the queue.
    answer: Semaphore,
    exiting: AtomicBool,
    limits: Limits,
}

/// The text to open for an entry of the catalog: the last one made, a translation or not. May
/// block.
pub fn text_of(history: &History, id: i64) -> CmdResult<Option<PathBuf>> {
    let (item, text) = (history.recording(id)?, history.transcript_of(id)?);
    Ok(item.zip(text).map(|(item, text)| {
        let media = Path::new(&item.filepath);
        files::last(media, item.kind, text.into(), translator::languages())
    }))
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
    pub fn new(env: Arc<dyn TranscriptEnv>, turn: Arc<Semaphore>) -> Arc<Self> {
        Self::with(env, turn, Limits::default())
    }

    /// For tests: nobody waits minutes for a program that hangs.
    pub fn with_limits(env: Arc<dyn TranscriptEnv>, limits: Limits) -> Arc<Self> {
        Self::with(env, Arc::new(Semaphore::new(1)), limits)
    }

    fn with(env: Arc<dyn TranscriptEnv>, turn: Arc<Semaphore>, limits: Limits) -> Arc<Self> {
        Arc::new(Self {
            env,
            runs: Mutex::default(),
            turn,
            answer: Semaphore::new(1),
            exiting: AtomicBool::new(false),
            limits,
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
        let translate_to = language_of(req.translate_to.as_deref())?;
        if let Some(to) = translate_to.as_deref().filter(|to| !translator::knows(to)) {
            return Err(CommandError::unknown(format!("nothing translates to {to}")));
        }
        let me = Arc::clone(self);
        let item = blocking(move || Ok(me.env.history().recording(req.item_id)?))
            .await?
            .ok_or_else(|| changed("it is no longer in the catalog"))?;
        let job = TranscriptJob {
            run_id: JobId::new_v4(),
            item_id: item.id,
            title: item.title.clone(),
            stage: Stage::Queued,
            progress: None,
            // Known already, so that trying again after any failure doesn't ask the site.
            source: (!req.use_captions).then_some(TranscriptSource::Local),
            skipped: None,
            language: language.clone(),
            translate_to: translate_to.clone(),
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
        let task = Task {
            run_id: job.run_id,
            media: PathBuf::from(&item.filepath),
            item,
            language,
            use_captions: req.use_captions,
            translate_to,
            dir: self.env.tmp_dir().join(job.run_id.to_string()),
            gone: Gone::new(gone),
        };
        tokio::spawn(Arc::clone(self).run(task));
        Ok(job)
    }

    /// Whether something uses the transcriber or may still need it, so its files have to stay as
    /// they are.
    pub fn needs_transcriber(&self) -> bool {
        use Stage::{Audio, Captions, Queued, Transcribing};
        let may = |r: &Run| matches!(r.job.stage, Queued | Captions | Audio | Transcribing);
        self.lock().iter().any(may)
    }

    /// The same of the translator.
    pub fn needs_translator(&self) -> bool {
        use Stage::{Audio, Captions, Queued, Transcribing, Translating};
        self.lock().iter().any(|r| {
            let may = matches!(
                r.job.stage,
                Queued | Captions | Audio | Transcribing | Translating
            );
            may && r.job.translate_to.is_some()
        })
    }

    /// The models a run could not go on without; nothing if it doesn't miss any.
    pub fn missing_models(&self, run_id: &JobId) -> Option<Vec<String>> {
        let runs = self.lock();
        let run = runs.iter().find(|r| r.job.run_id == *run_id)?;
        run.job
            .missing
            .as_ref()
            .map(|missing| missing.pairs.clone())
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
        let (ready, agreed) = {
            let mut runs = self.lock();
            let nothing = || CommandError::unknown("there is nothing to replace");
            let run = runs
                .iter_mut()
                .find(|r| r.job.run_id == *run_id)
                .ok_or_else(nothing)?;
            let ready = run.waiting.take().ok_or_else(nothing)?;
            // Under the same lock: from here on it can no longer be canceled.
            run.job.stage = Stage::Saving;
            // The yes is for the files it asked about, and no other.
            let agreed = std::mem::take(&mut run.job.conflicts);
            self.env.emit(&run.job);
            (ready, agreed)
        };
        let result = self.save(run_id, ready, agreed).await;
        self.finish(run_id, result.map_err(Stop::from));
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

    /// Changes a run without a word: the next announcement carries it.
    fn note(&self, run_id: &JobId, change: impl FnOnce(&mut TranscriptJob)) {
        if let Some(run) = self.lock().iter_mut().find(|r| r.job.run_id == *run_id) {
            change(&mut run.job);
        }
    }

    async fn run(self: Arc<Self>, task: Task) {
        let (run_id, dir) = (task.run_id, task.dir.clone());
        let turn = tokio::select! {
            turn = self.turn.acquire() => turn,
            () = task.gone.clone().wait() => return,
        };
        let started = Instant::now();
        // In a task of its own, so that a panic ends the run like any other failure.
        let me = Arc::clone(&self);
        let work = tokio::spawn(async move { me.work(task).await });
        let result = work
            .await
            .unwrap_or_else(|e| Err(CommandError::unknown(e).into()));
        crate::jobs::remove_dir_retrying(&dir).await;
        drop(turn);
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
            "transcript finished"
        );
        self.finish(&run_id, result);
    }

    /// Everything from the site, or from the audio, to the disk.
    async fn work(self: &Arc<Self>, task: Task) -> Result<Saved, Stop> {
        let run_id = task.run_id;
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
        let ready = match (self.earlier(&task).await?, &task.translate_to) {
            // The original is saved already.
            (Some((text, language)), Some(to)) => {
                let made = self.translation(&task, text, language, to).await?;
                if let Some(error) = made.failed {
                    return Err(error.into());
                }
                Ready {
                    drafts: made.drafts,
                    text: None,
                    failed: None,
                    item: task.item,
                    stamp,
                }
            }
            _ => self.make(task, stamp).await?,
        };
        self.advance(&run_id, |job| {
            job.stage = Stage::Saving;
            job.progress = None;
        })?;
        Ok(self.save(&run_id, ready, Vec::new()).await?)
    }

    /// The text of a file that doesn't have it, and its translation.
    async fn make(self: &Arc<Self>, task: Task, stamp: Stamp) -> Result<Ready, Stop> {
        let run_id = task.run_id;
        let first = if task.use_captions {
            Stage::Captions
        } else {
            Stage::Audio
        };
        self.advance(&run_id, |job| job.stage = first)?;
        let tools = self.env.tools().await;
        let duration = media::duration(&task.media, &tools, task.gone.clone().wait()).await?;
        let (original, translated) = self.gather(&task, &tools, duration).await?;

        let kind = task.item.kind;
        let mut drafts = Vec::new();
        let mut failed = None;
        if let Some(Captions {
            cues,
            source,
            language,
            ..
        }) = original
        {
            if !cues::speak(&cues) {
                return Err(CommandError::new(ErrorCode::NoSpeech, "there are no words").into());
            }
            let mut language = language.or_else(|| task.language.clone());
            self.note(&run_id, |job| {
                job.source = Some(source);
                job.language.clone_from(&language);
            });
            // Of a song only the text is saved.
            let text = Arc::new(match kind {
                MediaKind::Video => Text::Captions(cues),
                MediaKind::Audio => blocking(move || Ok(Text::Plain(cues::plain(&cues)))).await?,
            });
            let made = match &task.translate_to {
                Some(to) if translated.is_none() => {
                    let read = Arc::clone(&text);
                    self.translation(&task, read, language.clone(), to).await?
                }
                _ => Translation::default(),
            };
            language = language.or(made.from);
            failed = made.failed;
            drafts = written(text, &task.media, kind, language).await?;
            drafts.extend(made.drafts);
        }
        if let Some(cues) = translated {
            if drafts.is_empty() {
                self.note(&run_id, |job| job.source = Some(TranscriptSource::Captions));
            }
            let (text, to) = (Arc::new(Text::Captions(cues)), task.translate_to.clone());
            drafts.extend(written(text, &task.media, kind, to).await?);
        }
        // The first one is the original, if there is one.
        let text = drafts
            .iter()
            .map(|draft| &draft.path)
            .find(|path| path.extension().is_some_and(|ext| ext == "txt"))
            .cloned();
        Ok(Ready {
            drafts,
            text,
            failed,
            item: task.item,
            stamp,
        })
    }

    /// The transcript the file already has and its language, when it only is to be translated.
    async fn earlier(
        self: &Arc<Self>,
        task: &Task,
    ) -> Result<Option<(Arc<Text>, Option<String>)>, Stop> {
        let Some(to) = task.translate_to.clone() else {
            return Ok(None);
        };
        let me = Arc::clone(self);
        let (id, kind) = (task.item.id, task.item.kind);
        let (media, spoken) = (task.media.clone(), task.language.clone());
        let found = blocking(move || {
            // Only one ymd made.
            let Some(text) = me.env.history().transcript_of(id)? else {
                return Ok(Earlier::Nothing);
            };
            files::earlier(&media, kind, Path::new(&text), spoken.as_deref(), &to)
                .map_err(CommandError::unknown)
        });
        let kept = match found.await? {
            Earlier::Kept(kept) => kept,
            Earlier::Nothing => return Ok(None),
            Earlier::Same => {
                let why = "the text it has is in that language";
                return Err(CommandError::new(ErrorCode::SameLanguage, why).into());
            }
        };
        let text = match kind {
            // It has nothing after the last caption.
            MediaKind::Video => blocking(move || Ok(cues::parse("srt", &kept.body, u64::MAX)))
                .await?
                .map(Text::Captions),
            MediaKind::Audio => Some(Text::Plain(kept.body)),
        };
        let language = kept.language.or_else(|| task.language.clone());
        Ok(text.map(|text| (Arc::new(text), language)))
    }

    /// What the site has, and what the transcriber hears when that is not enough: the original
    /// and, if a person wrote it, the translation. There always is one of the two.
    async fn gather(
        self: &Arc<Self>,
        task: &Task,
        tools: &Tools,
        duration: u64,
    ) -> Result<(Option<Captions>, Option<Vec<Cue>>), Stop> {
        let miss = if task.use_captions {
            match self.captions(task, tools, duration).await {
                Ok(Found {
                    spoken: Ok(captions),
                    translated: None,
                }) if self.hears_better(task, &captions).await => {
                    let language = captions.language.clone();
                    let heard = self.listen(task, tools, duration, None, language).await;
                    let best = match heard {
                        Ok(heard) if !heard.cues.is_empty() => heard,
                        Err(Stop::Canceled) => return Err(Stop::Canceled),
                        _ => captions,
                    };
                    return Ok((Some(best), None));
                }
                Ok(Found {
                    spoken: Ok(captions),
                    translated,
                }) => return Ok((Some(captions), translated)),
                Ok(Found {
                    spoken: Err(miss),
                    translated: Some(cues),
                }) => {
                    let language = task.language.as_deref().or(miss.language.as_deref());
                    if !self.hears(language).await {
                        // Enough to understand the video, and nothing to install for it.
                        return Ok((None, Some(cues)));
                    }
                    let (error, language) = (Some(miss.error), miss.language);
                    let heard = self.listen(task, tools, duration, error, language).await;
                    return match heard {
                        Ok(heard) if !heard.cues.is_empty() => Ok((Some(heard), Some(cues))),
                        Err(Stop::Canceled) => Err(Stop::Canceled),
                        _ => Ok((None, Some(cues))),
                    };
                }
                Ok(Found {
                    spoken: Err(miss), ..
                })
                | Err(miss) => Some(miss),
            }
        } else {
            None
        };
        let (error, language) = miss.map_or((None, None), |m| (Some(m.error), m.language));
        let heard = self.listen(task, tools, duration, error, language).await?;
        Ok((Some(heard), None))
    }

    /// Whether to translate what the transcriber hears and not these captions: automatic ones can
    /// come without any punctuation, and then a translation doesn't know where sentences end.
    async fn hears_better(&self, task: &Task, captions: &Captions) -> bool {
        let language = task.language.as_deref().or(captions.language.as_deref());
        task.translate_to.is_some()
            && task.translate_to.as_deref() != language
            && captions.source == TranscriptSource::AutoCaptions
            && !captions.punctuated
            && self.hears(language).await
    }

    /// Whether the transcriber is there and knows `language`.
    async fn hears(&self, language: Option<&str>) -> bool {
        language.is_none_or(transcriber::speaks)
            && matches!(self.env.transcriber().await, Transcriber::Ready(_))
    }

    /// Translates `text`, which is in `language` if it is known. Only a cancel is an error: any
    /// other failure is told once the original is saved.
    async fn translation(
        &self,
        task: &Task,
        text: Arc<Text>,
        language: Option<String>,
        to: &str,
    ) -> Result<Translation, Stop> {
        self.advance(&task.run_id, |job| {
            job.stage = Stage::Translating;
            job.progress = Some(0.0);
            job.language.clone_from(&language);
        })?;
        let read = Arc::clone(&text);
        let sentences = Arc::new(blocking(move || Ok(read.sentences())).await?);
        let (code, why, from, missing) = match self
            .translate(task, &sentences, language.as_deref(), to)
            .await
        {
            Ok(made) => {
                let (media, kind, to) = (task.media.clone(), task.item.kind, to.to_string());
                let drafts = blocking(move || {
                    let text = text.translated(&sentences, &made.texts);
                    Ok(text.drafts(&media, kind, Some(&to)))
                });
                return Ok(Translation {
                    drafts: drafts.await?,
                    failed: None,
                    from: Some(made.from),
                });
            }
            Err(translate::Miss::Stopped(Stop::Canceled)) => return Err(Stop::Canceled),
            Err(translate::Miss::Stopped(Stop::Failed(e))) => (e.code, e.detail, None, None),
            Err(translate::Miss::Same) => {
                let why = "it is in that language already".to_string();
                (ErrorCode::SameLanguage, why, Some(to.to_string()), None)
            }
            Err(translate::Miss::Models { from, pairs }) => {
                let missing = self.size_of(pairs).await;
                let why = "it is not installed".to_string();
                (ErrorCode::TranslatorMissing, why, from, Some(missing))
            }
        };
        let from = language.or(from);
        self.note(&task.run_id, |job| {
            job.missing = missing;
            job.language.clone_from(&from);
        });
        Ok(Translation {
            drafts: Vec::new(),
            failed: Some(CommandError::new(code, why)),
            from,
        })
    }

    /// Those models, and what there is to download with them.
    async fn size_of(&self, pairs: Vec<String>) -> MissingModels {
        let program = match self.env.translator().await {
            Translator::Ready(_) => None,
            _ => translator::program(Platform::current()).map(|(_, pin)| pin),
        };
        let models = pairs.iter().filter_map(|pair| translator::model(pair));
        let size = program.into_iter().chain(models).map(|pin| pin.bytes).sum();
        MissingModels { pairs, size }
    }

    async fn translate(
        &self,
        task: &Task,
        sentences: &Arc<Vec<Sentence>>,
        from: Option<&str>,
        to: &str,
    ) -> Result<translate::Translated, translate::Miss> {
        let impossible = |why| CommandError::new(ErrorCode::TranslateFailed, why);
        if from == Some(to) {
            return Err(translate::Miss::Same);
        }
        if from.is_some_and(|from| !translator::knows(from)) {
            return Err(impossible("there is no model for the language it is in").into());
        }
        let route = from.map_or_else(Vec::new, |from| translator::route(from, to));
        let engine = match self.env.translator().await {
            Translator::Ready(engine) => engine,
            Translator::Missing => {
                let from = from.map(str::to_string);
                return Err(translate::Miss::Models { from, pairs: route });
            }
            Translator::Unavailable => {
                return Err(impossible("there is no translator for this system").into())
            }
        };
        let request = translate::Request {
            engine: &engine,
            sentences: Arc::clone(sentences),
            from,
            to,
            dir: &task.dir,
            limits: self.limits,
        };
        let progress = self.percent(&task.run_id);
        translate::translate(&request, progress, task.gone.clone().wait()).await
    }

    /// Tells how much is done, from 0 to 1, each time it is one more of a hundred.
    fn percent<'a>(&'a self, run_id: &'a JobId) -> impl FnMut(f64) + 'a {
        let mut shown = None;
        move |done: f64| {
            let percent = (done * 100.0).floor();
            if shown != Some(percent) {
                shown = Some(percent);
                self.update(run_id, |job| job.progress = Some(percent / 100.0));
            }
        }
    }

    /// [`Self::update`] for a run at work: canceled, it goes no further.
    fn advance(&self, run_id: &JobId, change: impl FnOnce(&mut TranscriptJob)) -> Result<(), Stop> {
        self.update(run_id, change)
            .then_some(())
            .ok_or(Stop::Canceled)
    }

    /// The captions the site has for the file, and those in the language to translate it to.
    async fn captions(
        self: &Arc<Self>,
        task: &Task,
        tools: &Tools,
        duration: u64,
    ) -> Result<Found, Miss> {
        let none = |why| CommandError::new(ErrorCode::NoCaptions, why);
        if task.item.clip {
            let why = "it is a section, and the captions are for the whole video";
            return Err(none(why).into());
        }
        let me = Arc::clone(self);
        // yt-dlp gets a throwaway copy of the jar (deleted when `_jar` drops).
        let (auth_args, _jar) = blocking(move || {
            crate::auth::cookies::ephemeral_args(&me.env.auth_args(), &me.env.tmp_dir())
        })
        .await?;
        let settings = self.env.settings();
        let request = captions::Request {
            item: &task.item,
            spoken: task.language.as_deref(),
            translate_to: task.translate_to.as_deref(),
            duration,
            dir: &task.dir,
            tools,
            network: &settings.network,
            auth_args: &auth_args,
        };
        let mut found = captions::fetch(&request, || task.gone.clone().wait()).await?;
        let speaks = |cues: &Vec<Cue>| cues::speak(cues);
        found.translated = found.translated.filter(speaks);
        found.spoken = found.spoken.and_then(|captions| {
            if speaks(&captions.cues) {
                return Ok(captions);
            }
            Err(Miss {
                error: none("the captions of the site have no words"),
                language: captions.language,
            })
        });
        Ok(found)
    }

    /// The same from the audio of the file, with the transcriber. `error` is why the captions of
    /// the site are no good, if they were asked for, and `site` the language it says is spoken.
    async fn listen(
        &self,
        task: &Task,
        tools: &Tools,
        duration: u64,
        error: Option<CommandError>,
        site: Option<String>,
    ) -> Result<Captions, Stop> {
        let run_id = &task.run_id;
        let language = task.language.clone().or(site);
        let skipped = error.as_ref().map(|e| e.code);
        // Canceling also makes yt-dlp fail.
        self.advance(run_id, |job| {
            job.language.clone_from(&language);
            job.skipped = skipped;
        })?;
        let speaks = language.as_deref().is_none_or(transcriber::speaks);
        let transcriber = self.env.transcriber().await;
        let site_failed = skipped.is_some_and(|code| code != ErrorCode::NoCaptions);
        let ready = speaks && matches!(transcriber, Transcriber::Ready(_));
        if !ready && (site_failed || transcriber == Transcriber::Unavailable) {
            // What is left is the site, and what went wrong there.
            let none = "there is no transcriber for this system";
            let none = || CommandError::new(ErrorCode::TranscribeFailed, none);
            return Err(error.unwrap_or_else(none).into());
        }
        self.advance(run_id, |job| job.source = Some(TranscriptSource::Local))?;
        if !speaks {
            let why = "the transcriber does not know this language";
            return Err(CommandError::new(ErrorCode::LanguageUnsupported, why).into());
        }
        let Transcriber::Ready(engine) = transcriber else {
            let why = error.map_or_else(|| "it is not installed".into(), |e| e.detail);
            return Err(CommandError::new(ErrorCode::TranscriberMissing, why).into());
        };

        self.advance(run_id, |job| job.stage = Stage::Audio)?;
        let audio = task.dir.join("audio.pcm");
        let gone = || task.gone.clone().wait();
        media::samples(&task.media, &audio, duration, &AUDIO, tools, gone()).await?;
        self.advance(run_id, |job| job.stage = Stage::Transcribing)?;
        let request = engine::Request {
            engine: &engine,
            audio: &audio,
            language: language.as_deref(),
            total: duration,
            limits: self.limits,
        };
        let cues = engine::transcribe(&request, self.percent(run_id), gone).await?;
        Ok(Captions {
            cues,
            source: TranscriptSource::Local,
            language,
            // The transcriber writes it.
            punctuated: true,
        })
    }

    /// Writes the files, if the video is still the one the text is for.
    /// `agreed` are the names of those it may replace.
    async fn save(
        self: &Arc<Self>,
        run_id: &JobId,
        ready: Ready,
        agreed: Vec<String>,
    ) -> CmdResult<Saved> {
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
            match place::put(&ready.drafts, &agreed, &tag, &|| true) {
                Ok(()) => {}
                Err(Failure::Taken(names)) => return Ok(Saved::Conflict(names, Box::new(ready))),
                Err(Failure::Error(e)) => return Err(e),
            }
            if let Some(text) = &ready.text {
                history
                    .set_transcript(ready.item.id, text)
                    .inspect_err(|_| {
                        // Or trying again would find its own files in the way.
                        if agreed.is_empty() {
                            place::take_back(&ready.drafts);
                        }
                    })?;
            }
            ready.failed.map_or(Ok(Saved::Done), Err)
        })
        .await
    }

    /// Announces how a run ended. Only a failure or a question keeps it in the list.
    fn finish(&self, run_id: &JobId, result: Result<Saved, Stop>) {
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
                run.waiting = Some(*ready);
            }
            Err(Stop::Canceled) => run.job.stage = Stage::Canceled,
            Err(Stop::Failed(CommandError { code, detail })) => {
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
        if matches!(run.job.stage, Stage::Done | Stage::Canceled) {
            runs.remove(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text of hours of speech takes a while, and the downloads go on meanwhile.
    #[test]
    fn the_files_are_written_out_where_it_may_block() {
        let text = Arc::new(Text::Plain("Hola.\n".into()));
        let work = written(text, Path::new("a.mp3"), MediaKind::Audio, None);
        assert!(crate::addon::waits_for_a_thread(work));
    }
}
