//! Karaoke: the songs of the catalog without their voice, with their words marked as they are sung.
//!
//! - A song is prepared once ([`prepare`]), and it can be sung from then on without the original
//!   file. It is of its entry of the catalog, and leaves with it.
//! - Its words come from the captions that a person wrote, from an open database ([`lrclib`]), from
//!   what somebody pastes or from what a program hears ([`lyrics`]), and get their times from the
//!   song ([`timing`]). Changing them doesn't listen to it again.
//! - What sounds and what it is like is in a folder ([`library`]); the words, in the catalog.
//! - It is sung with a program of ymd's own ([`sing`]).
//! - Nothing asks a site for anything until somebody wants the options of a song, looks for its
//!   lyrics or prepares it.
//! - The logs only get how something ended and its error code: no titles, no paths and not a word of
//!   the lyrics.

pub mod engine;
pub mod library;
pub mod lrclib;
pub mod lyrics;
pub mod prepare;
pub mod sing;
pub mod timing;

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
    CmdResult, CommandError, ErrorCode, JobId, KaraokeFound, KaraokeLyrics, KaraokeOptions,
    KaraokePrep, KaraokeSong, LyricLineEdit, LyricsMarks, LyricsSource, Settings, SingOrder,
    SingState,
};
use sing::Stage;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::{watch, Semaphore};

/// The longest a song can be, in milliseconds. The program takes no more.
pub const LONGEST: u64 = 20 * 60 * 1000;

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

pub struct Karaoke {
    env: Arc<dyn KaraokeEnv>,
    preps: Runs<KaraokePrep, ()>,
    /// Held by the run at work, of this list or of another add-on.
    turn: Arc<Semaphore>,
    stage: Stage,
    /// Held while the program of a song is open: the next one waits for it to close.
    playing: Semaphore,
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
            stage: Stage::new(move |state| songs.sing(state)),
            playing: Semaphore::new(1),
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

    /// What there is to choose from before preparing a song. It asks the site for it; if that cannot
    /// be, pasting the lyrics is what is left.
    pub async fn options(self: &Arc<Self>, item_id: i64) -> CmdResult<KaraokeOptions> {
        let item = self.recording(item_id).await?;
        let me = Arc::clone(self);
        let prepared = blocking(move || Ok(me.env.history().has_song(item_id)?)).await?;
        let hears = matches!(self.env.transcriber().await, Transcriber::Ready(_));
        let site = self.look_at_the_site(&item).await;
        let site = site.unwrap_or_else(|e| {
            log::warn!("karaoke: the site cannot be asked: {:?}", e.code);
            Default::default()
        });
        Ok(KaraokeOptions {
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
        self.rewrite(item_id, move |before, heard, total, wanted| {
            let edited = lyrics::edited(&lines)?;
            let known = lyrics::known(&edited, &before.lines);
            let mut lyrics =
                lyrics::timed(before.source, &known, &heard, total, wanted).ok_or_else(closing)?;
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
        self.rewrite(item_id, move |before, mut heard, total, wanted| {
            let lines = lyrics::pasted(&text)?;
            let known: Vec<_> = lines.iter().map(|line| timing::Known::Free(line)).collect();
            let nobody = heard.ears.is_empty();
            if nobody {
                // The lines there were say when something is sung.
                let words = before.lines.into_iter().flat_map(|line| line.words);
                heard.ears.push(words.collect());
            }
            let lyrics = lyrics::timed(LyricsSource::Pasted, &known, &heard, total, wanted);
            let mut lyrics = lyrics.ok_or_else(closing)?;
            if nobody {
                lyrics.marks = LyricsMarks::Lines;
            }
            Ok(lyrics)
        })
        .await
    }

    /// Gives a song other lyrics, unless it is prepared again meanwhile. `write` gets how long it is
    /// and whether ymd still goes on.
    async fn rewrite(
        self: &Arc<Self>,
        item_id: i64,
        write: impl FnOnce(Lyrics, timing::Heard, u64, &dyn Fn() -> bool) -> CmdResult<Lyrics>
            + Send
            + 'static,
    ) -> CmdResult<KaraokeLyrics> {
        let me = Arc::clone(self);
        let lyrics = blocking(move || {
            let history = me.env.history();
            let Some(Song { folder, ms, lyrics }) = history.song(item_id)? else {
                return Err(not_prepared());
            };
            let heard = library::heard(&library::folder(&me.env.songs_dir(), &folder))?;
            let lyrics = write(lyrics, heard, ms, &|| !*me.closing.borrow())?;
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

    /// Opens a song, in pause, and closes the one there was.
    pub async fn sing(
        self: &Arc<Self>,
        item_id: i64,
        music: f64,
        voice: f64,
    ) -> CmdResult<SingState> {
        let exe = match self.env.karaoke().await {
            Program::Ready(exe) => exe,
            Program::Missing => {
                let why = "it is not installed";
                return Err(CommandError::new(ErrorCode::KaraokeMissing, why));
            }
            Program::Unavailable => return Err(unavailable()),
        };
        let me = Arc::clone(self);
        let (folder, song, total) = blocking(move || {
            let song = me.env.history().song(item_id)?.ok_or_else(not_prepared)?;
            let place = library::folder(&me.env.songs_dir(), &song.folder);
            let total = library::length(&place)?;
            Ok((song.folder, place, total))
        })
        .await?;
        let request = sing::Request {
            exe,
            song,
            total,
            music,
            voice,
            limits: self.patience.sing,
        };
        let opened = self.stage.open(item_id, folder);
        let (state, gone, orders) = opened.ok_or_else(closing)?;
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
                its.stage.perform(&run_id, &request, orders, gone).await;
            });
            if let Err(e) = song.await {
                me.stage
                    .finish(&run_id, total, Err(Failure::Failed(e.to_string())));
            }
            // What it had open can be of a song that is no longer there.
            me.clean_up().await;
            drop(turn);
        });
        Ok(state)
    }

    /// Gives an order to the song that is being sung, and says whether it gets it: not when it is
    /// over, nor to go on while nobody can see the window.
    pub fn order(&self, run_id: &JobId, order: SingOrder) -> CmdResult<bool> {
        self.stage.order(run_id, order)
    }

    /// Whether somebody can see the window. If not, the song pauses and does not go on, whatever the
    /// window says.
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
            || self.stage.now().is_some()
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
        self.stage.close(|folder, _| !songs.contains_key(folder));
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
        let idle = async { tokio::join!(self.turn.acquire(), self.playing.acquire()) };
        if tokio::time::timeout(SHUTDOWN_LIMIT, idle).await.is_err() {
            log::warn!("karaoke: closing without waiting any longer");
        }
    }
}

fn unavailable() -> CommandError {
    let why = "there is no karaoke for this system";
    CommandError::new(ErrorCode::KaraokeFailed, why)
}
