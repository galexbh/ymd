//! Who is in the room and who is at its door.

use super::{wrong, Do, State};
use crate::model::{CmdResult, CommandError, ErrorCode, RoomCopy, RoomKnock, RoomPerson};
use crate::rooms::invite::Door;
use crate::rooms::say::{Card, Order, Person};
use crate::rooms::trust;
use crate::rooms::wire::{ToServer, ALL, HOST};

/// The most people there are in a room.
const PEOPLE_MAX: usize = 8;

/// What somebody is at the door, until they are let in.
pub(super) struct Call {
    pub call: u32,
    pub card: Card,
}

pub(super) fn person(id: u8, card: &Card) -> RoomPerson {
    RoomPerson {
        id,
        name: card.name.clone(),
        character: card.character.clone(),
        away: false,
        copy: RoomCopy::Missing,
    }
}

impl State {
    pub(super) fn people(&self) -> Order {
        let people = self.room.people.iter().map(|person| Person {
            id: person.id,
            name: person.name.clone(),
            character: person.character.clone(),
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
        self.room.knocks.retain(|knock| knock.id != call);
        self.calls.retain(|other| other.call != call);
        self.room.knocks.push(RoomKnock {
            id: call,
            name: card.name.clone(),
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
        if !self.room.knocks.iter().any(|knock| knock.id == call) {
            return Ok(Vec::new());
        }
        self.room.knocks.retain(|knock| knock.id != call);
        let order = if comes_in {
            ToServer::Admit { call }
        } else {
            self.calls.retain(|other| other.call != call);
            ToServer::Refuse { call }
        };
        Ok(vec![Do::Ask(order)])
    }

    /// Puts somebody out. `door` and `invitation` are the new ones: theirs is no longer good.
    pub fn put_out(&mut self, id: u8, door: &Door, invitation: String) -> CmdResult<Vec<Do>> {
        self.commands()?;
        if id == HOST || self.person(id).is_none() {
            return Err(wrong("they are not in the room"));
        }
        self.room.invitation = Some(invitation);
        let door = door.text().to_owned();
        let mut to_do = vec![Do::Ask(ToServer::PutOut { id, door })];
        to_do.extend(self.left(id));
        Ok(to_do)
    }

    pub(super) fn joined(&mut self, id: u8, call: u32) -> Vec<Do> {
        self.room.knocks.retain(|knock| knock.id != call);
        if !self.is_host() {
            // The host says who they are.
            return self.catch_up(id);
        }
        let place = self.calls.iter().position(|other| other.call == call);
        let Some(Call { card, .. }) = place.map(|place| self.calls.swap_remove(place)) else {
            return Vec::new();
        };
        self.forget(id);
        self.room.people.push(person(id, &card));
        let mut to_do = vec![Do::Tell(ALL, self.people())];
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

    /// Takes somebody out of the people, and what they had to sing.
    pub(super) fn forget(&mut self, id: u8) {
        self.room.people.retain(|person| person.id != id);
        self.leaves(id);
    }

    /// Somebody lost the connection: if they were singing, they start again.
    pub(super) fn cut(&mut self, id: u8) -> Vec<Do> {
        let mut to_do = self.hushes(id);
        if self.is_host() && self.renew(id) {
            to_do.extend(self.tells_table());
        }
        to_do
    }

    pub(super) fn meets(&mut self, people: &[Person]) {
        let mut met: Vec<RoomPerson> = Vec::new();
        for other in people.iter().take(PEOPLE_MAX).map(trust::person) {
            if met.iter().any(|person| person.id == other.id) {
                continue;
            }
            let known = self.room.people.iter().find(|person| person.id == other.id);
            let copy = known.map_or(RoomCopy::Missing, |person| person.copy);
            met.push(RoomPerson {
                id: other.id,
                name: other.name,
                character: other.character,
                away: self.away.contains(&other.id),
                copy,
            });
        }
        self.room.people = met;
    }
}
