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
//! - A video can have its captions in the picture too: `saving → burning → done`, once its text is
//!   saved, so whatever happens to it leaves the text. It is made from what the file of the text
//!   says, with what a person corrected, and one that has its text already goes straight there.
//!   Files in its way, or in that of its text, are asked about before its turn if their names are
//!   known by then. With an answer it goes to the end of the queue.
//! - A run is in the list while there is something to do or to say about it: finished and
//!   canceled ones leave it, and a failed one stays until it is tried again or dismissed.
//! - Leaving the list is what stops the work: the run holds the only sender of a channel the
//!   work watches (`Gone`). Canceling, quitting, and losing the catalog entry (deleted, or
//!   replaced by a new download of the same file) all do that. One that is writing its text ends
//!   that first, which takes no time, and then stops.
//! - Nothing is written unless the entry is still there and the file has not changed since the
//!   start. The catalog is updated last.
//! - The logs only get how a run ended and its error code: no titles, paths or text.
//!
//! [`captions`] gets them from the site, [`crate::addon::media`] asks FFmpeg about the file and for its audio,
//! [`engine`] turns that audio into words, [`cues`] makes the text of the two files,
//! [`sentences`] and [`translate`] put it in another language, [`files`] writes them and
//! [`picture`] makes the video.

pub mod captions;
pub mod cues;
pub mod engine;
pub mod files;
pub mod picture;
pub mod sentences;
pub mod translate;

use crate::addon::files::{self as place, Body, Draft, Failure, Stamp};
use crate::addon::program::Limits;
use crate::addon::runs::{self, Job, Runs, Started, Ticket};
use crate::addon::{blocking, changed, media, Gone, Stop, SHUTDOWN_LIMIT};
use crate::deps::catalog::Platform;
use crate::deps::transcriber::{self, Transcriber};
use crate::deps::translator::{self, Translator};
use crate::deps::Tools;
use crate::diagnostics::{elapsed_ms, wire_name};
use crate::history::{History, Recording};
use crate::model::{
    CmdResult, CommandError, ErrorCode, JobId, MediaKind, MissingModels, Settings,
    TranscribeRequest, TranscriptJob, TranscriptSource, TranscriptStage as Stage,
};
use captions::{Captions, Found, Miss};
use cues::Cue;
use files::{Earlier, Written};
use picture::Film;
use sentences::Sentence;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Semaphore;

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
    /// Whether ymd speaks English: the name of the video with its captions does too.
    fn english(&self) -> bool;
    fn tmp_dir(&self) -> PathBuf;
    fn history(&self) -> &History;
    fn emit(&self, job: &TranscriptJob);
}

impl Job for TranscriptJob {
    fn run_id(&self) -> JobId {
        self.run_id
    }
    fn item_id(&self) -> i64 {
        self.item_id
    }
    fn end(&mut self, how: Result<(), Stop>) {
        self.stage = match how {
            Ok(()) => Stage::Done,
            Err(Stop::Canceled) => Stage::Canceled,
            Err(Stop::Failed(e)) => {
                let unknown = match self.only_video {
                    true => ErrorCode::VideoFailed,
                    false => ErrorCode::TranscribeFailed,
                };
                self.error = Some(runs::reason(e, unknown));
                Stage::Error
            }
        };
    }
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
    /// Whether to make a video with its captions in the picture.
    video: bool,
    /// The text for that video, once it is saved: the video is all that is left.
    text: Option<Written>,
    /// Whether the name of that video is in English.
    english: bool,
    /// Names of the files that may be replaced.
    agreed: Vec<String>,
    /// Folder of its own, for whatever it leaves on the way.
    dir: PathBuf,
    gone: Gone,
}

impl Task {
    /// Where the video with its captions goes.
    fn place(&self, language: Option<&str>) -> PathBuf {
        picture::place(&self.media, language, self.english)
    }

    /// The files it will write, those that can be told before it starts.
    fn names(&self) -> Vec<PathBuf> {
        if let Some(text) = &self.text {
            return vec![self.place(text.language.as_deref())];
        }
        let language = self.translate_to.as_deref().or(self.language.as_deref());
        let Some(language) = language else {
            return Vec::new();
        };
        let named = |ext| files::named(&self.media, Some(language), ext);
        vec![named("srt"), named("txt"), self.place(Some(language))]
    }

    /// Of the files that may be replaced, those of `drafts`: a yes to others says nothing of them.
    fn agreed_of(&self, drafts: &[Draft]) -> Vec<String> {
        let names = drafts.iter().map(|draft| place::name(&draft.path));
        names.filter(|name| self.agreed.contains(name)).collect()
    }
}

/// Everything a run needs to write its files.
struct Ready {
    task: Task,
    stamp: Stamp,
    drafts: Vec<Draft>,
    /// The text the catalog remembers: the original. A translation of it changes nothing there.
    text: Option<PathBuf>,
    /// The one among them that goes in the picture of the video, if there is one to make.
    captions: Option<Written>,
    /// Why there is no translation among them, to tell it once they are saved.
    failed: Option<CommandError>,
}

/// What to go on with once there is an answer.
enum Waiting {
    /// Nothing is written yet, or only the video is left.
    Work(Box<Task>),
    Files(Box<Ready>),
}

/// What is kept with a run.
#[derive(Default)]
struct Kept {
    /// While it waits in `conflict`.
    waiting: Option<Waiting>,
    /// So that trying again only makes the video.
    left: Option<Left>,
    /// Nobody wants it any more, but it was writing its text.
    unwanted: bool,
}

/// The text that is saved, of a run that still has to make its video.
struct Left {
    spoken: Option<String>,
    translate_to: Option<String>,
    text: Written,
}

impl Left {
    /// Whether it is what somebody asks for now.
    fn is(&self, spoken: Option<&str>, translate_to: Option<&str>) -> bool {
        let same = spoken.is_none() || spoken == self.spoken.as_deref();
        same && translate_to == self.translate_to.as_deref()
    }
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
    /// The text, and now it is the turn of the video.
    Text(Box<Task>),
    Conflict(Vec<String>, Waiting),
}

pub struct Transcripts {
    env: Arc<dyn TranscriptEnv>,
    runs: Runs<TranscriptJob, Kept>,
    /// Held by the run at work, of this list or of another add-on.
    turn: Arc<Semaphore>,
    /// Held while the answer to a `conflict` writes its files, which is out of the queue.
    answer: Semaphore,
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

/// The video made of an entry of the catalog with its captions in `language`, to open it. May block.
pub fn video_of(history: &History, id: i64, language: Option<&str>) -> CmdResult<Option<PathBuf>> {
    let language = language_of(language)?;
    let item = history.recording(id)?;
    Ok(item.and_then(|item| picture::made(Path::new(&item.filepath), language.as_deref())))
}

/// The text ymd wrote of `item`, if it is still there: the original, or its translation. May block.
pub fn made(
    history: &History,
    item: &Recording,
    translation: Option<&str>,
) -> CmdResult<Option<files::Written>> {
    let media = Path::new(&item.filepath);
    if translation.is_some() {
        return Ok(files::written(media, item.kind, translation));
    }
    let text = history.transcript_of(item.id)?;
    Ok(text.and_then(|text| files::original(media, item.kind, Path::new(&text))))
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
        let announce = Arc::clone(&env);
        Arc::new(Self {
            env,
            runs: Runs::new(move |job| announce.emit(job)),
            turn,
            answer: Semaphore::new(1),
            limits,
        })
    }

    pub fn list(&self) -> Vec<TranscriptJob> {
        self.runs.list()
    }

    /// A run of the list.
    pub fn job(&self, run_id: &JobId) -> Option<TranscriptJob> {
        self.runs.with(run_id, |job, _| job.clone())
    }

    /// Whether there is something to translate with.
    pub async fn can_translate(&self) -> bool {
        matches!(self.env.translator().await, Translator::Ready(_))
    }

    /// What a work as heavy as one of these has to wait for.
    pub fn turn(&self) -> &Arc<Semaphore> {
        &self.turn
    }

    /// Folders in `tmp/` that are in use.
    pub fn ids(&self) -> HashSet<JobId> {
        self.runs.ids()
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
        let video = req.video && item.kind == MediaKind::Video;
        let use_captions = req.use_captions && item.url.is_some();
        let job = TranscriptJob {
            run_id: JobId::new_v4(),
            item_id: item.id,
            title: item.title.clone(),
            stage: Stage::Queued,
            progress: None,
            // Known already, so that trying again after any failure doesn't ask the site.
            source: (!use_captions).then_some(TranscriptSource::Local),
            skipped: None,
            language: language.clone(),
            translate_to: translate_to.clone(),
            video,
            only_video: false,
            missing: None,
            conflicts: Vec::new(),
            error: None,
        };
        let ticket = || Some(runs::take_ticket(&self.turn));
        let (gone, ticket) = match self.runs.start(&job, ticket) {
            Started::New(gone, ticket) => (gone, ticket),
            Started::Joined(job) => return Ok(job),
            Started::Closed => return Err(CommandError::unknown("ymd is closing")),
        };
        // From the one that failed. What else it had is of no use to this one.
        let text = self.runs.with(&job.run_id, |_, kept| {
            let left = std::mem::take(kept)
                .left
                .filter(|left| video && left.is(language.as_deref(), translate_to.as_deref()));
            let text = left.as_ref().map(|left| left.text.clone());
            // It can fail again.
            kept.left = left;
            text
        });
        let task = Task {
            run_id: job.run_id,
            media: PathBuf::from(&item.filepath),
            item,
            language,
            use_captions,
            translate_to,
            video,
            text: text.flatten(),
            english: self.env.english(),
            agreed: Vec::new(),
            dir: self.env.tmp_dir().join(job.run_id.to_string()),
            gone,
        };
        tokio::spawn(Arc::clone(self).run(task, ticket));
        Ok(job)
    }

    /// Whether something uses the transcriber or may still need it, so its files have to stay as
    /// they are.
    pub fn needs_transcriber(&self) -> bool {
        use Stage::{Audio, Captions, Queued, Transcribing};
        let may = |stage| matches!(stage, Queued | Captions | Audio | Transcribing);
        self.runs.any(|job| may(job.stage) && !job.only_video)
    }

    /// The same of the translator.
    pub fn needs_translator(&self) -> bool {
        use Stage::{Audio, Captions, Queued, Transcribing, Translating};
        self.runs.any(|job| {
            let may = matches!(
                job.stage,
                Queued | Captions | Audio | Transcribing | Translating
            );
            may && job.translate_to.is_some() && !job.only_video
        })
    }

    /// The models a run could not go on without; nothing if it doesn't miss any.
    pub fn missing_models(&self, run_id: &JobId) -> Option<Vec<String>> {
        self.runs
            .with(run_id, |job, _| Some(job.missing.as_ref()?.pairs.clone()))?
    }

    /// Stops a run, or forgets one that failed.
    pub fn cancel(&self, run_id: &JobId) {
        self.drop_runs(|job| job.run_id == *run_id);
    }

    /// Answers a `conflict`: replace the files that are there, or leave them and go no further.
    pub async fn resolve(self: &Arc<Self>, run_id: &JobId, replace: bool) -> CmdResult<()> {
        if !replace {
            self.drop_runs(|job| job.run_id == *run_id && job.stage == Stage::Conflict);
            return Ok(());
        }
        // Before looking for the run, so that `shutdown` either waits for it or takes it away.
        let _writing = self.answer.acquire().await;
        let answered = self.runs.change(run_id, |job, kept| {
            let waiting = kept.waiting.take()?;
            // With the list held: from here on the files can no longer be canceled.
            job.stage = match &waiting {
                Waiting::Work(_) => Stage::Queued,
                Waiting::Files(_) => Stage::Saving,
            };
            // The yes is for the files it asked about, and no other.
            Some((waiting, std::mem::take(&mut job.conflicts)))
        });
        let nothing = || CommandError::unknown("there is nothing to replace");
        let (waiting, agreed) = answered.ok_or_else(nothing)?;
        match waiting {
            Waiting::Work(mut task) => {
                task.agreed = agreed;
                self.queue(*task);
            }
            Waiting::Files(mut ready) => {
                ready.task.agreed = agreed;
                match self.save(*ready, Stage::Queued).await {
                    Ok(Saved::Text(task)) => self.queue(*task),
                    ended => self.finish(run_id, ended),
                }
            }
        }
        Ok(())
    }

    /// Goes on with a run that had an answer, at the end of the queue.
    fn queue(self: &Arc<Self>, task: Task) {
        let ticket = runs::take_ticket(&self.turn);
        tokio::spawn(Arc::clone(self).run(task, ticket));
    }

    /// Stops the runs whose entry is no longer in the catalog. May block (SQLite).
    pub fn forget_gone(&self) {
        let orphans = self.runs.orphans(self.env.history());
        self.drop_runs(|job| orphans.contains(&job.item_id));
    }

    /// Stops everything and waits, not for long, until nothing is running.
    pub async fn shutdown(&self) {
        self.runs.close();
        self.drop_runs(|_| true);
        let idle = async { tokio::join!(self.turn.acquire(), self.answer.acquire()) };
        if tokio::time::timeout(SHUTDOWN_LIMIT, idle).await.is_err() {
            log::warn!("transcript: closing without waiting any longer");
        }
    }

    /// Stops runs. One that is writing its text is left alone: it ends at once, and there is no
    /// video after it.
    fn drop_runs(&self, which: impl Fn(&TranscriptJob) -> bool) {
        // All of them, and before the rest: whichever starts to write meanwhile finds it.
        for job in self.runs.list().iter().filter(|job| which(job)) {
            self.runs.with(&job.run_id, |_, kept| kept.unwanted = true);
        }
        self.runs
            .take_out(|job| job.stage != Stage::Saving && which(job));
    }

    async fn run(self: Arc<Self>, task: Task, ticket: Ticket) {
        let (run_id, dir, gone) = (task.run_id, task.dir.clone(), task.gone.clone());
        // It keeps its place in the queue meanwhile, and gives it up to ask.
        let looked = tokio::select! {
            looked = self.look_first(task) => looked,
            () = gone.clone().wait() => return,
        };
        let task = match looked {
            Ok(Ok(task)) => task,
            Ok(Err(conflict)) => return self.finish(&run_id, Ok(conflict)),
            Err(e) => return self.finish(&run_id, Err(e.into())),
        };
        let turn = tokio::select! {
            turn = ticket => turn,
            () = gone.wait() => return,
        };
        let started = Instant::now();
        // In a task of its own, so that a panic ends the run like any other failure.
        let me = Arc::clone(&self);
        let work = tokio::spawn(async move { me.work(task).await });
        let result = work
            .await
            .unwrap_or_else(|e| Err(CommandError::unknown(e).into()));
        crate::tmp::remove_dir_retrying(&dir).await;
        drop(turn);
        let (outcome, code) = match &result {
            Ok(Saved::Done | Saved::Text(_)) => ("done", String::new()),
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

    /// What can be told before working for minutes: whether the folder takes files and, with a video to
    /// make, whether its text is there already and whether the names are taken.
    async fn look_first(self: &Arc<Self>, mut task: Task) -> CmdResult<Result<Task, Saved>> {
        let me = Arc::clone(self);
        let looked = blocking(move || {
            if let Some(folder) = task.media.parent() {
                place::accepts(folder)?;
            }
            if !task.video {
                return Ok((task, Vec::new()));
            }
            if !task.text.as_ref().is_some_and(|text| text.file.is_file()) {
                task.text = me.text_for(&task)?;
            }
            let names = task.names();
            let names = || names.iter().map(PathBuf::as_path);
            let listed = place::listed(names(), me.env.history())?;
            if !listed.is_empty() {
                return Err(me.in_catalog(&task.run_id, listed));
            }
            let taken = place::in_the_way(names(), &task.agreed);
            Ok((task, taken))
        });
        let (task, taken) = looked.await?;
        let only_video = task.text.is_some();
        self.runs.change(&task.run_id, |job, _| {
            let news = job.only_video != only_video;
            job.only_video = only_video;
            news.then_some(())
        });
        if taken.is_empty() {
            return Ok(Ok(task));
        }
        Ok(Err(Saved::Conflict(taken, Waiting::Work(Box::new(task)))))
    }

    /// Says which files of the catalog are where the ones of a run would go.
    fn in_catalog(&self, run_id: &JobId, names: Vec<String>) -> CommandError {
        self.runs.with(run_id, |job, _| job.conflicts = names);
        place::in_catalog()
    }

    /// The text the file has, when the video can be made from it as it is. May block.
    fn text_for(&self, task: &Task) -> CmdResult<Option<Written>> {
        let Some(text) = self.env.history().transcript_of(task.item.id)? else {
            return Ok(None);
        };
        let spoken = task.language.as_deref();
        let text = files::kept(&task.media, task.item.kind, Path::new(&text), spoken);
        let to = task.translate_to.as_deref();
        let text = text.filter(|text| to.is_none() || to == text.language.as_deref());
        Ok(text.map(|mut text| {
            text.language = text.language.or_else(|| task.language.clone());
            text
        }))
    }

    async fn work(self: &Arc<Self>, task: Task) -> Result<Saved, Stop> {
        if task.text.is_some() {
            return self.film(task).await;
        }
        match self.write_down(task).await? {
            Saved::Text(task) => self.film(*task).await,
            ended => Ok(ended),
        }
    }

    /// Everything from the site, or from the audio, to the disk.
    async fn write_down(self: &Arc<Self>, task: Task) -> Result<Saved, Stop> {
        let run_id = task.run_id;
        let stamp = self.begin(&task).await?;
        let ready = match (self.earlier(&task).await?, &task.translate_to) {
            // The original is saved already.
            (Some((written, text)), Some(to)) => {
                let language = written.language.clone().or_else(|| task.language.clone());
                let made = self.translation(&task, text, language, to).await?;
                if let Some(error) = made.failed {
                    if !(task.video && error.code == ErrorCode::SameLanguage) {
                        return Err(error.into());
                    }
                    // Nobody knew until it was read, and the video only needs that text.
                    let language = Some(to.clone());
                    let text = Written {
                        language,
                        ..written
                    };
                    return self.go_on(task, text, Stage::Burning);
                }
                let captions = captions_among(&task, &made.drafts, None);
                Ready {
                    drafts: made.drafts,
                    text: None,
                    captions,
                    failed: None,
                    task,
                    stamp,
                }
            }
            _ => self.make(task, stamp).await?,
        };
        self.runs.advance(&run_id, |job| {
            job.stage = Stage::Saving;
            job.progress = None;
        })?;
        self.save(ready, Stage::Burning).await
    }

    /// Makes the folder of a run, if there still is something to do.
    async fn begin(self: &Arc<Self>, task: &Task) -> Result<Stamp, Stop> {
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
        stamp.await?.ok_or(Stop::Canceled)
    }

    /// The text of a file that doesn't have it, and its translation.
    async fn make(self: &Arc<Self>, task: Task, stamp: Stamp) -> Result<Ready, Stop> {
        let run_id = task.run_id;
        let first = if task.use_captions {
            Stage::Captions
        } else {
            Stage::Audio
        };
        self.runs.advance(&run_id, |job| job.stage = first)?;
        let tools = self.env.tools().await;
        let duration = media::duration(&task.media, &tools, task.gone.clone().wait()).await?;
        let (original, translated) = self.gather(&task, &tools, duration).await?;

        let kind = task.item.kind;
        let mut drafts = Vec::new();
        let mut spoken = None;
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
            self.runs.with(&run_id, |job, _| {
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
            // The video doesn't need a translation to have its captions in the language asked for.
            failed = made
                .failed
                .filter(|e| !(task.video && e.code == ErrorCode::SameLanguage));
            spoken.clone_from(&language);
            drafts = written(text, &task.media, kind, language).await?;
            drafts.extend(made.drafts);
        }
        if let Some(cues) = translated {
            if drafts.is_empty() {
                self.runs.with(&run_id, |job, _| {
                    job.source = Some(TranscriptSource::Captions)
                });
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
        let captions = match failed {
            None => captions_among(&task, &drafts, spoken),
            Some(_) => None,
        };
        Ok(Ready {
            drafts,
            text,
            captions,
            failed,
            task,
            stamp,
        })
    }

    /// The transcript the file already has, when it only is to be translated, and what it says.
    async fn earlier(self: &Arc<Self>, task: &Task) -> Result<Option<(Written, Arc<Text>)>, Stop> {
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
        let body = kept.body;
        let text = match kind {
            // It has nothing after the last caption.
            MediaKind::Video => blocking(move || Ok(cues::parse("srt", &body, u64::MAX)))
                .await?
                .map(Text::Captions),
            MediaKind::Audio => Some(Text::Plain(body)),
        };
        Ok(text.map(|text| (kept.text, Arc::new(text))))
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
        self.runs.advance(&task.run_id, |job| {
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
        self.runs.with(&task.run_id, |job, _| {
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
                // Canceled, this ends in a moment.
                let _ = self
                    .runs
                    .advance(run_id, |job| job.progress = Some(percent / 100.0));
            }
        }
    }

    /// The captions the site has for the file, and those in the language to translate it to.
    async fn captions(
        self: &Arc<Self>,
        task: &Task,
        tools: &Tools,
        duration: u64,
    ) -> Result<Found, Miss> {
        let none = |why| CommandError::new(ErrorCode::NoCaptions, why);
        let Some(url) = task.item.site() else {
            let why = "it is a section, and the captions are for the whole video";
            return Err(none(why).into());
        };
        let me = Arc::clone(self);
        // yt-dlp gets a throwaway copy of the jar (deleted when `_jar` drops).
        let (auth_args, _jar) = blocking(move || {
            crate::auth::cookies::ephemeral_args(&me.env.auth_args(), &me.env.tmp_dir())
        })
        .await?;
        let settings = self.env.settings();
        let request = captions::Request {
            url,
            video_id: task.item.video_id.as_deref(),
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
        self.runs.advance(run_id, |job| {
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
        self.runs
            .advance(run_id, |job| job.source = Some(TranscriptSource::Local))?;
        if !speaks {
            let why = "the transcriber does not know this language";
            return Err(CommandError::new(ErrorCode::LanguageUnsupported, why).into());
        }
        let Transcriber::Ready(engine) = transcriber else {
            let why = error.map_or_else(|| "it is not installed".into(), |e| e.detail);
            return Err(CommandError::new(ErrorCode::TranscriberMissing, why).into());
        };

        self.runs.advance(run_id, |job| job.stage = Stage::Audio)?;
        let audio = task.dir.join("audio.pcm");
        let gone = || task.gone.clone().wait();
        media::samples(&task.media, &audio, duration, &AUDIO, tools, gone()).await?;
        self.runs
            .advance(run_id, |job| job.stage = Stage::Transcribing)?;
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

    /// Whether the file is still the one `task` began with. May block.
    fn is_the_same(&self, task: &Task, stamp: Stamp) -> CmdResult<()> {
        let entry = self.env.history().recording(task.item.id)?;
        if entry.is_none_or(|now| now.filepath != task.item.filepath) {
            return Err(changed("it is no longer in the catalog"));
        }
        let now = Stamp::of(&task.media).map_err(|e| changed(&e.to_string()))?;
        if now != stamp {
            return Err(changed("the file is not the one there was at the start"));
        }
        Ok(())
    }

    /// Writes the files, if the video is still the one the text is for. `then` is the stage of what
    /// comes after them, when there is a video to make.
    async fn save(self: &Arc<Self>, ready: Ready, then: Stage) -> Result<Saved, Stop> {
        let me = Arc::clone(self);
        let saved = blocking(move || {
            let task = &ready.task;
            me.is_the_same(task, ready.stamp)?;
            let agreed = task.agreed_of(&ready.drafts);
            let (tag, history) = (task.run_id.to_string(), me.env.history());
            match place::put(&ready.drafts, &agreed, &tag, &|| true, history) {
                Ok(()) => {}
                Err(Failure::Listed(names)) => return Err(me.in_catalog(&task.run_id, names)),
                Err(Failure::Taken(mut names)) => {
                    // One question for all. Of a file of the catalog there is none: with the text
                    // saved, the run says so.
                    let video = ready.captions.as_ref();
                    let video = video.map(|text| task.place(text.language.as_deref()));
                    let video = || video.as_deref().into_iter();
                    if place::listed(video(), history)?.is_empty() {
                        names.extend(place::taken(video()));
                    }
                    return Ok(Err(Saved::Conflict(names, Waiting::Files(Box::new(ready)))));
                }
                Err(Failure::Error(e)) => return Err(e),
            }
            if let Some(text) = &ready.text {
                history
                    .set_transcript(task.item.id, text)
                    .inspect_err(|_| {
                        // Or trying again would find its own files in the way.
                        if agreed.is_empty() {
                            place::take_back(&ready.drafts);
                        }
                    })?;
            }
            match ready.failed {
                Some(e) => Err(e),
                None => Ok(Ok((ready.task, ready.captions))),
            }
        });
        match saved.await? {
            Ok((task, Some(text))) => self.go_on(task, text, then),
            Ok((_, None)) => Ok(Saved::Done),
            Err(conflict) => Ok(conflict),
        }
    }

    /// With the text saved, what is left is the video: unless nobody wants it any more.
    fn go_on(&self, mut task: Task, text: Written, then: Stage) -> Result<Saved, Stop> {
        let goes_on = self.runs.change(&task.run_id, |job, kept| {
            if kept.unwanted {
                return None;
            }
            kept.left = Some(Left {
                spoken: job.language.clone(),
                translate_to: task.translate_to.clone(),
                text: text.clone(),
            });
            job.stage = then;
            job.progress = None;
            job.only_video = true;
            Some(())
        });
        goes_on.ok_or(Stop::Canceled)?;
        task.text = Some(text);
        Ok(Saved::Text(Box::new(task)))
    }

    /// Makes the video with its captions in the picture, and puts it next to the original.
    async fn film(self: &Arc<Self>, task: Task) -> Result<Saved, Stop> {
        // Its name may not have been known until now, and its turn may have taken long.
        let task = match self.look_first(task).await? {
            Ok(task) => task,
            Err(conflict) => return Ok(conflict),
        };
        let Some(text) = &task.text else {
            return Err(changed("its text is gone").into());
        };
        let run_id = task.run_id;
        self.runs.advance(&run_id, |job| {
            job.stage = Stage::Burning;
            job.progress = Some(0.0);
            if job.translate_to.is_none() {
                // Its name has it, and who opens it has to say which one it is.
                job.language.clone_from(&text.language);
            }
        })?;
        let stamp = self.begin(&task).await?;
        let tools = self.env.tools().await;
        let gone = || task.gone.clone().wait();
        let film = Film::look(&task.media, &tools, gone()).await?;
        let needed = Film::needed(stamp.size());
        let (file, media, length) = (text.file.clone(), task.media.clone(), film.length());
        let cues = blocking(move || {
            // It is made in the folder of ymd, which can be in another disk.
            if let Some(folder) = media.parent() {
                picture::room(folder, needed)?;
            }
            let body = files::read(&file).map_err(|e| changed(&e.to_string()))?;
            let cues = cues::parse("srt", &body, length).filter(|cues| cues::speak(cues));
            let none = "there are no captions in its text";
            cues.ok_or_else(|| CommandError::new(ErrorCode::VideoFailed, none))
        });
        let work = picture::Work {
            cues: cues.await?,
            duration: film.duration,
            args: &film.args(&task.media),
            needed,
            limit: film.limit(),
            failed: ErrorCode::VideoFailed,
            dir: &task.dir,
        };
        let made = picture::put_in(work, &tools, self.percent(&run_id), gone()).await?;
        let drafts = [Draft {
            path: task.place(text.language.as_deref()),
            body: Body::File(made),
        }];
        let me = Arc::clone(self);
        let saved = blocking(move || {
            me.is_the_same(&task, stamp)?;
            let wanted = || me.runs.any(|job| job.run_id == run_id);
            let agreed = task.agreed_of(&drafts);
            let (tag, history) = (run_id.to_string(), me.env.history());
            match place::put(&drafts, &agreed, &tag, &wanted, history) {
                Ok(()) => {}
                Err(Failure::Listed(names)) => return Err(me.in_catalog(&run_id, names)),
                // Somebody made it in these minutes. With a yes, the video is made again.
                Err(Failure::Taken(names)) => {
                    return Ok(Saved::Conflict(names, Waiting::Work(Box::new(task))))
                }
                Err(Failure::Error(e)) => return Err(e),
            }
            if agreed.is_empty() && !wanted() {
                place::take_back(&drafts);
            }
            Ok(Saved::Done)
        });
        Ok(saved.await?)
    }

    /// Announces how a run ended. Only a failure or a question keeps it in the list.
    fn finish(&self, run_id: &JobId, result: Result<Saved, Stop>) {
        match result {
            Ok(Saved::Conflict(names, waiting)) => {
                self.runs.change(run_id, |job, kept| {
                    job.stage = Stage::Conflict;
                    job.progress = None;
                    job.conflicts = names;
                    kept.waiting = Some(waiting);
                    Some(())
                });
            }
            ended => {
                self.runs.finish(run_id, ended.map(|_| ()));
            }
        }
    }
}

/// The text among `drafts` that goes in the picture of the video of `task`, if it makes one: the
/// last captions, which are the translation when there is one. `spoken` is the language of the
/// original.
fn captions_among(task: &Task, drafts: &[Draft], spoken: Option<String>) -> Option<Written> {
    let is_srt = |draft: &&Draft| draft.path.extension().is_some_and(|ext| ext == "srt");
    let last = drafts.iter().rev().find(is_srt).filter(|_| task.video)?;
    Some(Written {
        language: task.translate_to.clone().or(spoken),
        file: last.path.clone(),
    })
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
