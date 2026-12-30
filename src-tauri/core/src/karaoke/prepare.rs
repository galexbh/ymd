//! Getting a song ready to be sung.
//!
//! - One run at a time, in the order they were asked for. It takes turns with the separations and
//!   the transcripts, because all of them need the whole computer.
//! - `queued → lyrics → audio → separating → melody → timing → done`. Whether there is something to
//!   work with is looked at before its turn, and where the words come from before anything heavy.
//! - The words are put in time with what the transcriber hears, in the voice alone and in all of the
//!   song. If the second time fails, the first one is enough. Without a transcriber they can still
//!   be those that a person wrote, by lines, or go with what the site recognized.
//! - Where nobody sings there is nothing to hear: the lines that say when they are sung stay as they
//!   are, and with any others it ends there, before the rest of the work.
//! - Leaving the list is what stops the work, as in the separations.
//! - Everything is made in a folder of `tmp/` that goes when the run ends. A song is saved whole, and
//!   only if its entry is still there and its file has not changed since the start.

use super::timing::{self, voice, Heard, Known};
use super::{
    closing, engine, library, lrclib, lyrics, no_voice, original, unavailable, Karaoke, LONGEST,
};
use crate::addon::files::{fits, Stamp};
use crate::addon::media::{self, Samples};
use crate::addon::runs::{self, Job, Started, Ticket};
use crate::addon::{blocking, changed, Gone, Meter, Stop};
use crate::deps::catalog::Platform;
use crate::deps::karaoke::{self as program, Karaoke as Program};
use crate::deps::separator::{self, Separator};
use crate::deps::transcriber::{self, Transcriber};
use crate::deps::Tools;
use crate::diagnostics::{elapsed_ms, wire_name};
use crate::history::songs::{Lyrics, Song};
use crate::history::Recording;
use crate::model::{
    CmdResult, CommandError, ErrorCode, JobId, KaraokeLyricsFrom, KaraokePrep, KaraokePrepRequest,
    KaraokeStage as Stage, LyricWord, LyricsMarks, LyricsSource,
};
use crate::separate::{engine as separate, media as tracks};
use crate::transcribe::{captions, engine as transcribe};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

/// What the transcriber takes.
const SPEECH: Samples = Samples {
    channels: 1,
    rate: 16_000,
    silent: ErrorCode::NoAudio,
    failed: ErrorCode::KaraokeFailed,
};

impl Job for KaraokePrep {
    fn run_id(&self) -> JobId {
        self.run_id
    }
    fn item_id(&self) -> i64 {
        self.item_id
    }
    fn end(&mut self, how: Result<(), Stop>) {
        (self.progress, self.eta) = (None, None);
        self.stage = match how {
            Ok(()) => Stage::Done,
            Err(Stop::Canceled) => Stage::Canceled,
            Err(Stop::Failed(e)) => {
                self.error = Some(runs::reason(e, ErrorCode::KaraokeFailed));
                Stage::Error
            }
        };
    }
}

pub fn needs_karaoke(stage: Stage) -> bool {
    use Stage::{Audio, Lyrics, Melody, Queued, Separating};
    matches!(stage, Queued | Lyrics | Audio | Separating | Melody)
}

pub fn needs_separator(stage: Stage) -> bool {
    needs_karaoke(stage) && stage != Stage::Melody
}

pub fn needs_transcriber(stage: Stage) -> bool {
    needs_karaoke(stage) || stage == Stage::Timing
}

/// The words that somebody already has, from the song that was just prepared: its folder and how long
/// it is. If it is not the song that they are of, nothing is saved. It may block.
pub struct Given(Box<Words>);

type Words = dyn FnOnce(&Path, u64) -> CmdResult<Lyrics> + Send;

impl Given {
    pub fn new(words: impl FnOnce(&Path, u64) -> CmdResult<Lyrics> + Send + 'static) -> Self {
        Self(Box::new(words))
    }
}

/// Where somebody wants the words from.
enum From {
    Given(Given),
    Written,
    /// Of LRCLIB.
    Found(u64),
    Pasted(Vec<String>),
    Draft,
}

struct Task {
    run_id: JobId,
    item: Recording,
    media: PathBuf,
    /// Folder of its own, for whatever it leaves on the way.
    dir: PathBuf,
    gone: Gone,
}

/// The words, before they have their times.
enum Text {
    /// With when each line is sung, more or less.
    Captions(Vec<(String, u64, u64)>),
    /// The same, but of a recording that could begin sooner or later than this one, or be another
    /// one if it does not last the `same`.
    Timed {
        lines: Vec<(String, u64, u64)>,
        same: bool,
    },
    Lines(Vec<String>),
    Given(Given),
    /// What is heard.
    Draft,
}

/// Who says when each word is sung.
enum Ear {
    Transcriber(transcriber::Engine, Option<String>),
    /// What the site recognized.
    Site(Vec<LyricWord>),
    Nobody,
}

struct Kit {
    karaoke: PathBuf,
    separator: separator::Engine,
}

impl Karaoke {
    pub fn preps(&self) -> Vec<KaraokePrep> {
        self.preps.list()
    }

    /// Queues a song to be prepared, or returns the run it already has under way.
    pub async fn prepare(self: &Arc<Self>, req: KaraokePrepRequest) -> CmdResult<KaraokePrep> {
        let from = match req.lyrics {
            KaraokeLyricsFrom::Written => From::Written,
            KaraokeLyricsFrom::Found { id } => From::Found(id),
            KaraokeLyricsFrom::Pasted { text } => {
                From::Pasted(blocking(move || lyrics::pasted(&text)).await?)
            }
            KaraokeLyricsFrom::Draft => From::Draft,
        };
        self.queues(req.item_id, from).await
    }

    /// The same for a song whose words are already known. Nobody has to hear it.
    pub async fn prepare_with(
        self: &Arc<Self>,
        item_id: i64,
        given: Given,
    ) -> CmdResult<KaraokePrep> {
        self.queues(item_id, From::Given(given)).await
    }

    async fn queues(self: &Arc<Self>, item_id: i64, from: From) -> CmdResult<KaraokePrep> {
        let item = self.recording(item_id).await?;
        let prep = KaraokePrep {
            run_id: JobId::new_v4(),
            item_id: item.id,
            title: item.title.clone(),
            stage: Stage::Queued,
            progress: None,
            eta: None,
            missing: None,
            error: None,
        };
        let ticket = || Some(runs::take_ticket(&self.turn));
        let (gone, ticket) = match self.preps.start(&prep, ticket) {
            Started::New(gone, ticket) => (gone, ticket),
            Started::Joined(prep) => return Ok(prep),
            Started::Closed => return Err(closing()),
        };
        let task = Task {
            run_id: prep.run_id,
            media: PathBuf::from(&item.filepath),
            item,
            dir: self.env.tmp_dir().join(prep.run_id.to_string()),
            gone,
        };
        tokio::spawn(Arc::clone(self).run(task, from, ticket));
        Ok(prep)
    }

    /// Stops a run, or forgets one that failed.
    pub fn cancel(&self, run_id: &JobId) {
        self.preps.take_out(|prep| prep.run_id == *run_id);
    }

    /// Whether a run could not go on without something to install, and whether the transcriber is
    /// part of it.
    pub fn missing_for(&self, run_id: &JobId) -> Option<bool> {
        let code = |prep: &mut KaraokePrep| {
            prep.missing?;
            Some(prep.error.as_ref()?.code == ErrorCode::TranscriberMissing)
        };
        self.preps.with(run_id, |prep, ()| code(prep))?
    }

    async fn run(self: Arc<Self>, task: Task, from: From, ticket: Ticket) {
        let (run_id, dir, gone) = (task.run_id, task.dir.clone(), task.gone.clone());
        // It keeps its place in the queue meanwhile.
        if let Err(e) = self.kit(&run_id).await {
            self.preps.finish(&run_id, Err(e.into()));
            return;
        }
        let turn = tokio::select! {
            turn = ticket => turn,
            () = gone.wait() => return,
        };
        let started = Instant::now();
        // In a task of its own, so that a panic ends the run like any other failure.
        let me = Arc::clone(&self);
        let work = tokio::spawn(async move { me.work(&task, from).await });
        let result = work
            .await
            .unwrap_or_else(|e| Err(CommandError::unknown(e).into()));
        crate::tmp::remove_dir_retrying(&dir).await;
        let (outcome, code) = match &result {
            Ok(()) => ("done", String::new()),
            Err(Stop::Canceled) => ("canceled", String::new()),
            Err(Stop::Failed(e)) => ("error", wire_name(&e.code)),
        };
        tracing::info!(
            duration_ms = elapsed_ms(started),
            outcome,
            error_code = code,
            "song prepared"
        );
        if result.is_ok() {
            // Before the run says that it is done, so that the song is in the list by then.
            self.env.songs_changed();
        }
        self.preps.finish(&run_id, result);
        // The one that was there before, if it was prepared again.
        self.clean_up().await;
        // Last, so that `shutdown` also waits for this.
        drop(turn);
    }

    /// The programs that every song needs. What is lacking is noted, all together.
    async fn kit(&self, run_id: &JobId) -> CmdResult<Kit> {
        let system = Platform::current();
        let mut lacking = None;
        let mut lacks = |code, bytes: u64| {
            let (_, sum) = lacking.unwrap_or((code, 0));
            lacking = Some((lacking.map_or(code, |(first, _)| first), sum + bytes));
        };
        let karaoke = match self.env.karaoke().await {
            Program::Ready(exe) => Some(exe),
            Program::Missing => {
                let bytes = program::program(system).map(|(_, pin)| pin.bytes);
                lacks(ErrorCode::KaraokeMissing, bytes.unwrap_or_default());
                None
            }
            Program::Unavailable => return Err(unavailable()),
        };
        let separator = match self.env.separator().await {
            Separator::Ready(engine) => Some(engine),
            Separator::Missing => {
                let program = separator::program(system).map(|(_, pin)| pin.bytes);
                let bytes = program.unwrap_or_default() + separator::fast_model().bytes;
                lacks(ErrorCode::SeparatorMissing, bytes);
                None
            }
            Separator::Unavailable => {
                let why = "there is no separator for this system";
                return Err(CommandError::new(ErrorCode::SeparateFailed, why));
            }
        };
        if let (Some(karaoke), Some(separator)) = (karaoke, separator) {
            return Ok(Kit { karaoke, separator });
        }
        let (code, bytes) = lacking.unwrap_or((ErrorCode::KaraokeMissing, 0));
        Err(self.missing(run_id, code, bytes))
    }

    fn missing(&self, run_id: &JobId, code: ErrorCode, bytes: u64) -> CommandError {
        // Canceled, nobody asks for it.
        self.preps
            .with(run_id, |prep, ()| prep.missing = Some(bytes));
        CommandError::new(code, "it is not installed")
    }

    fn enter(&self, run_id: &JobId, stage: Stage) -> Result<(), Stop> {
        self.preps.advance(run_id, |prep| {
            (prep.stage, prep.progress, prep.eta) = (stage, None, None);
        })
    }

    /// Tells how much of a stage is done and how long is left, not more than needed. The stage can
    /// take several parts: `part` is which one this is and out of how many.
    fn progress<'a>(&'a self, run_id: &'a JobId, part: (u8, u8)) -> impl FnMut(f64) + 'a {
        let mut meter = Meter::default();
        let (this, all) = (f64::from(part.0), f64::from(part.1));
        move |done: f64| {
            if let Some((progress, eta)) = meter.at(done) {
                // What is left of the other parts cannot be told.
                let eta = eta.filter(|_| all == 1.0);
                // Canceled, this ends in a moment.
                let _ = self.preps.advance(run_id, |prep| {
                    (prep.progress, prep.eta) = (Some((this + progress) / all), eta);
                });
            }
        }
    }

    /// Everything from the words to the song in its place.
    async fn work(self: &Arc<Self>, task: &Task, from: From) -> Result<(), Stop> {
        let run_id = task.run_id;
        let gone = || task.gone.clone().wait();
        let kit = self.kit(&run_id).await?;
        self.enter(&run_id, Stage::Lyrics)?;
        let stamp = self.begin(task).await?;
        let tools = self.env.tools().await;
        let total = media::duration(&task.media, &tools, gone()).await?;
        if total > LONGEST {
            let why = format!("it lasts {} minutes", total / 60_000);
            return Err(CommandError::new(ErrorCode::SongTooLong, why).into());
        }
        // The song, the two tracks, and what is made to listen to them and to sing.
        let needed = tracks::track_size(total).saturating_mul(4);
        let folder = task.dir.clone();
        blocking(move || {
            if fits(&folder, needed) {
                return Ok(());
            }
            let why = format!("it takes {} MB while it works", needed / 1_000_000);
            Err(CommandError::new(ErrorCode::DiskFull, why))
        })
        .await?;
        let (source, text, ear) = self.words(task, from, &tools, total).await?;

        self.enter(&run_id, Stage::Audio)?;
        let audio = task.dir.join("audio.pcm");
        media::samples(&task.media, &audio, total, &tracks::AUDIO, &tools, gone()).await?;
        self.enter(&run_id, Stage::Separating)?;
        let request = separate::Request {
            exe: &kit.separator.exe,
            model: &kit.separator.fast,
            audio: &audio,
            out: &task.dir,
            limits: self.patience.prepare,
        };
        let apart = separate::separate(&request, self.progress(&run_id, (0, 1)), gone()).await?;
        let (voice, music) = (apart.voice.clone(), apart.music.clone());
        let has_voice = blocking(move || {
            let loudness = |track: &Path| File::open(track).and_then(original::loudness);
            let (voice, music) = (loudness(&voice), loudness(&music));
            let voice = voice.map_err(CommandError::unknown)?;
            Ok(original::has_voice(
                &voice,
                &music.map_err(CommandError::unknown)?,
            ))
        });
        let has_voice = has_voice.await?;
        if !has_voice && matches!(text, Text::Lines(_) | Text::Draft) {
            return Err(no_voice().into());
        }
        self.enter(&run_id, Stage::Melody)?;
        let song = task.dir.join("song");
        tokio::fs::create_dir(&song)
            .await
            .map_err(CommandError::unknown)?;
        let request = engine::Request {
            exe: &kit.karaoke,
            voice: &apart.voice,
            music: &apart.music,
            out: &song,
            limits: self.patience.prepare,
        };
        engine::prepare(&request, self.progress(&run_id, (0, 1)), gone()).await?;

        self.enter(&run_id, Stage::Timing)?;
        let folder = song.clone();
        let total = blocking(move || library::length(&folder)).await?;
        let heard = if has_voice {
            self.hear(task, &song, &tools, total, source, ear).await?
        } else {
            Heard::default()
        };
        let (me, folder) = (Arc::clone(self), song.clone());
        let lyrics = blocking(move || {
            let wanted = || me.is_wanted(&run_id);
            library::keep_heard(&folder, &heard)?;
            let lines = match text {
                Text::Given(Given(words)) => return words(&folder, total).map(Some),
                Text::Lines(lines) => lines,
                Text::Draft => lyrics::draft(heard.ears.first().map_or(&[], Vec::as_slice))?,
                Text::Captions(captions) => {
                    let around = captions
                        .iter()
                        .map(|(text, start, end)| Known::Around(text, *start, *end));
                    let known: Vec<Known> = around.collect();
                    let mut lyrics = lyrics::timed(source, &known, &heard, total, &wanted);
                    if let Some(lyrics) = lyrics.as_mut().filter(|_| heard.ears.is_empty()) {
                        lyrics.marks = LyricsMarks::Lines;
                    }
                    return Ok(lyrics);
                }
                // With nobody to hear, the times of another recording say nothing of this one. Where
                // nobody sings they are all there is.
                Text::Timed { lines, same } if has_voice && !same && heard.ears.is_empty() => {
                    lines.into_iter().map(|(text, ..)| text).collect()
                }
                Text::Timed { lines, .. } => {
                    return Ok(lyrics::found(&lines, &heard, total, &wanted))
                }
            };
            let known: Vec<_> = lines.iter().map(|line| Known::Free(line)).collect();
            Ok(lyrics::timed(source, &known, &heard, total, &wanted))
        });
        let lyrics = lyrics.await?.ok_or(Stop::Canceled)?;
        let song = Song {
            folder: run_id,
            ms: total,
            has_voice,
            lyrics,
        };
        self.save(task, stamp, song).await
    }

    /// Leaving the list is what stops a run.
    fn is_wanted(&self, run_id: &JobId) -> bool {
        self.preps.any(|prep| prep.run_id == *run_id)
    }

    /// Listens to the voice of the song that is in the folder `song`.
    async fn hear(
        self: &Arc<Self>,
        task: &Task,
        song: &Path,
        tools: &Tools,
        total: u64,
        source: LyricsSource,
        ear: Ear,
    ) -> Result<Heard, Stop> {
        let sung = song.join(library::VOICE);
        let voice = task.dir.join("voice-speech.pcm");
        let gone = task.gone.clone().wait();
        media::samples(&sung, &voice, total, &SPEECH, tools, gone).await?;
        let ears = match self.listen(task, &voice, tools, total, ear).await {
            // A person already said when each line is sung.
            Err(Stop::Failed(e)) if source == LyricsSource::Written => {
                log::warn!("karaoke: nobody could listen to the voice: {:?}", e.code);
                Vec::new()
            }
            ears => ears?,
        };
        let (me, run_id) = (Arc::clone(self), task.run_id);
        let sound = blocking(move || {
            let audio = std::fs::read(&voice).map_err(CommandError::unknown)?;
            Ok(voice::listen(&audio, &|| me.is_wanted(&run_id)))
        });
        let (voice, attacks) = sound.await?.ok_or(Stop::Canceled)?;
        Ok(Heard {
            ears,
            voice,
            attacks,
        })
    }

    /// Looks at the file, and makes a folder to work in.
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

    /// Asks the site what it has for a song. Nothing when it is a section: what the site has is for
    /// the whole of it.
    pub(super) async fn look_at_the_site(
        self: &Arc<Self>,
        item: &Recording,
    ) -> CmdResult<captions::Lyrics> {
        if item.clip {
            return Ok(captions::Lyrics::default());
        }
        let tools = self.env.tools().await;
        let total = self.length(item, &tools).await?;
        let site = Site::new(self).await?;
        let dir = self.env.tmp_dir();
        captions::lyrics(&site.ask(item, total, &dir, &tools), self.closed()).await
    }

    /// Finds the words, or who will say them. All it takes is asking the site, so it goes before
    /// working for minutes.
    async fn words(
        self: &Arc<Self>,
        task: &Task,
        from: From,
        tools: &Tools,
        total: u64,
    ) -> Result<(LyricsSource, Text, Ear), Stop> {
        if let From::Given(given) = from {
            return Ok((LyricsSource::Room, Text::Given(given), Ear::Nobody));
        }
        let gone = || task.gone.clone().wait();
        let transcriber = self.env.transcriber().await;
        let whole = |what: &str| {
            if task.item.clip {
                return Err(CommandError::new(ErrorCode::NoLyrics, what));
            }
            Ok(())
        };
        if let From::Written = from {
            whole("it is a section, and the captions are for the whole song")?;
            let site = Site::new(self).await?;
            let request = site.ask(&task.item, total, &task.dir, tools);
            let written = captions::written(&request, gone).await;
            let written = written.map_err(|e| self.why(task, e))?;
            let language = written.language;
            let cues = written.cues;
            let lines = blocking(move || lyrics::written(&cues)).await?;
            let ear = match transcriber {
                Transcriber::Ready(engine)
                    if language.as_deref().is_none_or(transcriber::speaks) =>
                {
                    Ear::Transcriber(engine, language)
                }
                _ => Ear::Nobody,
            };
            return Ok((LyricsSource::Written, Text::Captions(lines), ear));
        }
        // Without anybody who listens, lines with their times are enough if they are of this same
        // recording.
        let mut enough = false;
        let (source, text) = match from {
            From::Found(id) => {
                let chosen = tokio::select! {
                    chosen = lrclib::get(self.env.lrclib(), id) => chosen?,
                    () = gone() => return Err(Stop::Canceled),
                };
                let text = match chosen.words {
                    lrclib::Words::Timed(lines) => {
                        enough = chosen.ms.abs_diff(total) <= lrclib::SAME_LENGTH;
                        Text::Timed {
                            lines,
                            same: enough,
                        }
                    }
                    lrclib::Words::Plain(lines) => Text::Lines(lines),
                };
                (LyricsSource::Found, text)
            }
            From::Pasted(lines) => (LyricsSource::Pasted, Text::Lines(lines)),
            From::Given(_) | From::Written | From::Draft => (LyricsSource::Draft, Text::Draft),
        };
        let missing = transcriber == Transcriber::Missing;
        let ear = match transcriber {
            Transcriber::Ready(engine) => Ear::Transcriber(engine, None),
            Transcriber::Missing | Transcriber::Unavailable => {
                let heard = match whole("it is a section") {
                    Ok(()) => {
                        let site = Site::new(self).await?;
                        let request = site.ask(&task.item, total, &task.dir, tools);
                        captions::heard(&request, gone).await
                    }
                    Err(e) => Err(e),
                };
                match heard {
                    Ok(said) => Ear::Site(timing::words(said, total)),
                    Err(e) => {
                        // Canceling also makes yt-dlp fail.
                        self.preps.advance(&task.run_id, |_| {})?;
                        if missing && !enough {
                            let program = transcriber::program(Platform::current());
                            let program = program.map_or(0, |(_, pin)| pin.bytes);
                            let bytes = program + transcriber::model().bytes;
                            let code = ErrorCode::TranscriberMissing;
                            return Err(self.missing(&task.run_id, code, bytes).into());
                        }
                        log::warn!("karaoke: nobody can tell what is sung: {:?}", e.code);
                        Ear::Nobody
                    }
                }
            }
        };
        if let (Text::Draft, Ear::Nobody) = (&text, &ear) {
            let why = "there is nothing to make a draft with";
            return Err(CommandError::new(ErrorCode::NoLyrics, why).into());
        }
        Ok((source, text, ear))
    }

    /// Why there are no captions, for who asked for them.
    fn why(&self, task: &Task, error: CommandError) -> Stop {
        // Canceling also makes yt-dlp fail.
        if self.preps.advance(&task.run_id, |_| {}).is_err() {
            return Stop::Canceled;
        }
        match error.code {
            ErrorCode::NoCaptions => CommandError::new(ErrorCode::NoLyrics, error.detail).into(),
            _ => error.into(),
        }
    }

    /// What is heard in the song, each time that somebody listens. `voice` is only that.
    async fn listen(
        &self,
        task: &Task,
        voice: &Path,
        tools: &Tools,
        total: u64,
        ear: Ear,
    ) -> Result<Vec<Vec<LyricWord>>, Stop> {
        let gone = || task.gone.clone().wait();
        let (engine, language) = match ear {
            Ear::Transcriber(engine, language) => (engine, language),
            Ear::Site(words) => return Ok(vec![words]),
            Ear::Nobody => return Ok(Vec::new()),
        };
        let hear = |audio, part| {
            let (engine, language) = (&engine, language.as_deref());
            async move {
                let request = transcribe::Request {
                    engine,
                    audio,
                    language,
                    total,
                    limits: self.patience.prepare,
                };
                let progress = self.progress(&task.run_id, (part, 2));
                let said = transcribe::hear(&request, progress, gone).await?;
                Ok::<_, Stop>(blocking(move || Ok(timing::words(said, total))).await?)
            }
        };
        let first = hear(voice, 0).await?;
        let whole = task.dir.join("song-speech.pcm");
        let again = async {
            media::samples(&task.media, &whole, total, &SPEECH, tools, gone()).await?;
            hear(&whole, 1).await
        };
        match again.await {
            Ok(words) => Ok(vec![first, words]),
            Err(Stop::Canceled) => Err(Stop::Canceled),
            Err(Stop::Failed(e)) => {
                log::warn!("karaoke: it was only heard once: {:?}", e.code);
                Ok(vec![first])
            }
        }
    }

    /// Puts the song in its place, if its file is still the one it comes from.
    async fn save(self: &Arc<Self>, task: &Task, stamp: Stamp, song: Song) -> Result<(), Stop> {
        let (me, item_id, media) = (Arc::clone(self), task.item.id, task.media.clone());
        let made = task.dir.join("song");
        let saved = blocking(move || {
            let entry = me.env.history().recording(item_id)?;
            if entry.is_none_or(|now| Path::new(&now.filepath) != media) {
                return Err(changed("it is no longer in the catalog"));
            }
            let now = Stamp::of(&media);
            if now.map_err(|e| changed(&e.to_string()))? != stamp {
                return Err(changed("the file is not the one there was at the start"));
            }
            let songs = me.env.songs_dir();
            std::fs::create_dir_all(&songs).map_err(CommandError::unknown)?;
            let place = library::folder(&songs, &song.folder);
            library::put(&made, &place)?;
            // With the list held, so that it is either saved or canceled. What is left without an
            // entry is swept.
            let save =
                |_: &mut KaraokePrep, (): &mut ()| me.env.history().save_song(item_id, &song);
            match me.preps.with(&song.folder, save) {
                Some(saved) => Ok(saved?),
                None => Ok(false),
            }
        });
        if saved.await? {
            Ok(())
        } else {
            Err(Stop::Canceled)
        }
    }
}

/// What it takes to ask a site. yt-dlp gets a throwaway copy of the cookies, that goes with it.
struct Site {
    settings: Arc<crate::model::Settings>,
    auth_args: Vec<String>,
    _jar: crate::auth::cookies::EphemeralJar,
}

impl Site {
    async fn new(karaoke: &Arc<Karaoke>) -> CmdResult<Self> {
        let me = Arc::clone(karaoke);
        let (auth_args, jar) = blocking(move || {
            crate::auth::cookies::ephemeral_args(&me.env.auth_args(), &me.env.tmp_dir())
        })
        .await?;
        Ok(Self {
            settings: karaoke.env.settings(),
            auth_args,
            _jar: jar,
        })
    }

    fn ask<'a>(
        &'a self,
        item: &'a Recording,
        duration: u64,
        dir: &'a Path,
        tools: &'a Tools,
    ) -> captions::Request<'a> {
        captions::Request {
            item,
            spoken: None,
            translate_to: None,
            duration,
            dir,
            tools,
            network: &self.settings.network,
            auth_args: &self.auth_args,
        }
    }
}
