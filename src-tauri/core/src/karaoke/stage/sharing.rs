//! What goes out of a song that is sung for others: how it goes and its voice, ten times a second.
//!
//! Who gets it is told with the place of the song held, so it must not ask for anything.

use super::Song;
use crate::karaoke::share::{Beat, Maker, Packet, Voice};
use crate::model::SingScore;
use tokio::sync::watch;

/// How a song that was sung for others ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Ended {
    /// It got to its end, with these points. Without any if nobody listened to who sang.
    Sung(Option<SingScore>),
    /// Whoever sang closed it.
    Left,
    /// Something else closed it, or failed. It can be sung again.
    Cut,
}

pub enum Shared {
    /// Its places are those of the song of the room.
    Beat(Beat),
    Ended(Ended),
}

/// Where what goes out goes.
pub struct Out {
    pub tell: Box<dyn Fn(Shared) + Send + Sync>,
    /// Whether the voice goes too. It can change at any moment.
    pub voice: watch::Receiver<bool>,
    /// How much later the own copy begins than the song that everybody follows, in milliseconds, and
    /// how long that one is.
    pub later: i64,
    pub total: u64,
}

pub(super) struct Sharing {
    out: Out,
    maker: Maker,
}

impl Sharing {
    pub fn new(out: Out) -> Self {
        let maker = Maker::default();
        Self { out, maker }
    }

    /// Where that is in the song of everybody, if it is in it.
    fn place(&self, ms: i64) -> Option<u64> {
        let ms = u64::try_from(ms.saturating_sub(self.out.later)).ok()?;
        Some(ms.min(self.out.total))
    }

    pub fn voice(&mut self, voice: Voice) {
        let ms = i64::try_from(voice.ms).ok().and_then(|ms| self.place(ms));
        if let Some(ms) = ms {
            self.maker.voice(Voice { ms, ..voice });
        }
    }

    /// The points at a place of the own copy.
    pub fn score(&mut self, ms: u64, score: Option<&SingScore>) {
        let ms = i64::try_from(ms).unwrap_or(i64::MAX);
        if let Some(score) = score {
            self.maker.score(self.place(ms).unwrap_or(0), score);
        }
    }

    pub fn restart(&mut self) {
        self.maker.restart();
    }

    fn tell(&mut self, ms: i64, opus: Vec<Packet>, how: How) {
        // What sounds before their song begins is of nobody else.
        let Some(ms) = self.place(ms) else {
            return;
        };
        let mut beat = self.maker.beat(ms, opus);
        (beat.paused, beat.over) = (how == How::Paused, how == How::Over);
        (self.out.tell)(Shared::Beat(beat));
    }

    /// A tenth of a second of the voice, which can be nothing.
    pub fn sound(&mut self, ms: i64, opus: Vec<Packet>) {
        self.tell(ms, opus, How::Goes);
    }

    pub fn ends(self, how: Ended) {
        (self.out.tell)(Shared::Ended(how));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum How {
    Goes,
    Paused,
    Over,
}

impl Song {
    /// Everybody knows that it is in pause at this place of the own copy, or before their song.
    pub(super) fn shares_pause(&mut self) {
        let ms = i64::try_from(self.state.ms).unwrap_or(i64::MAX);
        if let Some(sharing) = &mut self.sharing {
            let ms = ms.max(sharing.out.later);
            sharing.tell(ms, Vec::new(), How::Paused);
        }
    }

    /// Everybody knows that there is no more of it, and with which points.
    pub(super) fn shares_end(&mut self) {
        if let Some(sharing) = &mut self.sharing {
            sharing.tell(i64::MAX, Vec::new(), How::Over);
        }
    }

    pub(super) fn stops_sharing(&mut self, how: Ended) {
        if let Some(sharing) = self.sharing.take() {
            sharing.ends(how);
        }
    }
}
