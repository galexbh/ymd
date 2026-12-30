//! The song of the room, and how the copy of it that everybody has goes.

use super::{wrong, Do, State};
use crate::model::{CmdResult, CommandError, JobError, RoomCopy, RoomSong};
use crate::rooms::parts::Parts;
use crate::rooms::say::{self, Chosen, Order, Said};
use crate::rooms::sheet::Sheet;
use crate::rooms::wire::ALL;
use crate::rooms::{address, trust};
use std::sync::Arc;

pub(super) struct Song {
    pub number: u32,
    pub chosen: Chosen,
    /// For the host, what everybody else gets.
    pub texts: Arc<[String]>,
    /// For a guest, what has come of that.
    pub parts: Option<Parts>,
    pub sheet: Option<Arc<Sheet>>,
}

/// Every 5 hundredths: nobody needs more of the copy of somebody else.
fn roughly(progress: Option<f64>) -> Option<f64> {
    progress.map(|done| (done.clamp(0.0, 1.0) * 20.0).round() / 20.0)
}

pub(super) fn copy_of(state: say::Copy, progress: Option<f64>) -> RoomCopy {
    match state {
        say::Copy::Missing => RoomCopy::Missing,
        say::Copy::Preparing => RoomCopy::Preparing {
            progress: progress.filter(|done| (0.0..=1.0).contains(done)),
        },
        say::Copy::Checking => RoomCopy::Checking,
        say::Copy::Other => RoomCopy::Other,
        say::Copy::Ready => RoomCopy::Ready,
    }
}

impl State {
    pub(super) fn song_now(&self) -> Order {
        Order::Song {
            song: self.songs,
            is: self.song.as_ref().map(|song| song.chosen.clone()),
        }
    }

    /// The host changes the song, or takes it away. The table starts again.
    pub fn choose(
        &mut self,
        song: Option<(Chosen, Arc<Sheet>, Arc<[String]>)>,
    ) -> CmdResult<Vec<Do>> {
        self.commands()?;
        self.songs = self.songs.saturating_add(1);
        let song = song.map(|(chosen, sheet, texts)| Song {
            number: self.songs,
            chosen,
            texts,
            parts: None,
            sheet: Some(sheet),
        });
        let mut to_do = self.puts(song);
        to_do.push(Do::Tell(ALL, self.song_now()));
        if let Some(song) = &self.song {
            to_do.push(Do::Hand(ALL, song.number, Arc::clone(&song.texts)));
            to_do.push(Do::Look);
        }
        to_do.extend(self.tells_table());
        Ok(to_do)
    }

    pub(super) fn puts(&mut self, song: Option<Song>) -> Vec<Do> {
        self.room.song = song.as_ref().map(|song| RoomSong {
            item_id: None,
            title: song.chosen.title.clone(),
            ms: song.chosen.ms,
            site: song.chosen.extractor.clone(),
            gettable: address::of(&song.chosen.extractor, &song.chosen.id).is_some(),
            error: None,
        });
        self.song = song;
        self.before = None;
        self.changes_turns(Vec::clear);
        self.shows_copies();
        (self.go, self.done, self.copy, self.again) = (None, None, None, None);
        self.begun = None;
        vec![Do::Hush]
    }

    fn shows_copies(&mut self) {
        let ids: Vec<_> = self.room.people.iter().map(|person| person.id).collect();
        for id in ids {
            self.shows_copy(id);
        }
    }

    fn shows_copy(&mut self, id: u8) {
        let copy = self.copy_of(id);
        if let Some(person) = self.person(id) {
            person.copy = copy;
        }
    }

    /// Somebody says how their copy of a song is.
    pub(super) fn copy_is(&mut self, id: u8, song: u32, copy: RoomCopy) {
        self.told.entry(id).or_default().copy = Some((song, copy));
        self.shows_copy(id);
    }

    pub(super) fn changes_song(&mut self, number: u32, is: Option<Chosen>) -> Vec<Do> {
        let chosen = is.and_then(trust::chosen);
        let same = self
            .song
            .as_ref()
            .is_some_and(|song| song.number == number && Some(&song.chosen) == chosen.as_ref());
        if same {
            // They were at the door again meanwhile.
            let before = self.before.take();
            let Some(before) = before.filter(|_| self.room.song.is_none()) else {
                return Vec::new();
            };
            self.room.song = Some(before);
            self.shows_copies();
            return vec![Do::Look];
        }
        let song = chosen.and_then(|chosen| {
            let parts = Parts::new(chosen.parts)?;
            Some(Song {
                number,
                chosen,
                texts: Arc::new([]),
                parts: Some(parts),
                sheet: None,
            })
        });
        self.puts(song)
    }

    pub(super) fn takes(&mut self, number: u32, part: u16, data: &str) -> Vec<Do> {
        let song = self.song.as_mut().filter(|song| song.number == number);
        let Some(song) = song else {
            return Vec::new();
        };
        let whole = song.parts.take_if(|parts| {
            parts.add(part, data);
            parts.is_whole()
        });
        let ms = song.chosen.ms;
        whole.map_or_else(Vec::new, |parts| vec![Do::Unpack(number, parts, ms)])
    }

    /// What the parts of the song were together. Without anything it cannot be sung.
    pub fn unpacked(&mut self, number: u32, sheet: Option<Sheet>) -> Vec<Do> {
        let song = self.song.as_mut().filter(|song| song.number == number);
        let Some(song) = song else {
            return Vec::new();
        };
        let Some(sheet) = sheet else {
            let CommandError { code, detail } = wrong("what came of the song makes no sense");
            return self.copy(
                number,
                RoomCopy::Missing,
                None,
                Some(JobError { code, detail }),
            );
        };
        let lines = sheet.lines.len();
        song.sheet = Some(Arc::new(sheet));
        self.fits_table(lines);
        vec![Do::Look]
    }

    /// How the own copy of a song goes: where it is in the catalog, and what went wrong with it.
    pub fn copy(
        &mut self,
        number: u32,
        copy: RoomCopy,
        item_id: Option<i64>,
        error: Option<JobError>,
    ) -> Vec<Do> {
        let shown = self.song.as_ref().filter(|song| song.number == number);
        let Some(song) = shown.and(self.room.song.as_mut()) else {
            return Vec::new();
        };
        (song.item_id, song.error) = (item_id, error);
        self.copy_is(self.room.me, number, copy);
        let (state, progress) = match copy {
            RoomCopy::Missing => (say::Copy::Missing, None),
            RoomCopy::Preparing { progress } => (say::Copy::Preparing, roughly(progress)),
            RoomCopy::Checking => (say::Copy::Checking, None),
            RoomCopy::Other => (say::Copy::Other, None),
            RoomCopy::Ready => (say::Copy::Ready, None),
        };
        let now = (number, state, progress);
        if self.copy == Some(now) {
            return Vec::new();
        }
        self.copy = Some(now);
        let copy = Said::Copy {
            song: number,
            state,
            progress,
        };
        vec![Do::Say(ALL, copy)]
    }
}
