//! Who sings and when, and what each one did.

use super::{wrong, Do, State};
use crate::karaoke::share::Beat;
use crate::model::{CmdResult, RoomCopy, RoomTurn, RoomTurnState, SingDifficulty, SingScore};
use crate::rooms::beat::Go;
use crate::rooms::say::{Order, Points, Said, Turn, TurnState};
use crate::rooms::trust;
use crate::rooms::wire::{ToServer, ALL, HOST};

/// The most turns that fit in what is told of them.
const TURNS_MAX: usize = 32;

fn is_over(turn: &RoomTurn) -> bool {
    matches!(turn.state, RoomTurnState::Done | RoomTurnState::Left)
}

fn score(points: Points) -> SingScore {
    SingScore {
        points: points.points,
        hits: points.hits,
        last: None,
        best: points.best,
        record: false,
    }
}

/// How something that was sung here ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// The song got to its end.
    Sung(Points),
    /// Whoever sang left it.
    Left,
    /// Something failed. They can sing it again.
    Failed,
}

impl State {
    /// The first turn that is not over: the one that is sung.
    fn current(&self) -> Option<&RoomTurn> {
        self.room.turns.iter().find(|turn| !is_over(turn))
    }

    fn turn(&mut self, turn: u32) -> Option<&mut RoomTurn> {
        self.room.turns.iter_mut().find(|other| other.turn == turn)
    }

    /// Nothing of what somebody sings goes on, if they do.
    pub(super) fn hushes(&mut self, id: u8) -> Vec<Do> {
        let theirs = self.current().is_some_and(|turn| turn.who == id);
        let go = self.go.take_if(|_| theirs);
        go.map(|_| Do::Hush).into_iter().collect()
    }

    fn lines(&self) -> usize {
        let sheet = self.song.as_ref().and_then(|song| song.sheet.as_ref());
        sheet.map_or(0, |sheet| sheet.lines.len())
    }

    // ───────────── The table ─────────────

    /// The table as it is told.
    pub(super) fn table(&self) -> Order {
        let turns = self.room.turns.iter().map(|turn| Turn {
            turn: turn.turn,
            who: turn.who,
            state: match turn.state {
                RoomTurnState::Next => TurnState::Next,
                RoomTurnState::Singing => TurnState::Singing,
                RoomTurnState::Done => TurnState::Done,
                RoomTurnState::Left => TurnState::Left,
            },
            points: turn.score.as_ref().map(|score| Points {
                points: score.points,
                hits: score.hits,
                best: score.best,
            }),
        });
        Order::Turns {
            turns: turns.collect(),
            difficulty: self.room.difficulty,
        }
    }

    /// Tells the server whose voice goes through.
    pub(super) fn names_singer(&mut self) -> Do {
        self.singer = self.current().map(|turn| turn.who);
        Do::Ask(ToServer::Singer { id: self.singer })
    }

    /// Who sings goes before the table: whoever sees their turn in it can already be heard.
    pub(super) fn tells_table(&mut self) -> Vec<Do> {
        let table = Do::Tell(ALL, self.table());
        if self.current().map(|turn| turn.who) == self.singer {
            return vec![table];
        }
        vec![self.names_singer(), table]
    }

    /// The host says who sings from here on. What was already sung stays, unless it was with another
    /// difficulty: those points are not worth the same.
    pub fn arrange(&mut self, who: &[u8], difficulty: SingDifficulty) -> CmdResult<Vec<Do>> {
        self.commands()?;
        if self.song.is_none() {
            return Err(wrong("there is no song to sing"));
        }
        if who.iter().any(|id| self.person(*id).is_none()) {
            return Err(wrong("they are not in the room"));
        }
        let again = difficulty != self.room.difficulty;
        let stays = |turn: &&RoomTurn| !again && turn.state != RoomTurnState::Next;
        let mut turns: Vec<_> = self.room.turns.iter().filter(stays).cloned().collect();
        if turns.len() + who.len() > TURNS_MAX {
            return Err(wrong("there are too many turns"));
        }
        for id in who {
            self.turns = self.turns.saturating_add(1);
            let name = self.person(*id).map(|person| person.name.clone());
            turns.push(RoomTurn {
                turn: self.turns,
                who: *id,
                name: name.unwrap_or_default(),
                state: RoomTurnState::Next,
                score: None,
            });
        }
        (self.room.turns, self.room.difficulty) = (turns, difficulty);
        let mut to_do: Vec<_> = self.loses_turn().into_iter().collect();
        to_do.extend(self.tells_table());
        Ok(to_do)
    }

    /// The table of the host, for a guest.
    pub(super) fn takes_table(&mut self, turns: Vec<Turn>, difficulty: SingDifficulty) -> Vec<Do> {
        let lines = self.lines();
        let mut taken: Vec<RoomTurn> = Vec::new();
        for turn in turns.into_iter().take(TURNS_MAX) {
            let person = self.room.people.iter().find(|p| p.id == turn.who);
            // Whoever left is only in the table that there was.
            let before = self.room.turns.iter().find(|t| t.who == turn.who);
            let name = person.map(|person| &person.name);
            let name = name.or(before.map(|turn| &turn.name));
            let state = match turn.state {
                TurnState::Next => RoomTurnState::Next,
                TurnState::Singing => RoomTurnState::Singing,
                TurnState::Done => RoomTurnState::Done,
                TurnState::Left => RoomTurnState::Left,
            };
            let points = turn.points.and_then(|points| trust::points(points, lines));
            taken.push(RoomTurn {
                turn: turn.turn,
                who: turn.who,
                name: name.cloned().unwrap_or_default(),
                state,
                score: points.map(score),
            });
        }
        (self.room.turns, self.room.difficulty) = (taken, difficulty);
        let done = self.done.map(|(turn, _)| turn);
        let known = done.and_then(|done| self.turn(done));
        if known.is_none_or(|turn| is_over(turn)) {
            self.done = None;
        }
        self.loses_turn().into_iter().collect()
    }

    /// What was being sung is no longer in the table, or somebody left it. One that is done goes on:
    /// here its end can still be on its way.
    fn loses_turn(&mut self) -> Option<Do> {
        let go = self.go?;
        let turn = self.turn(go.turn).map(|turn| turn.state);
        if turn.is_some_and(|state| state != RoomTurnState::Left) {
            return None;
        }
        self.go = None;
        Some(Do::Hush)
    }

    /// What somebody who is gone had to sing. Theirs that is done stays.
    pub(super) fn leaves(&mut self, id: u8) {
        for turn in &mut self.room.turns {
            if turn.who == id && !is_over(turn) {
                turn.state = RoomTurnState::Left;
            }
        }
    }

    /// Whoever sings has to start again, if they had started: with another number, so that nothing
    /// that is still on its way counts. Returns whether they had.
    pub(super) fn renew(&mut self, id: u8) -> bool {
        let number = self.turns.saturating_add(1);
        let turn = self.room.turns.iter_mut().find(|turn| !is_over(turn));
        let singing = |turn: &&mut RoomTurn| turn.who == id && turn.state == RoomTurnState::Singing;
        let Some(turn) = turn.filter(singing) else {
            return false;
        };
        self.again = Some((turn.turn, number));
        (turn.turn, turn.state) = (number, RoomTurnState::Next);
        self.turns = number;
        true
    }

    // ───────────── A turn ─────────────

    /// A turn of whoever is here begins, or begins again from the start.
    pub fn begin(&mut self) -> CmdResult<(Go, Vec<Do>)> {
        if !self.is_in() {
            return Err(wrong("there is no connection with the room"));
        }
        let me = self.room.me;
        let ready = self.person(me).is_some_and(|p| p.copy == RoomCopy::Ready);
        let turn = self.current().filter(|turn| turn.who == me);
        let turn = turn.filter(|_| ready).map(|turn| turn.turn);
        let turn = turn.ok_or_else(|| wrong("it is not their turn"))?;
        self.times = self.times.wrapping_add(1);
        let time = self.times;
        let go = Go { turn, time };
        self.go = Some(go);
        Ok((go, self.starts(turn)))
    }

    /// For the host, a turn is being sung.
    fn starts(&mut self, turn: u32) -> Vec<Do> {
        let host = self.is_host();
        let turn = self.turn(turn);
        match turn.filter(|turn| host && turn.state == RoomTurnState::Next) {
            Some(turn) => {
                turn.state = RoomTurnState::Singing;
                self.tells_table()
            }
            None => Vec::new(),
        }
    }

    /// Whether that is still what is being sung here.
    pub fn is_now(&self, go: Go) -> bool {
        self.go == Some(go)
    }

    /// What was being sung here is over.
    pub fn ends(&mut self, go: Go, how: Ended) -> Vec<Do> {
        if !self.is_now(go) {
            return Vec::new();
        }
        self.go = None;
        let (turn, me) = (go.turn, self.room.me);
        match (how, self.is_host()) {
            (Ended::Sung(points), true) => self.sang(me, turn, points),
            (Ended::Left, true) => self.stops(me, turn, false),
            (Ended::Failed, true) => self.stops(me, turn, true),
            (Ended::Sung(points), false) => {
                self.done = Some((turn, points));
                vec![Do::Say(HOST, Said::Sung { turn, points })]
            }
            (Ended::Left | Ended::Failed, false) => {
                let again = how == Ended::Failed;
                vec![Do::Say(HOST, Said::Stopped { turn, again })]
            }
        }
    }

    /// For the host: somebody sang their turn to the end. It counts if it is theirs, it is the one
    /// that is sung and nobody could tell that it is not true.
    pub(super) fn sang(&mut self, from: u8, turn: u32, points: Points) -> Vec<Do> {
        let Some(points) = trust::points(points, self.lines()) else {
            return Vec::new();
        };
        // They finished it right before the connection was lost, and nobody had heard of it.
        let turn = match self.again {
            Some((before, now)) if before == turn => now,
            _ => turn,
        };
        self.closes(from, turn, |turn| {
            (turn.state, turn.score) = (RoomTurnState::Done, Some(score(points)));
        })
    }

    pub(super) fn stops(&mut self, from: u8, turn: u32, again: bool) -> Vec<Do> {
        if again {
            let theirs = self
                .current()
                .is_some_and(|t| t.turn == turn && t.who == from);
            return if theirs && self.renew(from) {
                self.tells_table()
            } else {
                Vec::new()
            };
        }
        self.closes(from, turn, |turn| turn.state = RoomTurnState::Left)
    }

    fn closes(&mut self, from: u8, turn: u32, how: impl FnOnce(&mut RoomTurn)) -> Vec<Do> {
        let current = self.room.turns.iter_mut().find(|turn| !is_over(turn));
        let Some(current) = current.filter(|now| now.turn == turn && now.who == from) else {
            return Vec::new();
        };
        how(current);
        self.tells_table()
    }

    /// A tenth of a second of who sings somewhere else.
    pub fn beat(&mut self, from: u8, go: Go, beat: Beat) -> Vec<Do> {
        let theirs = self.current();
        let theirs = theirs.is_some_and(|turn| turn.who == from && turn.turn == go.turn);
        let ms = self.song.as_ref().map_or(0, |song| song.chosen.ms);
        if from == self.room.me || !theirs || !trust::is_beat(&beat, ms, self.lines()) {
            return Vec::new();
        }
        self.go = Some(go);
        let mut to_do = self.starts(go.turn);
        to_do.push(Do::Hear(go, beat));
        to_do
    }
}
