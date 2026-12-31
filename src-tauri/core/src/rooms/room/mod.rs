//! What a room is and what changes it. Pure: what happens goes in, what there is to do comes out
//! ([`Do`]), and whoever has the clock and the connection does it ([`super::live`]).
//!
//! - The table of the host is the one that counts: the people, the song and the turns come from
//!   there, whole each time. The server only lets the host give them, and here nobody else can.
//! - What is lost with the connection is not sent again piece by piece: whoever comes back is told
//!   how everything is.
//! - Each turn has a number that is never used again. A turn that has to be sung again gets another
//!   one, so what is still on its way from the one before is of no turn.
//! - Nothing here is written in a log.

mod gone;
mod people;
mod song;
mod turns;

use super::beat::Go;
use super::invite::Door;
use super::parts::Parts;
use super::say::{self, Card, Chosen, Gone, Order, Points, Said};
use super::sheet::Sheet;
use super::trust;
use super::wire::{FromServer, Seat, ToServer, Why, ALL, HOST, PLACE_WAITS};
use crate::karaoke::share::Beat;
use crate::model::{
    CommandError, JobId, Room, RoomCopy, RoomOut, RoomPerson, RoomPhase, RoomSong, SingDifficulty,
};
use people::{person, turns_away, Call, Told};
use song::{copy_of, Song};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use turns::Begun;
pub use turns::Ended;

/// What there is to do after something happens, in this order.
pub enum Do {
    /// Asks something of the server.
    Ask(ToServer),
    /// Says something to somebody, or to [`ALL`].
    Say(u8, Said),
    /// The same, once the voice that is on its way is out.
    SayLast(u8, Said),
    /// The same, as the host.
    Tell(u8, Order),
    /// All that there is to know of the song, in its parts.
    Hand(u8, u32, Arc<[String]>),
    /// Every part of the song of the host came. What they are together goes to [`State::unpacked`].
    Unpack(u32, Parts, u64),
    /// Looks for the own copy of the song: how it is goes to [`State::copy`].
    Look,
    /// Somebody else sings this.
    Hear(Go, Beat),
    /// Whoever sang this got to the end, and nothing more of it comes.
    Over(Go),
    /// Nothing of the song sounds here any more, nor of who sings it.
    Hush,
    /// The same, but what was being sung here waits where it was: [`State::resume`].
    Rest,
    /// Leaves the server.
    Close,
}

pub struct State {
    room: Room,
    mine: Card,
    /// The place of whoever is here.
    seat: Option<Seat>,
    calls: Vec<Call>,
    told: BTreeMap<u8, Told>,
    /// What they said of only listening, if they did.
    listens: Option<bool>,
    /// The same of their voice.
    mutes: Option<bool>,
    /// Those without a connection, known or not, and until when their place waits.
    away: Vec<(u8, i64)>,
    song: Option<Song>,
    /// What was shown of it before whoever is here had to call at the door again.
    before: Option<RoomSong>,
    /// The last number of a song and of a turn.
    songs: u32,
    turns: u32,
    /// Who the server was told that sings.
    singer: Option<u8>,
    /// What is being sung, here or somewhere else.
    go: Option<Go>,
    /// How the turn that is sung began, here or somewhere else.
    begun: Option<Begun>,
    /// For the host, the number of the next one who leaves and has something in the table.
    next_gone: u16,
    /// For a guest, those of the table who the server does not have, as the host says, and until when they
    /// are waited for.
    gone: Vec<(Option<i64>, Gone)>,
    /// How long that is, in milliseconds.
    waits: i64,
    /// What time it is, in milliseconds since 1970.
    now: i64,
    /// What was done in the last turn from here, until the table of the host has it.
    done: Option<(u32, Points)>,
    /// What everybody was told of the own copy.
    copy: Option<(u32, say::Copy, Option<f64>)>,
}

/// A room of which nothing is known.
fn empty(room_id: JobId, server: String) -> Room {
    Room {
        room_id,
        phase: RoomPhase::Connecting,
        server,
        me: HOST,
        host: false,
        ends_at: 0,
        invitation: None,
        people: Vec::new(),
        knocks: Vec::new(),
        song: None,
        difficulty: SingDifficulty::Normal,
        turns: Vec::new(),
        playing: false,
        muted: false,
        unheard: false,
    }
}

/// When the place of somebody stops waiting for them, if they have `left` seconds at `now`.
fn waits_until(now: i64, left: i64) -> i64 {
    now.saturating_add(left.saturating_mul(1000))
}

fn wrong(why: &str) -> CommandError {
    CommandError::unknown(why)
}

impl State {
    /// `invitation` is only of who opens it: the host.
    pub fn new(server: String, invitation: Option<String>, mine: &Card) -> Self {
        let mine = trust::card(mine);
        let mut room = empty(JobId::new_v4(), server);
        if invitation.is_some() {
            room.people.push(person(HOST, &mine, RoomCopy::Missing));
        }
        (room.host, room.invitation) = (invitation.is_some(), invitation);
        Self {
            room,
            mine,
            seat: None,
            calls: Vec::new(),
            told: BTreeMap::new(),
            listens: None,
            mutes: None,
            away: Vec::new(),
            song: None,
            before: None,
            songs: 0,
            turns: 0,
            singer: None,
            go: None,
            begun: None,
            next_gone: gone::FIRST,
            gone: Vec::new(),
            waits: waits_until(0, PLACE_WAITS),
            now: 0,
            done: None,
            copy: None,
        }
    }

    /// The same, with as much time for whoever has to come back because the server lost the room.
    #[must_use]
    pub fn that_waits(mut self, waits: Duration) -> Self {
        self.waits = i64::try_from(waits.as_millis()).unwrap_or(i64::MAX);
        self
    }

    /// Whatever happens next, it is at `now`: milliseconds since 1970.
    pub fn at(&mut self, now: i64) -> &mut Self {
        self.now = now;
        self
    }

    pub fn room(&self) -> &Room {
        &self.room
    }

    /// The number of the song, which one it is, and what it is sung with, once it is all here. There is
    /// none at the door.
    pub fn song(&self) -> Option<(u32, &Chosen, Option<&Arc<Sheet>>)> {
        let song = self.song.as_ref().filter(|_| self.room.song.is_some())?;
        Some((song.number, &song.chosen, song.sheet.as_ref()))
    }

    /// The number of the song that whoever is here has, although they are at the door again: it can still
    /// be that of the room when they come in.
    pub fn last_song(&self) -> Option<u32> {
        self.song.as_ref().map(|song| song.number)
    }

    fn is_in(&self) -> bool {
        self.room.phase == RoomPhase::In
    }

    fn is_host(&self) -> bool {
        self.room.host
    }

    fn person(&mut self, id: impl Into<u16>) -> Option<&mut RoomPerson> {
        let id = id.into();
        self.room.people.iter_mut().find(|person| person.id == id)
    }

    // ───────────── The connection ─────────────

    /// What the server says. `door` is the one that the room has now, for the host, and `now` is in
    /// milliseconds since 1970.
    pub fn server(&mut self, said: FromServer, door: Option<&Door>, now: i64) -> Vec<Do> {
        self.now = now;
        match said {
            FromServer::In {
                you,
                seat,
                left,
                people,
                away,
            } => {
                if self
                    .seat
                    .replace(seat.clone())
                    .is_some_and(|had| had != seat)
                {
                    self.starts_over();
                }
                let left = i64::try_from(left).unwrap_or(0).saturating_mul(1000);
                self.room.ends_at = now.saturating_add(left);
                let away = away.into_iter();
                self.away = away
                    .map(|one| (one.id, waits_until(now, one.left)))
                    .collect();
                self.comes_in(you, &people, door)
            }
            // The host calls at no door.
            FromServer::Wait if self.is_host() => Vec::new(),
            FromServer::Wait => self.waits(),
            FromServer::Unknock { call } => {
                self.calls.retain(|other| other.call != call);
                self.room.knocks.retain(|knock| knock.call != call);
                Vec::new()
            }
            FromServer::Joined { id, call } => self.joined(id, call, door),
            FromServer::Away { id } => {
                self.away.retain(|(other, _)| *other != id);
                self.away.push((id, waits_until(now, PLACE_WAITS)));
                self.shows_away();
                self.cut(id)
            }
            FromServer::Back { id } => {
                self.away.retain(|(other, _)| *other != id);
                self.shows_away();
                // Even if nobody had noticed that they were gone.
                let mut to_do = self.cut(id);
                to_do.extend(self.catch_up(id));
                to_do
            }
            FromServer::Left { id } => self.left(id),
            FromServer::Out { why } => match why {
                Why::Refused => self.out(RoomOut::Refused, None),
                Why::PutOut => self.out(RoomOut::PutOut, None),
                Why::Over => self.out(RoomOut::Over, None),
                Why::Full => self.out(RoomOut::Full, None),
                Why::Replaced => self.out(RoomOut::Replaced, None),
                Why::Rude if !self.is_host() => self.out(RoomOut::Rude, None),
                // Their place is still theirs.
                Why::Rude | Why::Slow | Why::Other => Vec::new(),
            },
            // Who calls comes through `knock`, once their card is open.
            FromServer::Knock { .. } | FromServer::Here | FromServer::Other => Vec::new(),
        }
    }

    /// Whoever is here is at the door, also if they were in before: then the server lost the room. They
    /// know as much of it as anybody who calls.
    fn waits(&mut self) -> Vec<Do> {
        let server = std::mem::take(&mut self.room.server);
        let before = self.room.song.take();
        self.room = Room {
            phase: RoomPhase::Waiting,
            muted: self.room.muted,
            ..empty(self.room.room_id, server)
        };
        // With the same song, what they have of it is still of use.
        self.before = before.or(self.before.take());
        self.told.clear();
        self.away.clear();
        self.gone.clear();
        (self.seat, self.go) = (None, None);
        (self.begun, self.done) = (None, None);
        vec![Do::Hush]
    }

    /// The server lost the room, and this is another one with the same name: nobody is who they were.
    /// The host keeps the song and the table, and tells them to whoever comes in again.
    fn starts_over(&mut self) {
        for id in self.known().into_iter().filter(|id| *id != HOST) {
            if self.is_host() {
                self.loses(id);
            } else {
                self.forget(id);
            }
        }
        if !self.is_host() {
            self.room.people.clear();
            self.go = None;
        }
        self.done = None;
    }

    fn comes_in(&mut self, me: u8, people: &[u8], door: Option<&Door>) -> Vec<Do> {
        self.room.phase = RoomPhase::In;
        self.room.me = me;
        // Those who wait are told again.
        self.calls.clear();
        self.room.knocks.clear();
        let mut to_do = Vec::new();
        if let Some(door) = door {
            let text = door.text().to_owned();
            to_do.push(Do::Ask(ToServer::Open { door: text }));
            let known = self.known();
            let strangers = people.iter().filter(|id| **id != me && !known.contains(id));
            to_do.extend(strangers.map(|id| turns_away(*id, door)));
        }
        for id in self.known().into_iter().filter(|id| !people.contains(id)) {
            self.forget(id);
        }
        if self.person(me).is_none() {
            // They still have what they had.
            if let Some((song, copy, progress)) = self.copy {
                self.copy_is(me, song, copy_of(copy, progress));
            }
            let told = self.told.entry(me).or_default();
            told.listens = self.listens == Some(true);
            told.muted = self.room.muted;
            let mut mine = person(me, &self.mine, self.copy_of(me));
            (mine.listens, mine.muted) = (self.listens == Some(true), self.room.muted);
            self.room.people.push(mine);
        }
        self.away.retain(|(id, _)| *id != me);
        self.shows_away();
        if self.is_host() {
            // It can be another room with the same name, if the server started again.
            to_do.push(self.names_singer());
        }
        to_do.extend(self.catch_up(ALL));
        to_do
    }

    /// The numbers of those who the server has in the room.
    fn known(&self) -> Vec<u8> {
        let people = self.room.people.iter();
        people.filter_map(|one| u8::try_from(one.id).ok()).collect()
    }

    fn shows_away(&mut self) {
        let away = std::mem::take(&mut self.away);
        for person in self
            .room
            .people
            .iter_mut()
            .filter(|one| gone::is_known(one))
        {
            let theirs = away.iter().find(|(id, _)| u16::from(*id) == person.id);
            person.away_until = theirs.map(|(_, until)| *until);
        }
        self.away = away;
    }

    fn away_until(&self, id: u8) -> Option<i64> {
        let mut away = self.away.iter();
        away.find(|(other, _)| *other == id)
            .map(|(_, until)| *until)
    }

    /// While somebody sings here, nothing comes from the server, or it does again. The connection can
    /// still go on by itself, and so does the song.
    pub fn quiet(&mut self, quiet: bool) -> Vec<Do> {
        self.room.unheard = quiet;
        Vec::new()
    }

    /// The connection was lost, and it is being looked for. If whoever is here was singing, they go on
    /// once they are back.
    pub fn lost(&mut self) -> Vec<Do> {
        (self.room.phase, self.room.unheard) = (RoomPhase::Lost, false);
        self.calls.clear();
        self.room.knocks.clear();
        let me = self.room.me;
        self.rests(me);
        if !self.current().is_some_and(|turn| turns::is_of(turn, me)) {
            self.go = None;
        }
        vec![Do::Rest]
    }

    /// There is no more room. With the daily limit, `until` is when it starts again.
    pub fn out(&mut self, why: RoomOut, until: Option<i64>) -> Vec<Do> {
        (self.room.phase, self.room.unheard) = (RoomPhase::Out { why, until }, false);
        self.room.invitation = None;
        self.calls.clear();
        self.room.knocks.clear();
        self.go = None;
        vec![Do::Hush, Do::Close]
    }

    /// Tells somebody, or everybody, how things are.
    fn catch_up(&mut self, to: u8) -> Vec<Do> {
        let mut to_do = Vec::new();
        if self.is_host() {
            to_do.push(Do::Tell(to, self.people()));
            to_do.push(Do::Tell(to, self.song_now()));
            if let Some(song) = self.song.as_ref() {
                to_do.push(Do::Hand(to, song.number, Arc::clone(&song.texts)));
            }
            to_do.extend(self.tells_turns(to));
        } else if to == HOST || to == ALL {
            // Sealed with their number: who has it is not only what the server says.
            to_do.push(Do::Say(HOST, Said::Card(self.mine.clone())));
            if let Some((turn, points)) = self.done {
                to_do.push(Do::Say(HOST, Said::Sung { turn, points }));
            }
        }
        if let Some(listens) = self.listens {
            to_do.push(Do::Say(to, Said::Listens { listens }));
        }
        if let Some(muted) = self.mutes {
            to_do.push(Do::Say(to, Said::Mutes { muted }));
        }
        if let Some((song, state, progress)) = self.copy {
            let copy = Said::Copy {
                song,
                state,
                progress,
            };
            to_do.push(Do::Say(to, copy));
        }
        to_do
    }

    // ───────────── What others say ─────────────

    /// What anybody says. It comes from who the server says that it does.
    pub fn said(&mut self, from: u8, said: Said) -> Vec<Do> {
        match said {
            Said::Card(card) if self.is_host() => self.meets_again(from, &trust::card(&card)),
            Said::Listens { listens } => self.listens(from, listens),
            Said::Mutes { muted } => {
                self.mutes(from, muted);
                Vec::new()
            }
            Said::Copy {
                song,
                state,
                progress,
            } => {
                self.copy_is(from, song, copy_of(state, progress));
                Vec::new()
            }
            Said::Sung { turn, points } if self.is_host() => self.sang(from, turn, points),
            Said::Stopped { turn, again } if self.is_host() => self.stops(from, turn, again),
            Said::Card(_) | Said::Sung { .. } | Said::Stopped { .. } | Said::Other => Vec::new(),
        }
    }

    /// What the host orders. The server lets nobody else, and neither does this.
    pub fn ordered(&mut self, from: u8, order: Order) -> Vec<Do> {
        if self.is_host() || from != HOST {
            return Vec::new();
        }
        match order {
            Order::People { people } => {
                self.meets(&people);
                Vec::new()
            }
            Order::Song { song, is } => self.changes_song(song, is),
            Order::Part { song, part, data } => self.takes(song, part, &data),
            Order::Gone { gone } => {
                self.takes_gone(&gone);
                Vec::new()
            }
            Order::Turns {
                turns,
                difficulty,
                playing,
            } => self.takes_table(turns, difficulty, playing),
            Order::Other => Vec::new(),
        }
    }

    /// Whether the voice goes out with the points. Everybody is told, or they would think that
    /// something is wrong.
    pub fn mute(&mut self, muted: bool) -> Vec<Do> {
        (self.room.muted, self.mutes) = (muted, Some(muted));
        self.mutes(self.room.me, muted);
        vec![Do::Say(ALL, Said::Mutes { muted })]
    }
}

#[cfg(test)]
mod tests;
