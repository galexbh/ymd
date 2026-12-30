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

mod people;
mod song;
mod turns;

use super::beat::Go;
use super::invite::Door;
use super::parts::Parts;
use super::say::{self, Card, Chosen, Order, Points, Said};
use super::sheet::Sheet;
use super::trust;
use super::wire::{FromServer, ToServer, Why, ALL, HOST};
use crate::karaoke::share::Beat;
use crate::model::{CommandError, JobId, Room, RoomOut, RoomPerson, RoomPhase, SingDifficulty};
use people::{person, Call};
use song::{copy_of, Song};
use std::sync::Arc;

/// What there is to do after something happens, in this order.
pub enum Do {
    /// Asks something of the server.
    Ask(ToServer),
    /// Says something to somebody, or to [`ALL`].
    Say(u8, Said),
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
    /// Nothing of the song sounds here any more, nor of who sings it.
    Hush,
    /// Leaves the server.
    Close,
}

pub struct State {
    room: Room,
    mine: Card,
    calls: Vec<Call>,
    /// Those without a connection, known or not.
    away: Vec<u8>,
    song: Option<Song>,
    /// The last number of a song and of a turn.
    songs: u32,
    turns: u32,
    /// Who the server was told that sings.
    singer: Option<u8>,
    /// What is being sung, here or somewhere else.
    go: Option<Go>,
    /// How many times something began to be sung here.
    times: u8,
    /// What was done in the last turn from here, until the table of the host has it.
    done: Option<(u32, Points)>,
    /// A turn that somebody has to sing again, and the number it had.
    again: Option<(u32, u32)>,
    /// What everybody was told of the own copy.
    copy: Option<(u32, say::Copy, Option<f64>)>,
}

fn wrong(why: &str) -> CommandError {
    CommandError::unknown(why)
}

impl State {
    /// `invitation` is only of who opens it: the host.
    pub fn new(server: String, invitation: Option<String>, mine: &Card) -> Self {
        let mine = trust::card(mine);
        let host = invitation.is_some();
        let room = Room {
            room_id: JobId::new_v4(),
            phase: RoomPhase::Connecting,
            server,
            me: HOST,
            host,
            ends_at: 0,
            invitation,
            people: if host {
                vec![person(HOST, &mine)]
            } else {
                Vec::new()
            },
            knocks: Vec::new(),
            song: None,
            difficulty: SingDifficulty::Normal,
            turns: Vec::new(),
            muted: false,
        };
        Self {
            room,
            mine,
            calls: Vec::new(),
            away: Vec::new(),
            song: None,
            songs: 0,
            turns: 0,
            singer: None,
            go: None,
            times: 0,
            done: None,
            again: None,
            copy: None,
        }
    }

    pub fn room(&self) -> &Room {
        &self.room
    }

    /// The number of the song, which one it is, and what it is sung with, once it is all here.
    pub fn song(&self) -> Option<(u32, &Chosen, Option<&Arc<Sheet>>)> {
        let song = self.song.as_ref()?;
        Some((song.number, &song.chosen, song.sheet.as_ref()))
    }

    fn is_in(&self) -> bool {
        self.room.phase == RoomPhase::In
    }

    fn is_host(&self) -> bool {
        self.room.host
    }

    fn person(&mut self, id: u8) -> Option<&mut RoomPerson> {
        self.room.people.iter_mut().find(|person| person.id == id)
    }

    // ───────────── The connection ─────────────

    /// What the server says. `door` is the one that the room has now, for the host, and `now` is in
    /// milliseconds since 1970.
    pub fn server(&mut self, said: FromServer, door: Option<&Door>, now: i64) -> Vec<Do> {
        match said {
            FromServer::In {
                you,
                left,
                people,
                away,
                ..
            } => {
                let left = i64::try_from(left).unwrap_or(0).saturating_mul(1000);
                self.room.ends_at = now.saturating_add(left);
                self.comes_in(you, &people, &away, door)
            }
            FromServer::Wait => {
                self.room.phase = RoomPhase::Waiting;
                Vec::new()
            }
            FromServer::Unknock { call } => {
                self.calls.retain(|other| other.call != call);
                self.room.knocks.retain(|knock| knock.id != call);
                Vec::new()
            }
            FromServer::Joined { id, call } => self.joined(id, call),
            FromServer::Away { id } => {
                self.away.push(id);
                self.shows_away();
                self.cut(id)
            }
            FromServer::Back { id } => {
                self.away.retain(|other| *other != id);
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

    fn comes_in(&mut self, me: u8, people: &[u8], away: &[u8], door: Option<&Door>) -> Vec<Do> {
        self.room.phase = RoomPhase::In;
        self.room.me = me;
        // Those who wait are told again.
        self.calls.clear();
        self.room.knocks.clear();
        let mut to_do = Vec::new();
        if let Some(door) = door {
            let door = door.text().to_owned();
            to_do.push(Do::Ask(ToServer::Open { door }));
        }
        let gone: Vec<_> = self.room.people.iter().map(|person| person.id).collect();
        for id in gone.into_iter().filter(|id| !people.contains(id)) {
            self.forget(id);
        }
        if self.person(me).is_none() {
            let mine = person(me, &self.mine);
            self.room.people.push(mine);
        }
        self.away = away.iter().copied().filter(|id| *id != me).collect();
        self.shows_away();
        if self.is_host() {
            // It can be another room with the same name, if the server started again.
            to_do.push(self.names_singer());
        }
        to_do.extend(self.catch_up(ALL));
        to_do
    }

    fn shows_away(&mut self) {
        for person in &mut self.room.people {
            person.away = self.away.contains(&person.id);
        }
    }

    /// The connection was lost, and it is being looked for. Whoever was singing has to start again.
    pub fn lost(&mut self) -> Vec<Do> {
        self.room.phase = RoomPhase::Lost;
        self.calls.clear();
        self.room.knocks.clear();
        self.go = None;
        if self.is_host() {
            self.renew(HOST);
        }
        vec![Do::Hush]
    }

    /// There is no more room. With the daily limit, `until` is when it starts again.
    pub fn out(&mut self, why: RoomOut, until: Option<i64>) -> Vec<Do> {
        self.room.phase = RoomPhase::Out { why, until };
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
            to_do.push(Do::Tell(to, self.table()));
        } else if let Some((turn, points)) = self.done.filter(|_| to == HOST || to == ALL) {
            to_do.push(Do::Say(HOST, Said::Sung { turn, points }));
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
            Said::Card(card) if self.is_host() => {
                let card = trust::card(&card);
                let Some(person) = self.person(from) else {
                    return Vec::new();
                };
                (person.name, person.character) = (card.name, card.character);
                vec![Do::Tell(ALL, self.people())]
            }
            Said::Copy {
                song,
                state,
                progress,
            } => {
                let now = self.song.as_ref().map(|song| song.number);
                if let Some(person) = self.person(from).filter(|_| now == Some(song)) {
                    person.copy = copy_of(state, progress);
                }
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
            Order::Turns { turns, difficulty } => self.takes_table(turns, difficulty),
            Order::Other => Vec::new(),
        }
    }

    /// Whether the voice goes out with the points.
    pub fn mute(&mut self, muted: bool) {
        self.room.muted = muted;
    }
}

#[cfg(test)]
mod tests;
