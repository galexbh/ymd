//! The turns of those who waited for theirs when the server lost the room.
//!
//! To the server they are somebody else when they come back, so the host is who knows them, and only by
//! what is seen at the door: their name and their character. Nobody sings twice because of that. What is
//! given back is a turn that nobody had begun and whose time did not go by, and it is given once.

use super::turns::{is_of, is_over};
use super::State;
use crate::model::{RoomTurn, RoomTurnState};
use crate::rooms::say::Card;

impl State {
    /// The server lost the room, and these are no longer in it. What each of them still had to sing after
    /// the turn of now can be theirs again: nobody began it.
    pub(super) fn owes(&mut self, who: &[u8]) {
        let Some((place, _)) = self.current_place() else {
            return;
        };
        let after = self.room.turns.iter().skip(place + 1);
        let after: Vec<_> = after.filter(|turn| !is_over(turn)).collect();
        for id in who {
            let theirs = after.iter().filter(|turn| is_of(turn, *id));
            let theirs: Vec<_> = theirs.map(|turn| turn.turn).collect();
            if !theirs.is_empty() {
                self.owed.push(theirs);
            }
        }
    }

    /// Somebody came in with the name and the character of who had turns when the server lost the room:
    /// those whose time did not go by are theirs. Returns whether there were any.
    pub(super) fn gives_back(&mut self, id: u8, card: &Card) -> bool {
        let Some(now) = self.current_place().map(|(place, _)| place) else {
            return false;
        };
        let is_like = |turn: &RoomTurn| turn.name == card.name && turn.character == card.character;
        let is_theirs = |owed: &Vec<u32>| {
            let mut owed = owed.iter().filter_map(|turn| self.turn(*turn));
            owed.any(is_like)
        };
        let Some(place) = self.owed.iter().position(is_theirs) else {
            return false;
        };
        let owed = self.owed.remove(place);
        self.changes_turns(|turns| {
            let mut any = false;
            let after = turns.iter_mut().skip(now + 1);
            for turn in after.filter(|turn| owed.contains(&turn.turn)) {
                (turn.who, turn.state) = (id.into(), RoomTurnState::Next);
                any = true;
            }
            any
        })
    }
}
