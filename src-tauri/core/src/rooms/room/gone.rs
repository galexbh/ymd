//! Whoever the server no longer has in the room, and has something in its table.
//!
//! - The number they had can be of somebody else: when the server loses the room, it gives them again from
//!   the first one. So what they have in the table goes to a number that the server gives to nobody, and
//!   that is never used again.
//! - Whoever comes in later did not know them, so the host says who they were, right before the table. It
//!   is another message because the longest table and the longest names do not fit in one.
//! - When the server loses the room, who still has to sing is waited for as anybody who loses the
//!   connection. The server does not know it, so the host counts the time, and says it with the rest.
//! - To the server they are somebody else when they come back, so the host is who knows them, by what is
//!   seen at the door: their name and their character. Nobody sings twice because of that: it is the same
//!   turn, and there is one of each.

use super::turns::{is_of, is_over};
use super::{waits_until, Do, State};
use crate::model::{RoomCopy, RoomPerson, RoomTurn};
use crate::rooms::say::{Card, Gone, Order};
use crate::rooms::trust;

/// The first number of those who the server does not have. Of the others, it is a byte.
pub(super) const FIRST: u16 = 256;
/// The most that are told: so many fit in a message with the longest names. In a room there are 7 besides
/// the host, and only a server that loses it again and again while they sing could leave more.
pub(super) const GONE_MAX: usize = 14;

/// Whether the server has them in the room, with or without a connection.
pub(super) fn is_known(person: &RoomPerson) -> bool {
    person.id < FIRST
}

/// Whether somebody still has something to sing.
fn sings(id: u16, turns: &[RoomTurn]) -> bool {
    turns.iter().any(|turn| is_of(turn, id) && !is_over(turn))
}

/// Those who the server lost are only there for what they still have to sing.
pub(super) fn waits_for_singers(people: &mut Vec<RoomPerson>, turns: &[RoomTurn]) {
    people.retain(|person| is_known(person) || sings(person.id, turns));
}

impl State {
    // ───────────── For the host, who gives the numbers ─────────────

    /// Somebody left, and what they have in the table is no longer of the number that they had.
    pub(super) fn keeps_turns(&mut self, id: u8) {
        if !self.is_host() {
            return;
        }
        let number = self.next_gone;
        let any = self.changes_turns(|turns| {
            let mut any = false;
            for turn in turns.iter_mut().filter(|turn| is_of(turn, id)) {
                turn.who = number;
                any = true;
            }
            any
        });
        if any {
            self.next_gone = number.saturating_add(1);
        }
    }

    /// The server lost the room, and them with it. Whoever still has to sing is waited for. If they were
    /// singing it is from the start, because at the door nobody keeps what they did.
    pub(super) fn loses(&mut self, id: u8) {
        if !self.room.playing || !sings(id.into(), &self.room.turns) {
            self.forget(id);
            return;
        }
        let now = self.current().filter(|turn| is_of(turn, id));
        let now = now.map(|turn| turn.turn);
        let (number, until) = (self.next_gone, self.now.saturating_add(self.waits));
        self.told.remove(&id);
        if let Some(person) = self.person(id) {
            (person.id, person.away_until) = (number, Some(until));
        }
        self.keeps_turns(id);
        if let Some(turn) = now {
            self.starts_again(turn);
        }
    }

    /// Until when the next one of those is waited for.
    pub fn waits_until(&self) -> Option<i64> {
        let people = self.room.people.iter().filter(|_| self.is_host());
        let lost = people.filter(|person| !is_known(person));
        lost.filter_map(|person| person.away_until).min()
    }

    /// The time of some of them is over: the others go on without them.
    pub fn gives_up(&mut self) -> Vec<Do> {
        let now = self.now;
        if self.waits_until().is_none_or(|until| until > now) {
            return Vec::new();
        }
        let people = self.room.people.iter().filter(|one| !is_known(one));
        let late = people.filter(|one| one.away_until.is_some_and(|until| until <= now));
        let late: Vec<_> = late.map(|one| one.id).collect();
        for id in late {
            self.leaves(id);
        }
        self.leaves_table()
    }

    /// Somebody came in with the name and the character of who the server lost, or of who left: what those
    /// have in the table is theirs again. Returns whether there was any.
    pub(super) fn knows_again(&mut self, id: u8, card: &Card) -> bool {
        let is_like = |turn: &&RoomTurn| {
            turn.who >= FIRST && turn.name == card.name && turn.character == card.character
        };
        let turns = &self.room.turns;
        // If there are two, first who is waited for.
        let waited = turns.iter().filter(|turn| !is_over(turn)).find(is_like);
        let Some(number) = waited.or_else(|| turns.iter().find(is_like)) else {
            return false;
        };
        let number = number.who;
        self.changes_turns(|turns| {
            for turn in turns.iter_mut().filter(|turn| is_of(turn, number)) {
                turn.who = id.into();
            }
        });
        true
    }

    /// The table, for somebody or for everybody, after those in it who the server does not have.
    pub(super) fn tells_turns(&self, to: u8) -> Vec<Do> {
        let mut gone: Vec<Gone> = Vec::new();
        for turn in self.room.turns.iter().filter(|turn| turn.who >= FIRST) {
            if gone.len() < GONE_MAX && gone.iter().all(|one| one.id != turn.who) {
                gone.push(Gone {
                    id: turn.who,
                    name: turn.name.clone(),
                    character: turn.character.clone(),
                    left: self.left_to(turn.who),
                });
            }
        }
        let table = Do::Tell(to, self.table());
        if gone.is_empty() {
            return vec![table];
        }
        vec![Do::Tell(to, Order::Gone { gone }), table]
    }

    /// The seconds that somebody is still waited for, if they are.
    fn left_to(&self, id: u16) -> Option<i64> {
        let mut people = self.room.people.iter();
        let until = people.find(|person| person.id == id)?.away_until?;
        let left = until.saturating_sub(self.now).max(0);
        Some(left.saturating_add(999) / 1000)
    }

    // ───────────── For a guest ─────────────

    /// The host says who they are, and it is seen with the table that comes next.
    pub(super) fn takes_gone(&mut self, gone: &[Gone]) {
        let gone = gone.iter().filter(|one| one.id >= FIRST);
        let gone = gone.take(GONE_MAX).map(trust::gone);
        let now = self.now;
        let until = |one: &Gone| one.left.map(|left| waits_until(now, left));
        self.gone = gone.map(|one| (until(&one), one)).collect();
    }

    /// Those who are waited for, as the host said.
    pub(super) fn shows_lost(&mut self) {
        let known = std::mem::take(&mut self.room.people).into_iter();
        let mut people: Vec<_> = known.filter(is_known).collect();
        for (until, one) in &self.gone {
            if until.is_some() {
                people.push(RoomPerson {
                    id: one.id,
                    name: one.name.clone(),
                    character: one.character.clone(),
                    away_until: *until,
                    listens: false,
                    muted: false,
                    copy: RoomCopy::Checking,
                });
            }
        }
        self.room.people = people;
    }
}
