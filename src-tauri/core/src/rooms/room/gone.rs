//! Whoever is no longer in the room, and has something in its table.
//!
//! - The number they had can be of somebody else: when the server loses the room, it gives them again from
//!   the first one. So what they did goes to a number that nobody in a room can have, and that is never
//!   used again.
//! - Whoever comes in later did not know them, so the host says who they were, right before the table. It
//!   is another message because the longest table and the longest names do not fit in one.

use super::turns::is_of;
use super::{Do, State};
use crate::model::RoomTurn;
use crate::rooms::say::{Gone, Order};
use crate::rooms::trust;

/// The first number of those who are not in the room. Of those who are, it is a byte.
pub(super) const FIRST: u16 = 256;
/// The most that are told: so many fit in a message with the longest names. In a room there are 7 besides
/// the host, and only a server that loses it again and again while they sing could leave more.
pub(super) const GONE_MAX: usize = 15;

impl State {
    /// For the host, who gives the numbers: somebody left, and what they did is no longer of the one that
    /// they had.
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

    /// The table, for somebody or for everybody, after those in it who are no longer here.
    pub(super) fn tells_turns(&self, to: u8) -> Vec<Do> {
        let mut gone: Vec<Gone> = Vec::new();
        for turn in self.room.turns.iter().filter(|turn| turn.who >= FIRST) {
            if gone.len() < GONE_MAX && gone.iter().all(|one| one.id != turn.who) {
                gone.push(Gone {
                    id: turn.who,
                    name: turn.name.clone(),
                    character: turn.character.clone(),
                });
            }
        }
        let table = Do::Tell(to, self.table());
        if gone.is_empty() {
            return vec![table];
        }
        vec![Do::Tell(to, Order::Gone { gone }), table]
    }

    /// The host says who they were. Whoever is here is only what their own card says.
    pub(super) fn takes_gone(&mut self, gone: &[Gone]) {
        let gone = gone.iter().filter(|one| one.id >= FIRST);
        self.gone = gone.take(GONE_MAX).map(trust::gone).collect();
    }

    /// Who sings if they begin again. Whoever left and came back has another number, so the host knows
    /// them as at the door: by their name and their character.
    pub(super) fn who_again(&self) -> Vec<u8> {
        let turns = &self.room.turns;
        let people = self.room.people.iter();
        let new = people.filter(|person| !turns.iter().any(|turn| is_of(turn, person.id)));
        let mut new: Vec<_> = new.map(|person| (person, None)).collect();
        let who = turns.iter().filter_map(|turn: &RoomTurn| {
            if let Ok(id) = u8::try_from(turn.who) {
                return Some(id);
            }
            let (person, was) = new.iter_mut().find(|(person, was)| match was {
                Some(number) => *number == turn.who,
                None => person.name == turn.name && person.character == turn.character,
            })?;
            *was = Some(turn.who);
            Some(person.id)
        });
        who.collect()
    }
}
