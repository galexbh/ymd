//! Where the song that is being sung is, or the microphone that is being tried, and how it goes.
//!
//! - There is one thing at a time. Opening another one closes the one there was, so there is never
//!   more than one microphone open.
//! - Leaving its place is what closes it: that drops the only sender of the channel its work
//!   watches (`Gone`), and the program ends when nobody can give it orders any more.
//! - `alive` only goes through here: ymd never says it on its own, or the song and the microphone
//!   would go on without a window. And it does not go through while the window is hidden, as the page
//!   in it may not know that it is. A song pauses then, which closes the microphone, and a microphone
//!   that is being tried is closed.
//! - The points of a song are here too, with the lyrics that they are of. A song that was closed
//!   after a long pause leaves them, for whoever opens it again right after with the same ones. One
//!   that is for others waits like that too, also while there is no way to them, and nobody hears that
//!   it ended.
//! - A song can be sung for others ([`sharing`]), and there can be one that somebody else sings
//!   ([`heard`]).
//! - How it goes is told with its place held, so that it comes out in order and nothing is said of
//!   what was closed. Who hears it must not ask for anything.

mod heard;
mod sharing;

pub use heard::{Copy, Goes, OpenedHeard};
pub use sharing::{Ended, Out, Shared};

use super::check;
use super::score::{self, Loudness, Score, CLEAR, USUAL};
use super::share::Voice;
use super::sing::{self, End};
use super::talk::{DELAYS, NAME};
use crate::addon::program::Failure;
use crate::addon::{runs, Gone, Stop};
use crate::history::songs::same_lines;
use crate::model::{
    CmdResult, CommandError, ErrorCode, JobId, LineVerdict, LyricLine, SingDifficulty, SingOrder,
    SingPause, SingPhase, SingScore, SingState, SingVoice, SongKey, SongMark, SoundCheck,
    SoundCheckKind, SoundCheckPhase,
};
use heard::{Heard, Volume};
use sharing::Sharing;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::{mpsc, watch};

/// Orders that wait for the program to read them.
const ORDERS: usize = 64;
/// How many microphones are remembered, each one with its noise and without it. Nobody has so many.
const MICROPHONES: usize = 64;

/// What the window is told.
#[derive(Debug, Clone, Copy)]
pub enum Told<'a> {
    Song(&'a SingState),
    Voice(&'a SingVoice),
    Check(&'a SoundCheck),
}

/// Who sings with points, and those that they have.
pub struct Singer {
    pub name: String,
    pub difficulty: SingDifficulty,
    pub score: Score,
    /// How late their voice comes, in milliseconds.
    pub delay: i32,
    /// Whether the noise that never stops is taken out of what their microphone hears. It is so, or
    /// not, for the whole song: the points are of a voice that is heard in one way.
    clean: bool,
    /// The lyrics that the points were made for. Those of the song can change meanwhile.
    lines: Arc<[LyricLine]>,
    /// They sing it from its start and with no jumps, so it can be the mark of the song.
    whole: bool,
}

impl Singer {
    pub fn new(
        name: String,
        difficulty: SingDifficulty,
        score: Score,
        delay: i32,
        clean: bool,
        lines: Vec<LyricLine>,
    ) -> Self {
        Self {
            name,
            difficulty,
            score,
            delay,
            clean,
            lines: lines.into(),
            whole: true,
        }
    }

    /// Whether the points of one can go on in the other.
    fn is_same(&self, other: &Self) -> bool {
        self.name == other.name
            && self.difficulty == other.difficulty
            && same_lines(&self.lines, &other.lines)
    }

    fn told(&self, last: Option<LineVerdict>) -> SingScore {
        let tally = self.score.tally();
        SingScore {
            points: tally.points,
            hits: tally.hits,
            last,
            best: tally.best,
            record: false,
        }
    }
}

struct Song {
    state: SingState,
    folder: JobId,
    singer: Option<Singer>,
    /// It is sung for others.
    sharing: Option<Sharing>,
    /// What its key is changed with. One that is sung for others has none.
    key: Option<watch::Sender<SongKey>>,
    orders: mpsc::Sender<SingOrder>,
    _alive: watch::Sender<()>,
}

impl Song {
    fn count(&mut self, last: Option<LineVerdict>) {
        self.state.score = self.singer.as_ref().map(|singer| singer.told(last));
        if let Some(sharing) = &mut self.sharing {
            sharing.score(self.state.ms, self.state.score.as_ref());
        }
    }

    fn last(&self) -> Option<LineVerdict> {
        self.state.score.as_ref().and_then(|score| score.last)
    }
}

struct Trial {
    state: SoundCheck,
    microphone: Option<String>,
    clean: bool,
    loudness: Loudness,
    orders: mpsc::Sender<SingOrder>,
    _alive: watch::Sender<()>,
}

enum On {
    Song(Box<Song>),
    Trial(Box<Trial>),
    Heard(Box<Heard>),
}

impl On {
    fn run_id(&self) -> &JobId {
        match self {
            Self::Song(song) => &song.state.run_id,
            Self::Trial(trial) => &trial.state.run_id,
            Self::Heard(heard) => &heard.state.run_id,
        }
    }

    /// Whether it is sung for others, here or somewhere else.
    fn is_shared(&self) -> bool {
        match self {
            Self::Song(song) => song.sharing.is_some(),
            Self::Heard(_) => true,
            Self::Trial(_) => false,
        }
    }

    /// The folder of the song that sounds.
    fn folder(&self) -> Option<&JobId> {
        match self {
            Self::Song(song) => Some(&song.folder),
            Self::Heard(heard) => Some(&heard.copy.folder),
            Self::Trial(_) => None,
        }
    }
}

/// A song that was closed after a long pause, or because the others no longer heard it.
struct Kept {
    run_id: JobId,
    item_id: i64,
    folder: JobId,
    ms: u64,
    singer: Option<Singer>,
    /// It is sung for others.
    shared: bool,
}

impl Kept {
    /// What is left of a song. The others know that it is in pause or that nothing comes of it, and
    /// that is what it still is.
    fn of(song: &mut Song) -> Self {
        Self {
            run_id: song.state.run_id,
            item_id: song.state.item_id,
            folder: song.folder,
            ms: song.state.ms,
            singer: song.singer.take(),
            shared: song.sharing.take().is_some(),
        }
    }
}

#[derive(Default)]
struct Place {
    on: Option<On>,
    kept: Option<Kept>,
    closed: bool,
    /// Nobody can see the window.
    hidden: bool,
    /// How loud who sings is with each microphone, or with the one that the system uses, and whether
    /// that was without its noise: it is not the same.
    usual: HashMap<(Option<String>, bool), f32>,
    /// How loud those who sing somewhere else are heard.
    volume: Volume,
    /// The last one of them that was closed, or that ended.
    over: Option<JobId>,
    /// The last one of them that the person closed.
    unwanted: Option<JobId>,
}

impl Place {
    fn song(&mut self, run_id: &JobId) -> Option<&mut Song> {
        match &mut self.on {
            Some(On::Song(song)) if song.state.run_id == *run_id => Some(song),
            _ => None,
        }
    }

    fn trial(&mut self, run_id: &JobId) -> Option<&mut Trial> {
        match &mut self.on {
            Some(On::Trial(trial)) if trial.state.run_id == *run_id => Some(trial),
            _ => None,
        }
    }
}

pub struct Stage {
    place: Mutex<Place>,
    announce: Box<dyn Fn(Told<'_>) + Send + Sync>,
}

/// What the work of something that was opened needs.
pub struct Opened<T> {
    pub state: T,
    /// Whether the noise that never stops has to be taken out of what the microphone hears, which can
    /// be other than what was asked for.
    pub clean: bool,
    pub gone: Gone,
    pub orders: mpsc::Receiver<SingOrder>,
}

/// What somebody did in a song that they sang whole.
pub struct Feat {
    pub item_id: i64,
    pub folder: JobId,
    /// The lyrics that were sung.
    pub lines: Arc<[LyricLine]>,
    pub mark: SongMark,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// A place of the song, for the points.
fn signed(ms: u64) -> i64 {
    i64::try_from(ms).unwrap_or(i64::MAX)
}

impl Stage {
    pub fn new(announce: impl Fn(Told<'_>) + Send + Sync + 'static) -> Self {
        Self {
            place: Mutex::default(),
            announce: Box::new(announce),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Place> {
        self.place.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Closes what there is, if there is something.
    fn clear(&self, place: &mut Place) {
        match place.on.take() {
            Some(On::Song(song)) => self.end(*song, |_| {}),
            Some(On::Trial(trial)) => self.end_trial(place, *trial, |_| {}),
            Some(On::Heard(heard)) => self.end_heard(*heard, |_| {}),
            None => {}
        }
    }

    fn end(&self, mut song: Song, how: impl FnOnce(&mut SingState)) {
        (song.state.phase, song.state.at) = (SingPhase::Ended, now());
        (song.state.why, song.state.microphone) = (None, false);
        how(&mut song.state);
        (self.announce)(Told::Song(&song.state));
        // Whoever closes it for another reason says so before.
        song.stops_sharing(Ended::Cut);
    }

    fn end_trial(&self, place: &mut Place, trial: Trial, how: impl FnOnce(&mut SoundCheck)) {
        let Trial {
            mut state,
            microphone,
            clean,
            loudness,
            ..
        } = trial;
        if let Some(usual) = loudness.usual() {
            if place.usual.len() >= MICROPHONES {
                place.usual.clear();
            }
            place.usual.insert((microphone, clean), usual);
        }
        (state.phase, state.level) = (SoundCheckPhase::Ended, 0.0);
        how(&mut state);
        (self.announce)(Told::Check(&state));
    }

    /// How loud who sings was with this microphone, heard in this way, when they tried it, or is, if
    /// they still do.
    pub fn usual(&self, microphone: Option<&str>, clean: bool) -> f32 {
        let place = self.lock();
        let now = match &place.on {
            Some(On::Trial(trial))
                if trial.microphone.as_deref() == microphone && trial.clean == clean =>
            {
                trial.loudness.usual()
            }
            _ => None,
        };
        let which = (microphone.map(str::to_owned), clean);
        let before = || place.usual.get(&which).copied();
        now.or_else(before).unwrap_or(USUAL)
    }

    /// Makes room for a song. If it is the one that was closed with the run `after`, it goes on from
    /// where it was, heard as it was: its state says where. Nothing when ymd is closing.
    pub fn open(
        &self,
        (item_id, folder): (i64, JobId),
        key: Option<watch::Sender<SongKey>>,
        singer: Option<Singer>,
        after: Option<JobId>,
        out: Option<Out>,
    ) -> Option<Opened<SingState>> {
        let mut place = self.lock();
        if place.closed {
            return None;
        }
        self.clear(&mut place);
        let kept = place.kept.take().filter(|kept| {
            let same = match (&kept.singer, &singer) {
                (Some(before), Some(now)) => before.is_same(now),
                _ => true,
            };
            let song = kept.item_id == item_id && kept.folder == folder;
            Some(kept.run_id) == after && kept.shared == out.is_some() && song && same
        });
        let (ms, singer) = match kept {
            // Without points once, there are none any more.
            Some(kept) => {
                let delay = singer.as_ref().map(|singer| singer.delay);
                let singer = singer.and(kept.singer).map(|singer| Singer {
                    delay: delay.unwrap_or(singer.delay),
                    ..singer
                });
                (kept.ms, singer)
            }
            None => (0, singer),
        };
        let clean = singer.as_ref().is_some_and(|singer| singer.clean);
        let (alive, gone) = watch::channel(());
        let (orders, received) = mpsc::channel(ORDERS);
        let mut song = Song {
            state: SingState {
                run_id: JobId::new_v4(),
                item_id,
                phase: SingPhase::Loading,
                ms,
                at: now(),
                why: None,
                microphone: false,
                score: None,
                remote: false,
                error: None,
            },
            folder,
            singer,
            sharing: out.map(Sharing::new),
            key,
            orders,
            _alive: alive,
        };
        song.count(None);
        (self.announce)(Told::Song(&song.state));
        let state = song.state.clone();
        place.on = Some(On::Song(Box::new(song)));
        Some(Opened {
            state,
            clean,
            gone: Gone::new(gone),
            orders: received,
        })
    }

    /// Makes room to try a microphone, and says how it is: without its work, it is over before it
    /// began, because nobody can see the window. Nothing when ymd is closing.
    pub fn open_trial(
        &self,
        kind: SoundCheckKind,
        microphone: Option<String>,
        clean: bool,
    ) -> Option<Result<Opened<SoundCheck>, SoundCheck>> {
        let mut place = self.lock();
        if place.closed {
            return None;
        }
        let mut state = SoundCheck {
            run_id: JobId::new_v4(),
            kind,
            phase: SoundCheckPhase::Opening,
            level: 0.0,
            heard: false,
            progress: 0.0,
            delay: None,
            error: None,
        };
        if place.hidden {
            state.phase = SoundCheckPhase::Ended;
            return Some(Err(state));
        }
        // The tones have to get here as they sound.
        let clean = clean && kind == SoundCheckKind::Level;
        self.clear(&mut place);
        // It is right before a turn of a room that a microphone is tried.
        place.kept.take_if(|kept| !kept.shared);
        let (alive, gone) = watch::channel(());
        let (orders, received) = mpsc::channel(ORDERS);
        (self.announce)(Told::Check(&state));
        let trial = Trial {
            state: state.clone(),
            microphone,
            clean,
            loudness: Loudness::default(),
            orders,
            _alive: alive,
        };
        place.on = Some(On::Trial(Box::new(trial)));
        Some(Ok(Opened {
            state,
            clean,
            gone: Gone::new(gone),
            orders: received,
        }))
    }

    /// Closes the song, if it is one of those. It is known by its folder.
    pub fn close(&self, which: impl Fn(&JobId) -> bool) {
        let mut place = self.lock();
        if place.on.as_ref().and_then(On::folder).is_some_and(which) {
            self.clear(&mut place);
        }
    }

    /// Whether somebody can see the window. When they no longer can, the song pauses, and a
    /// microphone that is being tried is closed.
    pub fn in_view(&self, seen: bool) {
        let mut place = self.lock();
        let hides = !seen && !place.hidden;
        place.hidden = !seen;
        let paused = match &place.on {
            Some(On::Song(song)) if hides => song.orders.try_send(SingOrder::Pause),
            Some(On::Trial(_)) if hides => return self.clear(&mut place),
            _ => return,
        };
        if let Err(mpsc::error::TrySendError::Full(_)) = paused {
            // It does not listen: better no song than one that goes on.
            self.clear(&mut place);
        }
    }

    /// From here on there is nothing more.
    pub fn shut(&self) {
        let mut place = self.lock();
        place.closed = true;
        self.clear(&mut place);
    }

    /// Whether there is something.
    pub fn is_busy(&self) -> bool {
        self.lock().on.is_some()
    }

    /// Whether the song that was sung for others with this run was closed in the middle, and waits
    /// where it was for whoever opens it again.
    pub fn waits(&self, run_id: &JobId, folder: &JobId) -> bool {
        let place = self.lock();
        let kept = place.kept.as_ref().filter(|kept| kept.shared);
        kept.is_some_and(|kept| kept.run_id == *run_id && kept.folder == *folder)
    }

    /// The song of an entry has another key: if it is the one that is being sung here, and not for
    /// others, it sounds in it.
    pub fn set_key(&self, item_id: i64, key: SongKey) {
        let place = self.lock();
        let Some(On::Song(song)) = &place.on else {
            return;
        };
        if song.state.item_id != item_id {
            return;
        }
        if let Some(sounds) = &song.key {
            sounds.send_if_modified(|now| std::mem::replace(now, key) != key);
        }
    }

    /// The folder of the song.
    pub fn now(&self) -> Option<JobId> {
        self.lock().on.as_ref().and_then(On::folder).copied()
    }

    /// Gives an order to what there is, and says whether it gets it. One for something that is over
    /// does nothing, and neither does one to go on while nobody can see the window. A microphone that
    /// is being tried can only go on or stop.
    pub fn order(&self, run_id: &JobId, order: SingOrder) -> CmdResult<bool> {
        let mut place = self.lock();
        let hidden = place.hidden;
        if place.on.as_ref().is_some_and(|on| on.run_id() != run_id) {
            return Ok(matches!(order, SingOrder::Stop));
        }
        if let Some(On::Heard(_)) = place.on {
            return self.order_heard(&mut place, &order);
        }
        let on = place.on.as_mut();
        if matches!(order, SingOrder::Stop) {
            if let Some(On::Song(song)) = on {
                song.stops_sharing(Ended::Left);
            }
            if place.on.is_some() {
                self.clear(&mut place);
            }
            return Ok(true);
        }
        if hidden && matches!(order, SingOrder::Play { .. } | SingOrder::Alive) {
            return Ok(false);
        }
        let sent = match on {
            // The others would hear it jump, and it would be another song than theirs.
            Some(On::Song(song))
                if song.sharing.is_some() && matches!(order, SingOrder::Seek { .. }) =>
            {
                return Ok(false)
            }
            Some(On::Song(song)) => {
                let order = match order {
                    // It is only for the points.
                    SingOrder::Play { microphone } => SingOrder::Play {
                        microphone: microphone && song.singer.is_some(),
                    },
                    SingOrder::Delay { ms } => {
                        let ms = ms.clamp(*DELAYS.start(), *DELAYS.end());
                        if let Some(singer) = &mut song.singer {
                            singer.delay = ms;
                        }
                        SingOrder::Delay { ms }
                    }
                    order => order,
                };
                song.orders.try_send(order)
            }
            Some(On::Trial(trial)) if matches!(order, SingOrder::Alive) => {
                trial.orders.try_send(order)
            }
            _ => return Ok(false),
        };
        match sent {
            Ok(()) => Ok(true),
            Err(mpsc::error::TrySendError::Closed(_)) => Ok(false),
            Err(mpsc::error::TrySendError::Full(_)) => {
                let why = format!("{NAME} does not answer");
                Err(CommandError::new(ErrorCode::KaraokeFailed, why))
            }
        }
    }

    /// Says how the song goes, and counts the points.
    pub fn tell(&self, run_id: &JobId, news: sing::News) {
        let mut place = self.lock();
        let Some(song) = place.song(run_id) else {
            return;
        };
        let (phase, ms, why) = match news {
            sing::News::Jumped(ms) => {
                if let Some(singer) = &mut song.singer {
                    singer.score.restart(signed(ms));
                    singer.whole = ms == 0;
                }
                if let Some(sharing) = &mut song.sharing {
                    sharing.restart();
                }
                return song.count(None);
            }
            sing::News::Voice { ms, note, level } => {
                let Some(singer) = &mut song.singer else {
                    return;
                };
                let heard = singer.score.hear(score::Heard {
                    ms: signed(ms),
                    note: note.map(|note| note as f32),
                    level: level as f32,
                });
                let voice = SingVoice {
                    run_id: *run_id,
                    ms,
                    note,
                    level,
                    heard,
                };
                if let Some(sharing) = &mut song.sharing {
                    sharing.voice(Voice {
                        ms,
                        note,
                        level,
                        heard,
                    });
                }
                return (self.announce)(Told::Voice(&voice));
            }
            sing::News::Sound { ms, opus } => {
                if let Some(sharing) = &mut song.sharing {
                    sharing.sound(ms, opus);
                }
                return;
            }
            sing::News::Playing { ms, microphone } => {
                if !microphone {
                    song.singer = None;
                }
                song.state.microphone = microphone;
                (SingPhase::Playing, ms, None)
            }
            sing::News::At(ms) => (SingPhase::Playing, ms, None),
            sing::News::Paused(ms, why) => {
                song.state.microphone = false;
                (SingPhase::Paused, ms, Some(why))
            }
        };
        let state = &mut song.state;
        (state.phase, state.ms, state.why, state.at) = (phase, ms, why, now());
        // A voice comes that much later than what it was sung with.
        let late = song.singer.as_ref().map_or(0, |singer| singer.delay.max(0));
        self.count(song, signed(ms) - i64::from(late));
        if song.state.phase == SingPhase::Paused {
            song.shares_pause();
        }
    }

    /// Tells the points, and how each line that is over went, one by one.
    fn count(&self, song: &mut Song, ms: i64) {
        let over = song.singer.as_mut().map(|singer| singer.score.passed(ms));
        let over = over.unwrap_or_default();
        if over.is_empty() {
            song.count(song.last());
            return (self.announce)(Told::Song(&song.state));
        }
        for line in over {
            song.count(Some(line));
            (self.announce)(Told::Song(&song.state));
        }
    }

    /// The song got to its end: tells how its last lines went, and gives what was done in it if it
    /// was sung whole.
    pub fn over(&self, run_id: &JobId, total: u64) -> Option<Feat> {
        let mut place = self.lock();
        let song = place.song(run_id)?;
        if song.singer.is_some() {
            (song.state.ms, song.state.at) = (total, now());
            song.state.microphone = false;
            // Every line ends before this.
            self.count(song, i64::MAX);
        }
        if song.sharing.is_some() {
            song.shares_end();
            song.stops_sharing(Ended::Sung(song.state.score.clone()));
            // The lyrics are not those of the song.
            return None;
        }
        let singer = song.singer.as_ref().filter(|singer| singer.whole)?;
        let points = song.state.score.as_ref()?.points;
        (points > 0).then(|| Feat {
            item_id: song.state.item_id,
            folder: song.folder,
            lines: Arc::clone(&singer.lines),
            mark: SongMark {
                difficulty: singer.difficulty,
                points,
                name: singer.name.clone(),
            },
        })
    }

    /// Closes a song that ended by itself. `record`: nobody had done so many points in it.
    pub fn finish(&self, run_id: &JobId, total: u64, ended: Result<End, Failure>, record: bool) {
        let outcome = match &ended {
            Ok(_) => "done",
            Err(Failure::Stopped(Stop::Canceled)) => "closed",
            Err(_) => "error",
        };
        tracing::info!(outcome, "song finished");
        let mut place = self.lock();
        let on = place.on.take_if(|on| on.run_id() == run_id);
        let Some(On::Song(mut song)) = on else {
            return;
        };
        if matches!(ended, Ok(End::Alone)) {
            place.kept = Some(Kept::of(&mut song));
        }
        self.end(*song, |state| match ended {
            Ok(End::Over) => {
                state.ms = total;
                if let Some(score) = &mut state.score {
                    score.record = record;
                }
            }
            Ok(End::Alone) => state.why = Some(SingPause::Silence),
            Err(Failure::Stopped(Stop::Canceled)) => {}
            Err(failure) => {
                state.phase = SingPhase::Error;
                state.error = Some(runs::reason(reason(failure), ErrorCode::KaraokeFailed));
            }
        });
    }

    /// Says how the microphone that is being tried goes.
    pub fn tell_trial(&self, run_id: &JobId, news: check::News) {
        let mut place = self.lock();
        let Some(trial) = place.trial(run_id) else {
            return;
        };
        let state = &mut trial.state;
        state.phase = SoundCheckPhase::Running;
        match news {
            check::News::Open => {}
            check::News::Progress(done) => state.progress = done,
            check::News::Voice { note, level } => {
                state.level = level;
                if note.is_some() && level > 0.0 {
                    trial.loudness.add(level as f32, 1);
                    // A quiet one is known too, once it was heard for a while.
                    state.heard |= level as f32 >= CLEAR || trial.loudness.usual().is_some();
                }
            }
        }
        (self.announce)(Told::Check(&trial.state));
    }

    /// Closes a microphone whose trial ended by itself, with the delay if that was measured.
    pub fn finish_trial(&self, run_id: &JobId, ended: Result<Option<i32>, Failure>) {
        let outcome = match &ended {
            Ok(_) => "done",
            Err(Failure::Stopped(Stop::Canceled)) => "closed",
            Err(_) => "error",
        };
        tracing::info!(outcome, "microphone tried");
        let mut place = self.lock();
        let on = place.on.take_if(|on| on.run_id() == run_id);
        let Some(On::Trial(trial)) = on else {
            return;
        };
        self.end_trial(&mut place, *trial, |state| match ended {
            Ok(delay) => {
                state.delay = delay;
                if delay.is_some() {
                    state.progress = 1.0;
                }
            }
            Err(Failure::Stopped(Stop::Canceled)) => {}
            Err(failure) => {
                state.phase = SoundCheckPhase::Error;
                state.error = Some(runs::reason(reason(failure), ErrorCode::KaraokeFailed));
            }
        });
    }
}

/// Why something failed, for the window.
pub fn reason(failure: Failure) -> CommandError {
    match failure {
        Failure::Stopped(Stop::Failed(e)) => e,
        Failure::Stopped(Stop::Canceled) => {
            CommandError::new(ErrorCode::KaraokeFailed, format!("{NAME} was stopped"))
        }
        Failure::Broken(why) | Failure::Failed(why) => {
            CommandError::new(ErrorCode::KaraokeFailed, why)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    /// Better no song than one that goes on with nobody in front.
    #[test]
    fn one_that_cannot_be_told_to_pause_is_closed() {
        let told: Arc<Mutex<Vec<SingPhase>>> = Arc::default();
        let hears = Arc::clone(&told);
        let stage = Stage::new(move |told| {
            if let Told::Song(state) = told {
                hears.lock().unwrap().push(state.phase);
            }
        });
        let song = stage.open((1, JobId::new_v4()), None, None, None, None);
        let song = song.unwrap();
        for _ in 0..ORDERS {
            stage.order(&song.state.run_id, SingOrder::Pause).unwrap();
        }
        let full = stage
            .order(&song.state.run_id, SingOrder::Pause)
            .unwrap_err();
        assert_eq!(full.code, ErrorCode::KaraokeFailed);
        assert!(stage.now().is_some());
        stage.in_view(false);
        assert!(stage.now().is_none());
        assert_eq!(
            *told.lock().unwrap(),
            [SingPhase::Loading, SingPhase::Ended]
        );
    }

    /// What a person sang with a microphone says how loud they are, for the next song.
    #[test]
    fn a_microphone_that_was_tried_is_remembered() {
        let told = Arc::new(Mutex::new(Vec::new()));
        let heard = told.clone();
        let stage = Stage::new(move |what| {
            if let Told::Check(check) = what {
                heard.lock().unwrap().push(check.heard);
            }
        });
        let usb = Some("usb");
        let try_out = |level: f64, clean: bool| {
            let opened = stage.open_trial(SoundCheckKind::Level, usb.map(str::to_owned), clean);
            let trial = opened.unwrap().unwrap_or_else(|_| panic!("it is hidden"));
            for note in [Some(60.0), None] {
                for _ in 0..80 {
                    let level = if note.is_some() { level } else { 0.9 };
                    stage.tell_trial(&trial.state.run_id, check::News::Voice { note, level });
                }
            }
            stage.order(&trial.state.run_id, SingOrder::Stop).unwrap();
            told.lock().unwrap().last().copied()
        };
        assert_eq!(stage.usual(usb, true), USUAL);
        assert_eq!(try_out(0.0, true), Some(false));
        assert_eq!(stage.usual(usb, true), USUAL, "nobody said anything");
        assert_eq!(try_out(0.25, true), Some(true));
        assert_eq!(
            (stage.usual(usb, true), stage.usual(None, true)),
            (0.25, USUAL)
        );
        // The first trial, from when it opens until it ends, and what it took to know the quiet one.
        let quiet = told.lock().unwrap().iter().filter(|heard| !**heard).count();
        assert_eq!(quiet, 162 + 60);
        // With its noise it is another one, and neither takes the place of the other.
        assert_eq!(stage.usual(usb, false), USUAL);
        assert_eq!(try_out(0.5, false), Some(true));
        assert_eq!(
            (stage.usual(usb, false), stage.usual(usb, true)),
            (0.5, 0.25)
        );
    }

    /// The tones of a delay have to get here as they sound, and that says nothing of a voice.
    #[test]
    fn a_delay_is_measured_with_the_sound_as_it_comes() {
        let stage = Stage::new(|_| {});
        for (kind, clean, heard) in [
            (SoundCheckKind::Level, true, true),
            (SoundCheckKind::Level, false, false),
            (SoundCheckKind::Delay, true, false),
        ] {
            let opened = stage.open_trial(kind, None, clean).unwrap();
            let opened = opened.unwrap_or_else(|_| panic!("it is hidden"));
            assert_eq!(opened.clean, heard, "{kind:?}");
        }
    }
}
