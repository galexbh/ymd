//! Who is in the room and who is at its door.

use super::{gone, turns, wrong, Do, State};
use crate::model::{CmdResult, CommandError, ErrorCode, RoomCopy, RoomKnock, RoomPerson, RoomTurn};
use crate::rooms::invite::Door;
use crate::rooms::say::{Card, Order, Person, Said};
use crate::rooms::trust;
use crate::rooms::wire::{ToServer, ALL, HOST};

/// The most people there are in a room.
const PEOPLE_MAX: usize = 8;
/// The most people that call at once: a server that tells of more has made them up.
const CALLS_MAX: usize = 4;

/// What somebody is at the door, until they are let in.
pub(super) struct Call {
    pub call: u32,
    pub card: Card,
}

/// What somebody said of themselves. It can come before whoever is here knows of them, or of the
/// song: that comes from the host, and this does not.
#[derive(Default)]
pub(super) struct Told {
    pub listens: bool,
    pub muted: bool,
    /// Of which song, and how it is.
    pub copy: Option<(u32, RoomCopy)>,
}

pub(super) fn person(id: u8, card: &Card, copy: RoomCopy) -> RoomPerson {
    RoomPerson {
        id: id.into(),
        name: card.name.clone(),
        character: card.character.clone(),
        away_until: None,
        listens: false,
        muted: false,
        copy,
    }
}

/// Puts out somebody who is in the server and the host does not know: they were put out, or let in,
/// right when the connection was lost, and the other end never heard of it. With the invitation that
/// there is now they can call again.
pub(super) fn turns_away(id: u8, door: &Door) -> Do {
    let door = door.text().to_owned();
    Do::Ask(ToServer::PutOut { id, door })
}

impl State {
    /// How the copy that somebody has of the song is, as far as it is known. Who was at the door again
    /// does not know yet whether the song is still the one that they had.
    pub(super) fn copy_of(&self, id: u8) -> RoomCopy {
        let Some((song, ..)) = self.song() else {
            return RoomCopy::Missing;
        };
        let told = self.told.get(&id).and_then(|told| told.copy);
        let told = told.filter(|(number, _)| *number == song);
        told.map_or(RoomCopy::Checking, |(_, copy)| copy)
    }

    pub(super) fn people(&self) -> Order {
        let people = self.room.people.iter().filter_map(|person| {
            Some(Person {
                id: u8::try_from(person.id).ok()?,
                name: person.name.clone(),
                character: person.character.clone(),
            })
        });
        Order::People {
            people: people.collect(),
        }
    }

    /// Somebody is at the door, with their card if it opened with the key of the room.
    pub fn knock(&mut self, call: u32, card: Option<Card>) -> Vec<Do> {
        let Some(card) = card.filter(|_| self.is_host()) else {
            return vec![Do::Ask(ToServer::Refuse { call })];
        };
        let card = trust::card(&card);
        self.room.knocks.retain(|knock| knock.call != call);
        self.calls.retain(|other| other.call != call);
        if self.calls.len() >= CALLS_MAX {
            return vec![Do::Ask(ToServer::Refuse { call })];
        }
        self.room.knocks.push(RoomKnock {
            call,
            name: card.name.clone(),
            character: card.character.clone(),
        });
        self.calls.push(Call { call, card });
        Vec::new()
    }

    /// Only the host gives orders, and only while there is a connection to do it.
    pub(super) fn commands(&self) -> CmdResult<()> {
        if !self.is_host() {
            return Err(wrong("only who opened the room can do that"));
        }
        if !self.is_in() {
            let why = "there is no connection with the room";
            return Err(CommandError::new(ErrorCode::RoomUnreachable, why));
        }
        Ok(())
    }

    /// Answers whoever is at the door. They may have left already.
    pub fn answer(&mut self, call: u32, comes_in: bool) -> CmdResult<Vec<Do>> {
        self.commands()?;
        if !self.room.knocks.iter().any(|knock| knock.call == call) {
            return Ok(Vec::new());
        }
        self.room.knocks.retain(|knock| knock.call != call);
        let order = if comes_in {
            ToServer::Admit { call }
        } else {
            self.calls.retain(|other| other.call != call);
            ToServer::Refuse { call }
        };
        Ok(vec![Do::Ask(order)])
    }

    /// Puts somebody out. `door` and `invitation` are the new ones: theirs is no longer good.
    pub fn put_out(&mut self, id: u16, door: &Door, invitation: String) -> CmdResult<Vec<Do>> {
        self.commands()?;
        if id == u16::from(HOST) || self.person(id).is_none() {
            return Err(wrong("they are not in the room"));
        }
        let Ok(id) = u8::try_from(id) else {
            // The server does not have them: it is enough with another door, and nobody waits for them.
            let mut to_do = self.renew_invitation(door, invitation)?;
            self.leaves(id);
            to_do.extend(self.leaves_table());
            return Ok(to_do);
        };
        self.room.invitation = Some(invitation);
        let mut to_do = vec![turns_away(id, door)];
        to_do.extend(self.left(id));
        Ok(to_do)
    }

    /// There is another invitation, and nobody is put out: `door` and `invitation` are the new ones. Who
    /// waits at the door with the old one is left out by the server, which says so.
    pub fn renew_invitation(&mut self, door: &Door, invitation: String) -> CmdResult<Vec<Do>> {
        self.commands()?;
        self.room.invitation = Some(invitation);
        let door = door.text().to_owned();
        Ok(vec![Do::Ask(ToServer::Open { door })])
    }

    pub(super) fn joined(&mut self, id: u8, call: u32, door: Option<&Door>) -> Vec<Do> {
        self.room.knocks.retain(|knock| knock.call != call);
        if !self.is_host() {
            // The host says who they are.
            return self.catch_up(id);
        }
        let place = self.calls.iter().position(|other| other.call == call);
        let Some(Call { card, .. }) = place.map(|place| self.calls.swap_remove(place)) else {
            return door.map(|door| turns_away(id, door)).into_iter().collect();
        };
        self.forget(id);
        let copy = self.copy_of(id);
        self.room.people.push(person(id, &card, copy));
        let mut to_do = vec![Do::Tell(ALL, self.people())];
        if self.knows_again(id, &card) {
            to_do.extend(self.tells_table());
        }
        to_do.extend(self.catch_up(id));
        to_do
    }

    pub(super) fn left(&mut self, id: u8) -> Vec<Do> {
        if self.person(id).is_none() {
            return Vec::new();
        }
        let mut to_do = self.hushes(id);
        self.forget(id);
        if self.is_host() {
            to_do.push(Do::Tell(ALL, self.people()));
            to_do.extend(self.tells_table());
        }
        to_do
    }

    /// Whoever is here has another name or another character.
    pub fn rename(&mut self, card: &Card) -> Vec<Do> {
        self.mine = trust::card(card);
        let me = self.room.me;
        if self.person(me).is_none() {
            // Everybody is told once they are in.
            return Vec::new();
        }
        let card = self.mine.clone();
        self.names(me, &card);
        if self.is_host() {
            return vec![Do::Tell(ALL, self.people())];
        }
        vec![Do::Say(HOST, Said::Card(card))]
    }

    /// Somebody says who they are to the host. If it is what they were, there is nothing to tell.
    pub(super) fn meets_again(&mut self, id: u8, card: &Card) -> Vec<Do> {
        let same = |person: &mut RoomPerson| {
            person.name == card.name && person.character == card.character
        };
        if self.person(id).is_none_or(same) {
            return Vec::new();
        }
        self.names(id, card);
        vec![Do::Tell(ALL, self.people())]
    }

    pub(super) fn names(&mut self, id: u8, card: &Card) {
        if let Some(person) = self.person(id) {
            (person.name, person.character) = (card.name.clone(), card.character.clone());
        }
        self.changes_turns(|turns| {
            for turn in turns.iter_mut().filter(|turn| turns::is_of(turn, id)) {
                turn.name.clone_from(&card.name);
                turn.character.clone_from(&card.character);
            }
        });
    }

    /// Whether whoever is here only wants to listen.
    pub fn listen(&mut self, listens: bool) -> Vec<Do> {
        self.listens = Some(listens);
        let me = self.room.me;
        let mut to_do = self.listens(me, listens);
        to_do.push(Do::Say(ALL, Said::Listens { listens }));
        to_do
    }

    /// Whoever only listens is in no plan, and leaves the turns they had.
    pub(super) fn listens(&mut self, id: u8, listens: bool) -> Vec<Do> {
        self.told.entry(id).or_default().listens = listens;
        let Some(person) = self.person(id) else {
            return Vec::new();
        };
        person.listens = listens;
        let has = |turn: &RoomTurn| turns::is_of(turn, id) && !turns::is_over(turn);
        if !listens || !self.is_host() || !self.room.turns.iter().any(has) {
            return Vec::new();
        }
        let mut to_do = self.hushes(id);
        self.leaves(id);
        to_do.extend(self.tells_table());
        to_do
    }

    /// Whether somebody wants to be heard when they sing.
    pub(super) fn mutes(&mut self, id: u8, muted: bool) {
        self.told.entry(id).or_default().muted = muted;
        if let Some(person) = self.person(id) {
            person.muted = muted;
        }
    }

    /// Takes somebody out of the people, and what they had to sing. What they did stays.
    pub(super) fn forget(&mut self, id: u8) {
        self.told.remove(&id);
        self.room.people.retain(|person| person.id != u16::from(id));
        self.leaves(id);
        self.keeps_turns(id);
    }

    /// Somebody lost the connection: if they were singing, they go on once they are back.
    pub(super) fn cut(&mut self, id: u8) -> Vec<Do> {
        let mut to_do = self.hushes(id);
        if self.rests(id) && self.is_host() {
            to_do.extend(self.tells_table());
        }
        to_do
    }

    pub(super) fn meets(&mut self, people: &[Person]) {
        let mut met: Vec<RoomPerson> = Vec::new();
        for other in people.iter().take(PEOPLE_MAX).map(trust::person) {
            if met.iter().any(|person| person.id == u16::from(other.id)) {
                continue;
            }
            let told = self.told.get(&other.id);
            let (listens, muted) = told.map_or((false, false), |told| (told.listens, told.muted));
            let copy = self.copy_of(other.id);
            met.push(RoomPerson {
                id: other.id.into(),
                name: other.name,
                character: other.character,
                away_until: self.away_until(other.id),
                listens,
                muted,
                copy,
            });
        }
        self.changes_turns(|turns| {
            for turn in turns {
                // Whoever left keeps the name and the character that they had.
                if let Some(person) = met.iter().find(|person| turns::is_of(turn, person.id)) {
                    turn.name.clone_from(&person.name);
                    turn.character.clone_from(&person.character);
                }
            }
        });
        // Of those who the server lost, the host says it with the table.
        let people = std::mem::replace(&mut self.room.people, met).into_iter();
        let lost = people.filter(|person| !gone::is_known(person));
        self.room.people.extend(lost);
    }
}
