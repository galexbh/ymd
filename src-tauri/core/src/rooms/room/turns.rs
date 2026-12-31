//! Who sings and when, and what each one did.

use super::{gone, wrong, Do, State};
use crate::karaoke::share::Beat;
use crate::model::{
    CmdResult, RoomCharacter, RoomCopy, RoomTurn, RoomTurnState, SingDifficulty, SingScore,
};
use crate::rooms::beat::Go;
use crate::rooms::say::{Order, Points, Said, Turn, TurnState};
use crate::rooms::trust;
use crate::rooms::wire::{ToServer, ALL, HOST};

/// The most turns that fit in what is told of them.
pub(super) const TURNS_MAX: usize = 32;
/// The most times that somebody begins the same turn, also after losing the connection. Each one opens
/// the song in the computer of everybody.
const BEGINS_MAX: u8 = 10;

/// What was sung in a place of the table. Whoever has to start again gets another number for their turn
/// and keeps the place, so this counts all of it.
pub(super) struct Begun {
    place: usize,
    last: Go,
    times: u8,
    /// Whoever sings lost the connection. To go on is to begin once more: the song opens again in the
    /// computers of the others.
    cut: bool,
    /// Whoever is here closed it.
    closed: bool,
    /// The last that was heard of it.
    points: Option<Points>,
}

impl Begun {
    fn at(place: usize, last: Go) -> Self {
        Self {
            place,
            last,
            times: 1,
            cut: false,
            closed: false,
            points: None,
        }
    }

    /// Whether this is what is being sung now, or something newer that can still begin.
    fn goes_on(&mut self, go: Go) -> bool {
        let same = go == self.last;
        if same && !self.cut {
            return true;
        }
        let newer = same || go.turn != self.last.turn || go.time > self.last.time;
        let begins = newer && self.times < BEGINS_MAX;
        if begins {
            (self.last, self.times, self.cut) = (go, self.times + 1, false);
        }
        begins
    }
}

pub(super) fn is_over(turn: &RoomTurn) -> bool {
    matches!(turn.state, RoomTurnState::Done | RoomTurnState::Left)
}

/// Whether it is of who has that number.
pub(super) fn is_of(turn: &RoomTurn, id: impl Into<u16>) -> bool {
    turn.who == id.into()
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
    /// While they play, the first turn that is not over: the one that is sung.
    pub(super) fn current(&self) -> Option<&RoomTurn> {
        self.current_place().map(|(_, turn)| turn)
    }

    /// The same, with its place in the table.
    pub(super) fn current_place(&self) -> Option<(usize, &RoomTurn)> {
        let mut turns = self.room.turns.iter().enumerate();
        let first = turns.find(|(_, turn)| !is_over(turn));
        first.filter(|_| self.room.playing)
    }

    /// Whether what somebody sings in the turn of now is of use: the same as until now, or something
    /// newer, but not without end.
    fn goes_on(&mut self, go: Go) -> bool {
        let place = self.current_place().map(|(place, _)| place);
        let Some(place) = place else {
            return false;
        };
        match self.begun.as_mut().filter(|begun| begun.place == place) {
            Some(begun) => begun.goes_on(go),
            None => {
                self.begun = Some(Begun::at(place, go));
                true
            }
        }
    }

    /// Whoever is here closed what they heard: whoever sings does not open it again.
    pub fn closes_ears(&mut self, go: Go) {
        if let Some(begun) = self.begun.as_mut().filter(|begun| begun.last == go) {
            begun.closed = true;
        }
    }

    pub(super) fn turn(&self, turn: u32) -> Option<&RoomTurn> {
        self.room.turns.iter().find(|other| other.turn == turn)
    }

    /// Every change of the turns goes through here, whatever happened: they play until the last one is
    /// over, and there is no other place where that has to be remembered. The same with who is waited for
    /// only because they have to sing.
    pub(super) fn changes_turns<T>(&mut self, change: impl FnOnce(&mut Vec<RoomTurn>) -> T) -> T {
        let gives = change(&mut self.room.turns);
        self.room.playing &= self.room.turns.iter().any(|turn| !is_over(turn));
        gone::waits_for_singers(&mut self.room.people, &self.room.turns);
        gives
    }

    fn changes(&mut self, turn: u32, how: impl FnOnce(&mut RoomTurn)) {
        self.changes_turns(|turns| {
            if let Some(turn) = turns.iter_mut().find(|other| other.turn == turn) {
                how(turn);
            }
        });
    }

    /// Leaves out those of `which` that somebody still had to sing, and says whether there were any.
    fn leaves_out(&mut self, which: impl Fn(&RoomTurn) -> bool) -> bool {
        let playing = self.room.playing;
        self.changes_turns(|turns| {
            let mut any = false;
            let sings = |turn: &&mut RoomTurn| playing && !is_over(turn) && which(turn);
            for turn in turns.iter_mut().filter(sings) {
                (turn.state, turn.score) = (RoomTurnState::Left, None);
                any = true;
            }
            any
        })
    }

    /// Nothing of what somebody sings goes on, if they do.
    pub(super) fn hushes(&mut self, id: u8) -> Vec<Do> {
        let theirs = self.current().is_some_and(|turn| is_of(turn, id));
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
            playing: self.room.playing,
        }
    }

    /// The number of who sings.
    fn sings_now(&self) -> Option<u8> {
        let turn = self.current()?;
        u8::try_from(turn.who).ok()
    }

    /// Tells the server whose voice goes through.
    pub(super) fn names_singer(&mut self) -> Do {
        self.singer = self.sings_now();
        Do::Ask(ToServer::Singer { id: self.singer })
    }

    /// Who sings goes before the table: whoever sees their turn in it can already be heard.
    pub(super) fn tells_table(&mut self) -> Vec<Do> {
        let singer = (self.sings_now() != self.singer).then(|| self.names_singer());
        singer.into_iter().chain(self.tells_turns(ALL)).collect()
    }

    /// The host says who will sing, and in which order. Whoever only listens is left out.
    pub fn plan(&mut self, who: &[u8], difficulty: SingDifficulty) -> CmdResult<Vec<Do>> {
        self.commands()?;
        if self.current().is_some() {
            return Err(wrong("they are singing"));
        }
        if self.song.is_none() {
            return Err(wrong("there is no song to sing"));
        }
        if who.len() > TURNS_MAX {
            return Err(wrong("there are too many turns"));
        }
        if who.iter().any(|id| self.person(*id).is_none()) {
            return Err(wrong("they are not in the room"));
        }
        self.room.difficulty = difficulty;
        self.sets(who);
        Ok(self.tells_table())
    }

    /// Everybody in `who` has still to sing.
    fn sets(&mut self, who: &[u8]) {
        let mut set = Vec::new();
        for id in who {
            let person = self.person(*id).filter(|person| !person.listens);
            let who = person.map(|person| (person.name.clone(), person.character.clone()));
            let Some((name, character)) = who else {
                continue;
            };
            self.turns = self.turns.saturating_add(1);
            set.push(RoomTurn {
                turn: self.turns,
                who: (*id).into(),
                name,
                character,
                state: RoomTurnState::Next,
                score: None,
            });
        }
        self.changes_turns(|turns| *turns = set);
    }

    /// The host begins with what was planned, or again with the same people.
    pub fn start(&mut self) -> CmdResult<Vec<Do>> {
        self.commands()?;
        if self.current().is_some() {
            return Err(wrong("they are singing"));
        }
        // Whoever came back has their turns, and those of who did not are of nobody here.
        let who = self.room.turns.iter();
        let who: Vec<_> = who.filter_map(|turn| u8::try_from(turn.who).ok()).collect();
        let here = |id: &u8| {
            let mut people = self.room.people.iter();
            people.any(|p| p.id == u16::from(*id) && !p.listens)
        };
        if !who.iter().any(here) {
            return Err(wrong("there is nobody to sing"));
        }
        self.sets(&who);
        self.begun = None;
        self.room.playing = true;
        Ok(self.tells_table())
    }

    /// The host ends it before the last turn. What was sung stays.
    pub fn stop(&mut self) -> CmdResult<Vec<Do>> {
        self.commands()?;
        self.leaves_out(|_| true);
        Ok(self.leaves_table())
    }

    /// The host leaves out what somebody had to sing, or is singing.
    pub fn skip(&mut self, turn: u32) -> CmdResult<Vec<Do>> {
        self.commands()?;
        if !self.leaves_out(|other| other.turn == turn) {
            return Err(wrong("there is no such turn"));
        }
        Ok(self.leaves_table())
    }

    /// Tells the table, and leaves what was being sung if it is no longer there.
    pub(super) fn leaves_table(&mut self) -> Vec<Do> {
        let mut to_do: Vec<_> = self.loses_turn().into_iter().collect();
        to_do.extend(self.tells_table());
        to_do
    }

    /// Whoever has the turn gives it up, before they sing or while they do.
    pub fn pass(&mut self) -> CmdResult<Vec<Do>> {
        if !self.is_in() {
            return Err(wrong("there is no connection with the room"));
        }
        let me = self.room.me;
        let turn = self.current().filter(|turn| is_of(turn, me));
        let turn = turn.map(|turn| turn.turn);
        let turn = turn.ok_or_else(|| wrong("it is not their turn"))?;
        self.go = None;
        let mut to_do = vec![Do::Hush];
        if self.is_host() {
            to_do.extend(self.stops(me, turn, false));
        } else {
            let again = false;
            to_do.push(Do::Say(HOST, Said::Stopped { turn, again }));
        }
        Ok(to_do)
    }

    /// The name and the character of who has that number in the table.
    fn who_is(&self, number: u16) -> Option<(String, Option<RoomCharacter>)> {
        let mut people = self.room.people.iter();
        if let Some(one) = people.find(|one| one.id == number) {
            return Some((one.name.clone(), one.character.clone()));
        }
        if let Some((_, one)) = self.gone.iter().find(|(_, one)| one.id == number) {
            return Some((one.name.clone(), one.character.clone()));
        }
        // Whoever left just now, before the host says it, is only in the table that there was.
        let before = self.room.turns.iter().find(|turn| turn.who == number)?;
        Some((before.name.clone(), before.character.clone()))
    }

    /// The table of the host, for a guest.
    pub(super) fn takes_table(
        &mut self,
        turns: Vec<Turn>,
        difficulty: SingDifficulty,
        playing: bool,
    ) -> Vec<Do> {
        // Until the song is here, nobody knows how many it has.
        let known = self.song.as_ref().is_some_and(|song| song.sheet.is_some());
        let lines = if known { self.lines() } else { usize::MAX };
        let mut taken: Vec<RoomTurn> = Vec::new();
        for turn in turns.into_iter().take(TURNS_MAX) {
            let (name, character) = self.who_is(turn.who).unwrap_or_default();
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
                name,
                character,
                state,
                score: points.map(score),
            });
        }
        (self.room.difficulty, self.room.playing) = (difficulty, playing);
        self.shows_lost();
        self.changes_turns(|turns| *turns = taken);
        if !self.room.playing {
            self.begun = None;
        }
        let done = self.done.map(|(turn, _)| turn);
        let known = done.and_then(|done| self.turn(done));
        if known.is_none_or(is_over) {
            self.done = None;
        }
        self.loses_turn().into_iter().collect()
    }

    /// What was being sung is no longer in the table, somebody left it or it is done. Then what is
    /// left to hear of it goes on.
    fn loses_turn(&mut self) -> Option<Do> {
        let go = self.go?;
        let how = match self.turn(go.turn).map(|turn| turn.state) {
            Some(RoomTurnState::Next | RoomTurnState::Singing) => return None,
            Some(RoomTurnState::Done) => Do::Over(go),
            Some(RoomTurnState::Left) | None => Do::Hush,
        };
        self.go = None;
        Some(how)
    }

    /// The song came after the table: the best line of somebody is one of it.
    pub(super) fn fits_table(&mut self, lines: usize) {
        self.changes_turns(|turns| {
            for score in turns.iter_mut().filter_map(|turn| turn.score.as_mut()) {
                let is_line = |line: &u32| usize::try_from(*line).is_ok_and(|line| line < lines);
                score.best = score.best.filter(is_line);
            }
        });
    }

    /// Somebody will not sing what they still had to. What they did stays.
    pub(super) fn leaves(&mut self, id: impl Into<u16>) {
        let id = id.into();
        if self.room.playing {
            self.leaves_out(|turn| is_of(turn, id));
        } else {
            // It was only a plan.
            self.changes_turns(|turns| turns.retain(|turn| !is_of(turn, id) || is_over(turn)));
        }
    }

    /// Whoever sings lost the connection, if they had started: they go on where they were, once they are
    /// back. It is still the same turn, with its number, so what comes of it then is of use. Returns
    /// whether they had started.
    pub(super) fn rests(&mut self, id: u8) -> bool {
        let theirs = self.current().filter(|turn| is_of(turn, id));
        let Some((turn, state)) = theirs.map(|turn| (turn.turn, turn.state)) else {
            return false;
        };
        if let Some(begun) = self.begun.as_mut() {
            begun.cut = true;
        }
        let singing = state == RoomTurnState::Singing;
        if singing {
            // Whoever comes in meanwhile did not hear them.
            let had = self.begun.as_ref().and_then(|begun| begun.points);
            self.changes(turn, |turn| {
                (turn.state, turn.score) = (RoomTurnState::Next, had.map(score));
            });
        }
        singing
    }

    /// Whoever sings has to start again, if they had started: with another number, so that nothing
    /// that is still on its way counts. Returns whether they had.
    pub(super) fn renew(&mut self, id: u8) -> bool {
        let singing = |turn: &&RoomTurn| is_of(turn, id) && turn.state == RoomTurnState::Singing;
        let Some(before) = self.current().filter(singing).map(|turn| turn.turn) else {
            return false;
        };
        self.starts_again(before);
        true
    }

    /// The same, whether they had started or not.
    pub(super) fn starts_again(&mut self, turn: u32) {
        let number = self.turns.saturating_add(1);
        self.changes(turn, |turn| {
            (turn.turn, turn.state, turn.score) = (number, RoomTurnState::Next, None);
        });
        self.turns = number;
    }

    // ───────────── A turn ─────────────

    /// A turn of whoever is here begins, or begins again from the start.
    pub fn begin(&mut self) -> CmdResult<(Go, Vec<Do>)> {
        if !self.is_in() {
            return Err(wrong("there is no connection with the room"));
        }
        let me = self.room.me;
        let ready = self.person(me).is_some_and(|p| p.copy == RoomCopy::Ready);
        let turn = self.current().filter(|turn| is_of(turn, me));
        let turn = turn.filter(|_| ready).map(|turn| turn.turn);
        let turn = turn.ok_or_else(|| wrong("it is not their turn"))?;
        let last = self.begun.as_ref().map(|begun| begun.last);
        let last = last.filter(|last| last.turn == turn);
        let time = last.map_or(1, |last| last.time.saturating_add(1));
        let go = Go { turn, time };
        if !self.goes_on(go) {
            return Err(wrong("the turn began too many times"));
        }
        self.go = Some(go);
        Ok((go, self.starts(turn)))
    }

    /// What was being sung here goes on where it was: after a long pause, or once the connection that
    /// was lost is back.
    pub fn resume(&mut self, go: Go) -> CmdResult<Vec<Do>> {
        if !self.is_in() {
            return Err(wrong("there is no connection with the room"));
        }
        let me = self.room.me;
        let theirs = |turn: &RoomTurn| is_of(turn, me) && turn.turn == go.turn;
        if !self.is_now(go) || !self.current().is_some_and(theirs) {
            return Err(wrong("it is not their turn"));
        }
        if !self.goes_on(go) {
            return Err(wrong("the turn began too many times"));
        }
        Ok(self.starts(go.turn))
    }

    /// For the host, a turn is being sung.
    fn starts(&mut self, turn: u32) -> Vec<Do> {
        let next = |turn: &RoomTurn| turn.state == RoomTurnState::Next;
        if !self.is_host() || !self.turn(turn).is_some_and(next) {
            return Vec::new();
        }
        self.changes(turn, |turn| turn.state = RoomTurnState::Singing);
        self.tells_table()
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
                vec![Do::SayLast(HOST, Said::Sung { turn, points })]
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
        self.closes(from, turn, |turn| {
            (turn.state, turn.score) = (RoomTurnState::Done, Some(score(points)));
        })
    }

    pub(super) fn stops(&mut self, from: u8, turn: u32, again: bool) -> Vec<Do> {
        if again {
            let theirs = self
                .current()
                .is_some_and(|t| t.turn == turn && is_of(t, from));
            return if theirs && self.renew(from) {
                self.leaves_table()
            } else {
                Vec::new()
            };
        }
        self.closes(from, turn, |turn| {
            (turn.state, turn.score) = (RoomTurnState::Left, None);
        })
    }

    fn closes(&mut self, from: u8, turn: u32, how: impl FnOnce(&mut RoomTurn)) -> Vec<Do> {
        let theirs = |now: &RoomTurn| now.turn == turn && is_of(now, from);
        if !self.current().is_some_and(theirs) {
            return Vec::new();
        }
        self.changes(turn, how);
        self.leaves_table()
    }

    /// A tenth of a second of who sings somewhere else.
    pub fn beat(&mut self, from: u8, go: Go, beat: Beat) -> Vec<Do> {
        let theirs = self.current();
        let theirs = theirs.is_some_and(|turn| is_of(turn, from) && turn.turn == go.turn);
        let ms = self.song.as_ref().map_or(0, |song| song.chosen.ms);
        if from == self.room.me || !theirs || !trust::is_beat(&beat, ms, self.lines()) {
            return Vec::new();
        }
        if !self.goes_on(go) {
            return Vec::new();
        }
        let points = Points {
            points: beat.points,
            hits: beat.hits,
            best: beat.best,
        };
        if let Some(begun) = self.begun.as_mut() {
            begun.points = Some(points);
        }
        self.go = Some(go);
        let mut to_do = self.starts(go.turn);
        let me = self.room.me;
        let closed = self.begun.as_ref().is_some_and(|begun| begun.closed);
        let hears = !closed && self.person(me).is_some_and(|p| p.copy == RoomCopy::Ready);
        // Whoever does not hear them sees at least their points, each time that a line is over.
        if !hears && !beat.lines.is_empty() {
            self.changes(go.turn, |turn| turn.score = Some(score(points)));
        }
        if !closed {
            to_do.push(Do::Hear(go, beat));
        }
        to_do
    }
}
