//! The song that somebody else sings, as it is heard here.
//!
//! - It never takes the place of a song nor of a microphone of this computer, and any of them takes
//!   its place.
//! - What is seen of who sings waits for its voice to be heard. The window gets it as if it were sung
//!   here, with `remote`.
//! - Until something of them is heard it is still being opened: they count «3, 2, 1», and nothing is
//!   wrong. A voice can only be lost after that.

use super::{now, reason, Kept, On, Place, Stage, Told, ORDERS};
use crate::addon::program::Failure;
use crate::addon::{runs, Gone, Stop};
use crate::karaoke::hear::{Asked, News};
use crate::karaoke::share::{Beat, Coming};
use crate::model::{
    CmdResult, ErrorCode, JobId, SingOrder, SingPause, SingPhase, SingScore, SingState, SingVoice,
};
use tokio::sync::{mpsc, watch};

/// The own copy of a song that somebody else sings.
#[derive(Debug, Clone, Copy)]
pub struct Copy {
    pub item_id: i64,
    pub folder: JobId,
    /// How long it is.
    pub ms: u64,
    /// How much later than that of who sings it begins, in milliseconds.
    pub later: i64,
}

impl Copy {
    /// Where a place of the song of who sings is in this one.
    fn place(&self, ms: u64) -> u64 {
        ms.saturating_add_signed(self.later).min(self.ms)
    }
}

pub(super) struct Heard {
    pub state: SingState,
    pub copy: Copy,
    coming: Coming,
    orders: mpsc::Sender<Asked>,
    _alive: watch::Sender<()>,
}

/// What came of giving it more to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goes {
    On,
    /// It is over, because somebody closed it or it failed. Nobody wants it to open again.
    Over,
    /// Something of this computer took its place.
    Aside,
}

/// How loud everything is, from 0 to 1. It is the same for whoever sings next.
#[derive(Debug, Clone, Copy)]
pub(super) struct Volume {
    pub music: f64,
    pub voice: f64,
}

impl Default for Volume {
    fn default() -> Self {
        Self {
            music: 0.8,
            voice: 1.0,
        }
    }
}

/// What the work of hearing somebody needs.
pub struct OpenedHeard {
    pub run_id: JobId,
    pub gone: Gone,
    pub asked: mpsc::Receiver<Asked>,
    pub music: f64,
    pub voice: f64,
}

impl Place {
    fn heard(&mut self, run_id: &JobId) -> Option<&mut Heard> {
        match &mut self.on {
            Some(On::Heard(heard)) if heard.state.run_id == *run_id => Some(heard),
            _ => None,
        }
    }
}

impl Stage {
    /// Makes room to hear somebody, unless something of this computer is there.
    pub fn open_heard(&self, copy: Copy) -> Option<OpenedHeard> {
        let mut place = self.lock();
        if place.closed || matches!(place.on, Some(On::Song(_) | On::Trial(_))) {
            return None;
        }
        self.clear(&mut place);
        let (alive, gone) = watch::channel(());
        let (orders, asked) = mpsc::channel(ORDERS);
        let run_id = JobId::new_v4();
        let state = SingState {
            run_id,
            item_id: copy.item_id,
            phase: SingPhase::Loading,
            ms: copy.place(0),
            at: now(),
            why: None,
            microphone: false,
            score: None,
            remote: true,
            error: None,
        };
        (self.announce)(Told::Song(&state));
        place.on = Some(On::Heard(Box::new(Heard {
            state,
            copy,
            coming: Coming::default(),
            orders,
            _alive: alive,
        })));
        let Volume { music, voice } = place.volume;
        Some(OpenedHeard {
            run_id,
            gone: Gone::new(gone),
            asked,
            music,
            voice,
        })
    }

    /// Gives it what came of who sings.
    pub fn heard(&self, run_id: &JobId, beat: Beat) -> Goes {
        let mut place = self.lock();
        if place.over == Some(*run_id) {
            return Goes::Over;
        }
        let Some(heard) = place.heard(run_id) else {
            return Goes::Aside;
        };
        heard.coming.push(beat.clone());
        // If the program does not listen, that tenth of a second is not heard.
        let _ = heard.orders.try_send(Asked::Beat(beat));
        Goes::On
    }

    pub fn closed_heard(&self, run_id: &JobId) -> bool {
        self.lock().unwanted == Some(*run_id)
    }

    /// Whoever sang is done. What came of them is still heard, and then it is over.
    pub fn heard_all(&self, run_id: &JobId) {
        if let Some(heard) = self.lock().heard(run_id) {
            // If it does not listen, it ends with its room.
            let _ = heard.orders.try_send(Asked::End);
        }
    }

    /// An order of the window for somebody who sings somewhere else. Nobody can tell them to pause.
    pub(super) fn order_heard(&self, place: &mut Place, order: &SingOrder) -> CmdResult<bool> {
        let Some(On::Heard(heard)) = &place.on else {
            return Ok(false);
        };
        match *order {
            SingOrder::Stop => {
                place.over = Some(heard.state.run_id);
                place.unwanted = place.over;
                self.clear(place);
            }
            SingOrder::Volume { music, voice } => {
                // The next one is on its way if there are so many.
                let _ = heard.orders.try_send(Asked::Volume { music, voice });
                place.volume = Volume { music, voice };
            }
            // ymd says it by itself.
            SingOrder::Alive => {}
            SingOrder::Play { .. }
            | SingOrder::Pause
            | SingOrder::Seek { .. }
            | SingOrder::Delay { .. } => return Ok(false),
        }
        Ok(true)
    }

    pub(super) fn end_heard(&self, heard: Heard, how: impl FnOnce(&mut SingState)) {
        let mut state = heard.state;
        (state.phase, state.why, state.at) = (SingPhase::Ended, None, now());
        how(&mut state);
        (self.announce)(Told::Song(&state));
    }

    /// Says how what is heard goes.
    pub fn tell_heard(&self, run_id: &JobId, news: News) {
        let mut place = self.lock();
        let Some(heard) = place.heard(run_id) else {
            return;
        };
        let state = &mut heard.state;
        match news {
            News::Ready => return,
            News::Paused(_, SingPause::Waiting) if state.phase == SingPhase::Loading => return,
            News::Paused(ms, why) => {
                (state.phase, state.why) = (SingPhase::Paused, Some(why));
                state.ms = heard.copy.place(ms);
            }
            News::At(ms) => {
                (state.phase, state.why) = (SingPhase::Playing, None);
                state.ms = heard.copy.place(ms);
                state.at = now();
                return self.shows(heard, ms);
            }
        }
        state.at = now();
        (self.announce)(Told::Song(state));
    }

    /// Shows what was sung until a place, now that it is heard: the notes, and then how each line
    /// that is over went, one by one.
    fn shows(&self, heard: &mut Heard, until: u64) {
        let mut told = false;
        for beat in heard.coming.until(until) {
            for voice in &beat.notes {
                (self.announce)(Told::Voice(&SingVoice {
                    run_id: heard.state.run_id,
                    ms: heard.copy.place(voice.ms),
                    note: voice.note,
                    level: voice.level,
                    heard: voice.heard,
                }));
            }
            let before = heard.state.score.as_ref().and_then(|score| score.last);
            let score = |last| SingScore {
                points: beat.points,
                hits: beat.hits,
                last,
                best: beat.best,
                record: false,
            };
            heard.state.score = Some(score(before));
            for line in heard.coming.new_lines(&beat) {
                heard.state.score = Some(score(Some(line)));
                (self.announce)(Told::Song(&heard.state));
                told = true;
            }
        }
        if !told {
            (self.announce)(Told::Song(&heard.state));
        }
    }

    /// Closes what was heard, once it ended by itself.
    pub fn finish_heard(&self, run_id: &JobId, ended: Result<(), Failure>) {
        let mut place = self.lock();
        let on = place.on.take_if(|on| on.run_id() == run_id);
        let Some(On::Heard(mut heard)) = on else {
            return;
        };
        place.over = Some(*run_id);
        if ended.is_ok() {
            self.shows(&mut heard, u64::MAX);
        }
        self.end_heard(*heard, |state| match ended {
            Ok(()) | Err(Failure::Stopped(Stop::Canceled)) => {}
            Err(failure) => {
                state.phase = SingPhase::Error;
                state.error = Some(runs::reason(reason(failure), ErrorCode::KaraokeFailed));
            }
        });
    }

    /// Nobody sings for the others any more, here or somewhere else.
    pub fn hush(&self) {
        let mut place = self.lock();
        if place.on.as_ref().is_some_and(On::is_shared) {
            self.clear(&mut place);
        }
        place.kept.take_if(|kept| kept.shared);
    }

    /// There is no way to the others for now. What is sung here closes, and waits where it is as after
    /// a long pause. What is heard of them is over.
    pub fn rest(&self) {
        let mut place = self.lock();
        match place.on.take_if(|on| on.is_shared()) {
            Some(On::Song(mut song)) => {
                // With what was sung after the last place that the program told.
                song.count(song.last());
                place.kept = Some(Kept::of(&mut song));
                self.end(*song, |state| state.why = Some(SingPause::Silence));
            }
            Some(On::Heard(heard)) => self.end_heard(*heard, |_| {}),
            Some(On::Trial(_)) | None => {}
        }
    }
}
