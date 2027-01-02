//! Karaoke: the songs of the catalog without their voice, with their words marked as they are sung.
//!
//! - A song is prepared once ([`prepare`]), and it can be sung from then on without the original
//!   file. It is of its entry of the catalog, and leaves with it.
//! - Its words come from the captions that a person wrote, from an open database ([`lrclib`]), from
//!   what somebody pastes or from what a program hears ([`lyrics`]), and get their times from the
//!   song ([`timing`]). Changing them doesn't listen to it again.
//! - What sounds and what it is like is in a folder ([`library`]); the words, in the catalog.
//! - It is sung with a program of ymd's own ([`sing`]), that listens to who sings and plays the song.
//!   What it says of a voice, its note and how loud it is, is compared with the original one
//!   ([`melody`], [`score`]). A microphone can be tried before ([`check`]), and only one is ever open
//!   ([`stage`]).
//! - An original without a voice ([`original`]) has nothing to compare: it is sung with its words, and
//!   without a microphone.
//! - Who sings on the stage can be drawn by others ([`characters`]), and so can the stage
//!   ([`venues`]). They are only to be seen. Some come with its program ([`included`]).
//! - It can also be sung for others who are somewhere else, and heard when they do ([`together`],
//!   [`share`], [`hear`]).
//! - Nothing asks a site for anything until somebody wants the options of a song, looks for its
//!   lyrics or prepares it.
//! - The logs only get how something ended and its error code: no titles, no paths, not a word of
//!   the lyrics, and nothing of a voice nor of who sings.

pub mod characters;
pub mod check;
pub mod devices;
pub mod engine;
pub mod hear;
pub mod included;
pub mod library;
pub mod lrclib;
pub mod lyrics;
pub mod melody;
pub mod original;
pub mod prepare;
pub mod score;
pub mod share;
pub mod sing;
pub mod skins;
pub mod stage;
pub(crate) mod talk;
pub mod timing;
pub mod together;
pub mod venues;

use crate::addon::program::{Failure, Limits};
use crate::addon::runs::Runs;
use crate::addon::{blocking, changed, media, Later, Stop, SHUTDOWN_LIMIT};
use crate::deps::karaoke::Karaoke as Program;
use crate::deps::separator::Separator;
use crate::deps::transcriber::Transcriber;
use crate::deps::Tools;
use crate::history::songs::{Lyrics, Song};
use crate::history::{History, Recording};
use crate::model::{
    CmdResult, CommandError, ErrorCode, JobId, KaraokeFound, KaraokeLyrics, KaraokeNote,
    KaraokeOptions, KaraokePrep, KaraokePulse, KaraokeSong, LyricLineEdit, LyricsMarks,
    LyricsSource, Settings, SingOrder, SingRequest, SingState, SingTurn, SingVoice, SongKey,
    SoundCheck, SoundCheckRequest, SoundDevices,
};
use score::Score;
use stage::{Feat, Opened, Out, Singer, Stage, Told};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::{watch, Semaphore};

/// The longest a song can be, in milliseconds. The program takes no more.
pub const LONGEST: u64 = 20 * 60 * 1000;

/// An error when a song of `total` milliseconds is over [`LONGEST`].
fn not_too_long(total: u64) -> CmdResult<()> {
    if total <= LONGEST {
        return Ok(());
    }
    let why = format!("it lasts {} minutes", total / 60_000);
    Err(CommandError::new(ErrorCode::SongTooLong, why))
}
/// The longest name that who sings can have.
const NAME_CHARS: usize = 40;

/// Everything Karaoke needs from the outside world; faked in tests.
pub trait KaraokeEnv: Send + Sync + 'static {
    fn settings(&self) -> Arc<Settings>;
    fn tools(&self) -> Later<'_, Tools>;
    fn karaoke(&self) -> Later<'_, Program>;
    fn separator(&self) -> Later<'_, Separator>;
    fn transcriber(&self) -> Later<'_, Transcriber>;
    /// Cookies and stored accounts. May wait for the keychain.
    fn auth_args(&self) -> Vec<String>;
    fn tmp_dir(&self) -> PathBuf;
    /// Where the folders of the songs are.
    fn songs_dir(&self) -> PathBuf;
    fn history(&self) -> &History;
    /// Where LRCLIB is.
    fn lrclib(&self) -> &str {
        lrclib::LRCLIB
    }
    fn prep(&self, prep: &KaraokePrep);
    /// There are other songs, or one has other lyrics.
    fn songs_changed(&self);
    fn sing(&self, state: &SingState);
    /// What the microphone hears of who sings, some thirty times a second.
    fn voice(&self, voice: &SingVoice);
    /// How a microphone that is being tried goes.
    fn check(&self, check: &SoundCheck);
    /// More arguments for the program when it plays or listens, for the tests that run the real one:
    /// a file in the place of the microphone, and an output that does not sound.
    #[cfg(feature = "test-support")]
    fn pretend(&self) -> Vec<std::ffi::OsString> {
        Vec::new()
    }
    /// The same when it plays what somebody else sings, which needs no microphone.
    #[cfg(feature = "test-support")]
    fn pretend_to_hear(&self) -> Vec<std::ffi::OsString> {
        Vec::new()
    }
}

/// How long the programs may go without saying what is expected.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    /// Those that prepare a song.
    pub prepare: Limits,
    pub sing: Limits,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            prepare: Limits::default(),
            sing: sing::LIMITS,
        }
    }
}

/// A song to be opened.
struct Playing {
    exe: PathBuf,
    item_id: i64,
    folder: JobId,
    /// How long it is.
    total: u64,
    singer: Option<Singer>,
    after: Option<JobId>,
    music: f64,
    voice: f64,
    microphone: Option<String>,
    delay: i32,
    /// Nothing for one that is sung for others.
    key: Option<SongKey>,
    /// Where what others hear goes.
    out: Option<Out>,
}

pub struct Karaoke {
    env: Arc<dyn KaraokeEnv>,
    preps: Runs<KaraokePrep, ()>,
    /// Held by the run at work, of this list or of another add-on.
    turn: Arc<Semaphore>,
    stage: Stage,
    /// Held while the program of a song, or of a microphone that is being tried, is open: the next
    /// one waits for it to close.
    playing: Semaphore,
    /// Held while the program looks for devices.
    looking: Semaphore,
    /// Held while a song is opened and while the key of one changes, so that none is opened with a key
    /// that it no longer has.
    opening: Semaphore,
    /// The folder and the entry of each song, the last time that somebody looked.
    known: Mutex<Option<HashMap<JobId, i64>>>,
    /// That ymd is closing, for what has no run to be stopped with.
    closing: watch::Sender<bool>,
    patience: Patience,
}

fn not_prepared() -> CommandError {
    CommandError::new(ErrorCode::SongDamaged, "it is not prepared")
}

fn closing() -> CommandError {
    CommandError::unknown("ymd is closing")
}

fn no_voice() -> CommandError {
    let why = "nobody sings in it, and the lyrics do not say when";
    CommandError::new(ErrorCode::NoVoice, why)
}

/// What the window gets of the lyrics of a song.
fn shown(item_id: i64, lyrics: Lyrics) -> KaraokeLyrics {
    KaraokeLyrics {
        item_id,
        source: lyrics.source,
        marks: lyrics.marks,
        reviewed: lyrics.reviewed,
        lines: lyrics.lines,
    }
}

impl Karaoke {
    pub fn new(env: Arc<dyn KaraokeEnv>, turn: Arc<Semaphore>) -> Arc<Self> {
        Self::with_patience(env, turn, Patience::default())
    }

    /// For tests: nobody waits minutes for a program that hangs.
    pub fn with_patience(
        env: Arc<dyn KaraokeEnv>,
        turn: Arc<Semaphore>,
        patience: Patience,
    ) -> Arc<Self> {
        let (preps, songs) = (Arc::clone(&env), Arc::clone(&env));
        Arc::new(Self {
            env,
            preps: Runs::new(move |prep| preps.prep(prep)),
            turn,
            stage: Stage::new(move |told| match told {
                Told::Song(state) => songs.sing(state),
                Told::Voice(voice) => songs.voice(voice),
                Told::Check(check) => songs.check(check),
            }),
            playing: Semaphore::new(1),
            looking: Semaphore::new(1),
            opening: Semaphore::new(1),
            known: Mutex::default(),
            closing: watch::Sender::new(false),
            patience,
        })
    }

    /// The songs that can be sung, from the last one that was prepared.
    pub async fn songs(self: &Arc<Self>) -> CmdResult<Vec<KaraokeSong>> {
        let me = Arc::clone(self);
        blocking(move || Ok(me.env.history().songs()?)).await
    }

    async fn recording(self: &Arc<Self>, item_id: i64) -> CmdResult<Recording> {
        let me = Arc::clone(self);
        blocking(move || Ok(me.env.history().recording(item_id)?))
            .await?
            .ok_or_else(|| changed("it is no longer in the catalog"))
    }

    /// What there is to choose from before preparing a song, or an error if it is too long. It asks the
    /// site for it; if that cannot be, pasting the lyrics is what is left.
    pub async fn options(self: &Arc<Self>, item_id: i64) -> CmdResult<KaraokeOptions> {
        let item = self.recording(item_id).await?;
        let me = Arc::clone(self);
        let prepared = blocking(move || Ok(me.env.history().has_song(item_id)?)).await?;
        let hears = matches!(self.env.transcriber().await, Transcriber::Ready(_));
        let tools = self.env.tools().await;
        let found = match self.length(&item, &tools).await {
            Ok(total) => {
                not_too_long(total)?;
                self.look_at_the_site(&item, &tools, total).await
            }
            Err(e) => Err(e),
        };
        let has_site = item.site().is_some();
        let site = found.unwrap_or_else(|e| {
            log::warn!(
                "karaoke: nobody knows what there is for a song: {:?}",
                e.code
            );
            Default::default()
        });
        Ok(KaraokeOptions {
            site: has_site,
            written: site.written,
            draft: hears || site.heard,
            prepared,
        })
    }

    /// Looks in LRCLIB for the lyrics of a song, with the `words` that somebody wrote.
    pub async fn find(self: &Arc<Self>, item_id: i64, words: &str) -> CmdResult<Vec<KaraokeFound>> {
        let item = self.recording(item_id).await?;
        let total = self.length(&item, &self.env.tools().await).await?;
        lrclib::search(self.env.lrclib(), words, total).await
    }

    /// Until ymd closes.
    fn closed(&self) -> impl Future<Output = ()> {
        let mut closed = self.closing.subscribe();
        async move {
            // It only fails when Karaoke is gone, which is the same.
            let _ = closed.wait_for(|closed| *closed).await;
        }
    }

    /// How long the file of a song is.
    async fn length(&self, item: &Recording, tools: &Tools) -> CmdResult<u64> {
        let length = media::duration(Path::new(&item.filepath), tools, self.closed());
        length.await.map_err(|stop| match stop {
            Stop::Failed(e) => e,
            Stop::Canceled => closing(),
        })
    }

    pub async fn lyrics(self: &Arc<Self>, item_id: i64) -> CmdResult<KaraokeLyrics> {
        let me = Arc::clone(self);
        let song = blocking(move || Ok(me.env.history().song(item_id)?)).await?;
        let song = song.ok_or_else(not_prepared)?;
        Ok(shown(item_id, song.lyrics))
    }

    /// Leaves the lyrics as somebody corrected them. The lines that changed are put in time again.
    pub async fn save_lyrics(
        self: &Arc<Self>,
        item_id: i64,
        lines: Vec<LyricLineEdit>,
    ) -> CmdResult<KaraokeLyrics> {
        self.rewrite(item_id, move |song, heard, wanted| {
            let before = song.lyrics;
            let edited = lyrics::edited(&lines)?;
            let known = lyrics::known(&edited, &before.lines);
            let lyrics = lyrics::timed(before.source, &known, &heard, song.ms, wanted);
            let mut lyrics = lyrics.ok_or_else(closing)?;
            lyrics.marks = before.marks;
            lyrics.reviewed = true;
            Ok(lyrics)
        })
        .await
    }

    /// Changes all the lyrics for these ones.
    pub async fn paste_lyrics(
        self: &Arc<Self>,
        item_id: i64,
        text: String,
    ) -> CmdResult<KaraokeLyrics> {
        self.rewrite(item_id, move |song, mut heard, wanted| {
            let lines = lyrics::pasted(&text)?;
            let known: Vec<_> = lines.iter().map(|line| timing::Known::Free(line)).collect();
            let nobody = heard.ears.is_empty();
            if nobody {
                // The lines there were say when something is sung.
                let words = song.lyrics.lines.into_iter().flat_map(|line| line.words);
                heard.ears.push(words.collect());
            }
            let lyrics = lyrics::timed(LyricsSource::Pasted, &known, &heard, song.ms, wanted);
            let mut lyrics = lyrics.ok_or_else(closing)?;
            // A line that was not there before has no time, and there is no voice to find it in.
            if !song.has_voice && lyrics.lines.iter().any(|line| !line.sure) {
                return Err(no_voice());
            }
            if nobody {
                lyrics.marks = LyricsMarks::Lines;
            }
            Ok(lyrics)
        })
        .await
    }

    /// Gives a song other lyrics, unless it is prepared again meanwhile. `write` gets the song, what
    /// was heard in it and whether ymd still goes on.
    async fn rewrite(
        self: &Arc<Self>,
        item_id: i64,
        write: impl FnOnce(Song, timing::Heard, &dyn Fn() -> bool) -> CmdResult<Lyrics> + Send + 'static,
    ) -> CmdResult<KaraokeLyrics> {
        let me = Arc::clone(self);
        let lyrics = blocking(move || {
            let history = me.env.history();
            let song = history.song(item_id)?.ok_or_else(not_prepared)?;
            let folder = song.folder;
            let heard = library::heard(&library::folder(&me.env.songs_dir(), &folder))?;
            let lyrics = write(song, heard, &|| !*me.closing.borrow())?;
            if !history.save_lyrics(item_id, &folder, &lyrics)? {
                return Err(changed("the song is not the one there was"));
            }
            Ok(lyrics)
        });
        let lyrics = lyrics.await?;
        self.env.songs_changed();
        Ok(shown(item_id, lyrics))
    }

    /// Takes a song out of Karaoke. Its file stays where it is.
    pub async fn remove(self: &Arc<Self>, item_id: i64) -> CmdResult<()> {
        let me = Arc::clone(self);
        blocking(move || {
            me.env.history().remove_song(item_id)?;
            me.tidy();
            me.env.songs_changed();
            Ok(())
        })
        .await
    }

    /// Leaves a song that much lower or higher. If it is being sung here it changes at once, unless it
    /// is for others: for them it is always as it was recorded.
    pub async fn set_key(self: &Arc<Self>, item_id: i64, key: SongKey) -> CmdResult<()> {
        let _opening = self.opening.acquire().await;
        let me = Arc::clone(self);
        let saved = blocking(move || Ok(me.env.history().set_song_key(item_id, key)?));
        if !saved.await? {
            return Err(not_prepared());
        }
        self.stage.set_key(item_id, key);
        Ok(())
    }

    /// The program that plays and listens.
    async fn program(&self) -> CmdResult<PathBuf> {
        ready(self.env.karaoke().await)
    }

    /// The notes of a song, to be drawn. Without a voice there are none that anybody sings.
    pub async fn notes(self: &Arc<Self>, item_id: i64) -> CmdResult<Vec<KaraokeNote>> {
        let me = Arc::clone(self);
        blocking(move || {
            let song = me.env.history().song(item_id)?.ok_or_else(not_prepared)?;
            if !song.has_voice {
                return Ok(Vec::new());
            }
            let melody = library::melody(&library::folder(&me.env.songs_dir(), &song.folder))?;
            Ok(melody.drawn(&song.lyrics.lines, song.lyrics.marks))
        })
        .await
    }

    /// What the music of a song does, for the stage to move with it.
    pub async fn pulse(self: &Arc<Self>, item_id: i64) -> CmdResult<KaraokePulse> {
        let me = Arc::clone(self);
        blocking(move || {
            let song = me.env.history().song(item_id)?.ok_or_else(not_prepared)?;
            library::pulse(&library::folder(&me.env.songs_dir(), &song.folder))
        })
        .await
    }

    /// What microphones and speakers there are. It opens none.
    pub async fn devices(&self) -> CmdResult<SoundDevices> {
        let exe = self.program().await?;
        let _looking = self.looking.acquire().await;
        let limit = self.patience.sing.quiet;
        let found = devices::find(&exe, limit, self.closed());
        found.await.map_err(|failure| match failure {
            Failure::Stopped(Stop::Canceled) => closing(),
            failure => stage::reason(failure),
        })
    }

    /// Tries a microphone, and closes what there was: a song, or another microphone. While nobody
    /// can see the window it opens none, and says that it is over.
    pub async fn check(self: &Arc<Self>, request: SoundCheckRequest) -> CmdResult<SoundCheck> {
        let SoundCheckRequest {
            kind,
            microphone,
            clean,
        } = request;
        is_device(microphone.as_deref())?;
        let exe = self.program().await?;
        let opened = self.stage.open_trial(kind, microphone.clone(), clean);
        let Opened {
            state,
            clean,
            gone,
            orders,
        } = match opened.ok_or_else(closing)? {
            Ok(opened) => opened,
            Err(over) => return Ok(over),
        };
        let request = check::Request {
            exe,
            kind,
            microphone,
            clean,
            limits: self.patience.sing,
            #[cfg(feature = "test-support")]
            pretend: self.env.pretend(),
        };
        let (me, run_id) = (Arc::clone(self), state.run_id);
        tokio::spawn(async move {
            let _turn = tokio::select! {
                biased;
                () = gone.clone().wait() => return,
                turn = me.playing.acquire() => turn,
            };
            // In a task of its own, so that a panic ends it like any other failure.
            let its = Arc::clone(&me);
            let trial = tokio::spawn(async move {
                let tell = |news| its.stage.tell_trial(&run_id, news);
                let ended = check::run(&request, orders, tell, gone).await;
                its.stage.finish_trial(&run_id, ended);
            });
            if let Err(e) = trial.await {
                let failed = Err(Failure::Failed(e.to_string()));
                me.stage.finish_trial(&run_id, failed);
            }
        });
        Ok(state)
    }

    /// Opens a song, in pause, and closes what there was. Without a voice in the original there is
    /// nothing to compare who sings with, so nobody listens to them.
    pub async fn sing(self: &Arc<Self>, request: SingRequest) -> CmdResult<SingState> {
        let SingRequest {
            item_id,
            music,
            voice,
            turn,
            after,
        } = request;
        is_device(turn.as_ref().and_then(|turn| turn.microphone.as_deref()))?;
        let exe = self.program().await?;
        let _opening = self.opening.acquire().await;
        let me = Arc::clone(self);
        let (folder, key, total, singer, (microphone, delay)) = blocking(move || {
            let history = me.env.history();
            let song = history.song(item_id)?.ok_or_else(not_prepared)?;
            let key = history.song_key(item_id)?.unwrap_or_default();
            let place = library::folder(&me.env.songs_dir(), &song.folder);
            let total = library::length(&place)?;
            let turn = turn.filter(|_| song.has_voice);
            let ear = turn
                .as_ref()
                .map(|turn| (turn.microphone.clone(), turn.delay));
            let singer = turn.map(|turn| me.singer(turn, song.lyrics, &place));
            let singer = singer.transpose()?;
            Ok((song.folder, key, total, singer, ear.unwrap_or_default()))
        })
        .await?;
        self.play(Playing {
            exe,
            item_id,
            folder,
            total,
            singer,
            after,
            music,
            voice,
            microphone,
            delay,
            key: Some(key),
            out: None,
        })
    }

    /// Opens a song and leaves it working.
    fn play(self: &Arc<Self>, playing: Playing) -> CmdResult<SingState> {
        let Playing {
            exe,
            item_id,
            folder,
            total,
            singer,
            after,
            music,
            voice,
            microphone,
            delay,
            key,
            out,
        } = playing;
        let share = out.as_ref().map(|out| out.voice.clone());
        let (changes, key) = key.map(watch::channel).unzip();
        let opened = self
            .stage
            .open((item_id, folder), changes, singer, after, out);
        let Opened {
            state,
            clean,
            gone,
            orders,
        } = opened.ok_or_else(closing)?;
        let request = sing::Request {
            exe,
            song: library::folder(&self.env.songs_dir(), &folder),
            total,
            from: state.ms,
            music,
            voice,
            microphone,
            delay,
            clean,
            key,
            share,
            limits: self.patience.sing,
            #[cfg(feature = "test-support")]
            pretend: self.env.pretend(),
        };
        let (me, run_id) = (Arc::clone(self), state.run_id);
        tokio::spawn(async move {
            let turn = tokio::select! {
                biased;
                () = gone.clone().wait() => return,
                turn = me.playing.acquire() => turn,
            };
            // In a task of its own, so that a panic ends the song like any other failure.
            let its = Arc::clone(&me);
            let song = tokio::spawn(async move {
                let tell = |news| its.stage.tell(&run_id, news);
                let ended = sing::run(&request, orders, tell, gone).await;
                its.ended(&run_id, total, ended).await;
            });
            if let Err(e) = song.await {
                let failed = Err(Failure::Failed(e.to_string()));
                me.stage.finish(&run_id, total, failed, false);
            }
            // What it had open can be of a song that is no longer there.
            me.clean_up().await;
            drop(turn);
        });
        Ok(state)
    }

    /// Who sings a song with points. May block (disk).
    fn singer(&self, turn: SingTurn, lyrics: Lyrics, folder: &Path) -> CmdResult<Singer> {
        let melody = library::melody(folder)?;
        let asked = melody.asked(&lyrics.lines, lyrics.marks);
        let usual = self.stage.usual(turn.microphone.as_deref(), turn.clean);
        let score = Score::new(&asked, melody.moments, turn.difficulty, usual);
        let name = name_of(&turn.name);
        let delay = turn.delay.clamp(*talk::DELAYS.start(), *talk::DELAYS.end());
        let (difficulty, clean) = (turn.difficulty, turn.clean);
        let lines = lyrics.lines;
        Ok(Singer::new(name, difficulty, score, delay, clean, lines))
    }

    /// A song is over: its mark is kept, if nobody did as much, and the window is told.
    async fn ended(
        self: &Arc<Self>,
        run_id: &JobId,
        total: u64,
        ended: Result<sing::End, Failure>,
    ) {
        let feat = match ended {
            Ok(sing::End::Over) => self.stage.over(run_id, total),
            _ => None,
        };
        let record = match feat {
            Some(feat) => self.keep_mark(feat).await,
            None => false,
        };
        self.stage.finish(run_id, total, ended, record);
        if record {
            self.env.songs_changed();
        }
    }

    /// Whether it is the best mark that there was.
    async fn keep_mark(self: &Arc<Self>, feat: Feat) -> bool {
        let me = Arc::clone(self);
        let kept = blocking(move || {
            let Feat {
                item_id,
                folder,
                lines,
                mark,
            } = feat;
            let history = me.env.history();
            Ok(history.save_mark(item_id, &folder, &lines, mark)?)
        });
        kept.await.unwrap_or_else(|e| {
            log::warn!("karaoke: cannot keep a mark: {}", e.detail);
            false
        })
    }

    /// Gives an order to the song that is being sung, or to the microphone that is being tried, and
    /// says whether it gets it: not when it is over, nor to go on while nobody can see the window.
    pub fn order(&self, run_id: &JobId, order: SingOrder) -> CmdResult<bool> {
        self.stage.order(run_id, order)
    }

    /// Whether somebody can see the window. If not, the song pauses and does not go on, whatever the
    /// window says, and no microphone is open.
    pub fn in_view(&self, seen: bool) {
        self.stage.in_view(seen);
    }

    /// Folders in `tmp/` that are in use.
    pub fn ids(&self) -> HashSet<JobId> {
        self.preps.ids()
    }

    /// Whether something uses the program of Karaoke or may still need it, so its files have to
    /// stay as they are.
    pub fn needs_karaoke(&self) -> bool {
        // It takes a moment to close.
        self.playing.available_permits() == 0
            || self.looking.available_permits() == 0
            || self.stage.is_busy()
            || self.preps.any(|prep| prepare::needs_karaoke(prep.stage))
    }

    pub fn needs_separator(&self) -> bool {
        self.preps.any(|prep| prepare::needs_separator(prep.stage))
    }

    pub fn needs_transcriber(&self) -> bool {
        self.preps
            .any(|prep| prepare::needs_transcriber(prep.stage))
    }

    /// Stops what is being done with entries that are no longer in the catalog, and deletes what was
    /// prepared from them. May block (disk, SQLite).
    pub fn forget_gone(&self) {
        let orphans = self.preps.orphans(self.env.history());
        self.preps.take_out(|prep| orphans.contains(&prep.item_id));
        if self.tidy() {
            self.env.songs_changed();
        }
    }

    /// Closes the song that is being sung if it is no longer one of the catalog, and deletes what
    /// is of none. Returns whether the songs are others, or of other entries, since the last time.
    fn tidy(&self) -> bool {
        let songs = match self.env.history().song_folders() {
            Ok(songs) => songs,
            Err(e) => {
                log::warn!("karaoke: cannot read the songs: {e:#}");
                return false;
            }
        };
        self.stage.close(|folder| !songs.contains_key(folder));
        self.sweep();
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let changed = known.as_ref() != Some(&songs);
        *known = Some(songs);
        changed
    }

    /// Deletes the folders of no song, and returns how many went. May block (disk, SQLite).
    pub fn sweep(&self) -> usize {
        library::sweep(&self.env.songs_dir(), self.env.history(), || {
            let sung = self.stage.now();
            self.preps.ids().into_iter().chain(sung).collect()
        })
    }

    async fn clean_up(self: &Arc<Self>) {
        let me = Arc::clone(self);
        let swept = blocking(move || {
            me.sweep();
            Ok(())
        });
        if let Err(e) = swept.await {
            log::warn!("karaoke: cannot clean up: {}", e.detail);
        }
    }

    /// Stops everything and waits, not for long, until nothing is running.
    pub async fn shutdown(self: &Arc<Self>) {
        self.preps.close();
        self.closing.send_replace(true);
        self.stage.shut();
        self.preps.take_out(|_| true);
        let idle = async {
            tokio::join!(
                self.turn.acquire(),
                self.playing.acquire(),
                self.looking.acquire()
            )
        };
        if tokio::time::timeout(SHUTDOWN_LIMIT, idle).await.is_err() {
            log::warn!("karaoke: closing without waiting any longer");
        }
    }
}

/// Where the program is, if there is one to run.
fn ready(program: Program) -> CmdResult<PathBuf> {
    match program {
        Program::Ready(exe) => Ok(exe),
        Program::Missing => {
            let why = "it is not installed";
            Err(CommandError::new(ErrorCode::KaraokeMissing, why))
        }
        Program::Unavailable => Err(unavailable()),
    }
}

/// The program takes any text as a device, so what cannot be one stops here.
fn is_device(id: Option<&str>) -> CmdResult<()> {
    if id.is_none_or(talk::is_device) {
        return Ok(());
    }
    let why = "that is not a microphone";
    Err(CommandError::new(ErrorCode::MicrophoneFailed, why))
}

/// The name of who sings, as it can be shown: a short line.
pub fn name_of(name: &str) -> String {
    let words = lyrics::plain(name);
    let name: String = words.chars().take(NAME_CHARS).collect();
    name.trim_end().to_owned()
}

fn unavailable() -> CommandError {
    let why = "there is no karaoke for this system";
    CommandError::new(ErrorCode::KaraokeFailed, why)
}
