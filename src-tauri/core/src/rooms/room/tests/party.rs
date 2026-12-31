//! Several people in a room, for its tests.

use super::*;
use pretty_assertions::assert_eq;

pub const MS: u64 = 60_000;

pub fn card(name: &str) -> Card {
    Card {
        name: name.into(),
        character: None,
        ymd: String::new(),
    }
}

/// What the server says when somebody comes in.
pub fn comes(you: u8, people: &[u8], away: &[(u8, i64)]) -> FromServer {
    let away = away.iter();
    let away: Vec<_> = away
        .map(|(id, left)| format!(r#"{{"id":{id},"left":{left}}}"#))
        .collect();
    let away = away.join(",");
    let said = format!(
        r#"{{"t":"in","you":{you},"seat":"abc","left":60,"people":{people:?},"away":[{away}]}}"#
    );
    FromServer::read(&said).unwrap()
}

/// The same after the server lost the room, and made another one.
pub fn again(you: u8, people: &[u8]) -> FromServer {
    let said =
        format!(r#"{{"t":"in","you":{you},"seat":"def","left":60,"people":{people:?},"away":[]}}"#);
    FromServer::read(&said).unwrap()
}

pub fn chosen() -> Chosen {
    Chosen {
        extractor: "Youtube".into(),
        id: "SkVqJ1SGeL0".into(),
        title: "Una canción".into(),
        ms: MS,
        parts: 1,
    }
}

/// Everybody in a room and what goes between them, without a server: it takes what one says to the
/// others.
pub struct Party {
    pub door: Door,
    pub all: Vec<State>,
    /// Who the server lets sing.
    pub singer: Option<u8>,
    /// Who lost the connection.
    pub cut: Option<u8>,
    /// Those that heard something, with the turn, or that had to be quiet.
    pub heard: Vec<(u8, Option<u32>)>,
    /// Those that were told that a turn is over.
    pub over: Vec<(u8, u32)>,
}

impl Party {
    pub fn of(many: u8) -> Self {
        let host = State::new("s".into(), Some("i".into()), &card("Ana"));
        let door = Door::fresh().unwrap();
        let mut party = Self {
            door,
            all: vec![host],
            singer: None,
            cut: None,
            heard: Vec::new(),
            over: Vec::new(),
        };
        party.server(0, comes(0, &[0], &[]));
        for _ in 1..many {
            party.joins();
        }
        party
    }

    /// Somebody else calls, and the host lets them in.
    pub fn joins(&mut self) {
        let id = u8::try_from(self.all.len()).unwrap();
        let name = format!("Guest {id}");
        self.all.push(State::new("s".into(), None, &card(&name)));
        let call = u32::from(id) + 10;
        let to_do = self.all[0].knock(call, Some(card(&name)));
        self.does(0, to_do);
        let to_do = self.all[0].answer(call, true).unwrap();
        assert!(matches!(
            to_do[..],
            [Do::Ask(ToServer::Admit { call: said })] if said == call
        ));
        let people: Vec<_> = (0..=id).collect();
        self.server(id, comes(id, &people, &[]));
        for other in 0..id {
            self.server(other, FromServer::Joined { id, call });
        }
    }

    pub fn server(&mut self, who: u8, said: FromServer) {
        let door = (who == HOST).then(|| self.door.clone());
        let to_do = self.all[usize::from(who)].server(said, door.as_ref(), 0);
        self.does(who, to_do);
    }

    pub fn cut(&mut self, who: u8) {
        self.cut = Some(who);
        let to_do = self.all[usize::from(who)].lost();
        self.does(who, to_do);
    }

    pub fn comes_back(&mut self, who: u8) {
        self.cut = None;
        let people: Vec<_> = (0..self.all.len()).map(|id| id as u8).collect();
        let said = comes(who, &people, &[]);
        let door = (who == HOST).then(|| self.door.clone());
        let to_do = self.all[usize::from(who)].server(said, door.as_ref(), 0);
        let others = people.into_iter().filter(|id| *id != who);
        let told = others.map(|id| {
            let back = FromServer::Back { id: who };
            let door = (id == HOST).then_some(&self.door);
            (id, self.all[usize::from(id)].server(back, door, 0))
        });
        let mut told: Vec<_> = told.chain([(who, to_do)]).collect();
        // What the host says was on its way before what anybody answers to it.
        told.sort_by_key(|(id, _)| *id);
        for (id, to_do) in told {
            self.does(id, to_do);
        }
    }

    pub fn does(&mut self, who: u8, to_do: Vec<Do>) {
        for one in to_do {
            let cut = self.cut;
            let others = |to: u8| {
                let all = 0..u8::try_from(self.all.len()).unwrap();
                let others = all.filter(move |id| *id != who && (to == ALL || to == *id));
                let here = others.filter(move |id| cut != Some(who) && cut != Some(*id));
                here.collect::<Vec<_>>()
            };
            match one {
                Do::Ask(ToServer::Singer { id }) => self.singer = id,
                Do::Say(to, said) | Do::SayLast(to, said) => {
                    for id in others(to) {
                        let to_do = self.all[usize::from(id)].said(who, said.clone());
                        self.does(id, to_do);
                    }
                }
                Do::Tell(to, order) => {
                    for id in others(to) {
                        let to_do = self.all[usize::from(id)].ordered(who, order.clone());
                        self.does(id, to_do);
                    }
                }
                Do::Hand(to, song, texts) => {
                    for id in others(to) {
                        for (part, data) in (0..).zip(&*texts) {
                            let data = data.clone();
                            let part = Order::Part { song, part, data };
                            let to_do = self.all[usize::from(id)].ordered(who, part);
                            self.does(id, to_do);
                        }
                    }
                }
                Do::Unpack(number, parts, ms) => {
                    let sheet = Sheet::read(&parts.whole().unwrap(), ms);
                    let to_do = self.all[usize::from(who)].unpacked(number, sheet);
                    self.does(who, to_do);
                }
                Do::Look => {
                    let state = &mut self.all[usize::from(who)];
                    let number = state.song().unwrap().0;
                    let to_do = state.copy(number, RoomCopy::Ready, Some(7), None);
                    self.does(who, to_do);
                }
                Do::Hear(go, _) => self.heard.push((who, Some(go.turn))),
                Do::Hush | Do::Rest => self.heard.push((who, None)),
                Do::Over(go) => self.over.push((who, go.turn)),
                Do::Ask(_) | Do::Close => {}
            }
        }
        self.is_counted();
    }

    /// Nobody plays a table where every turn is over.
    fn is_counted(&self) {
        for state in &self.all {
            let room = state.room();
            let left = room.turns.iter().any(|turn| !turns::is_over(turn));
            assert!(left || !room.playing, "nobody is left to sing");
        }
    }

    pub fn choose(&mut self) {
        let sheet = sheet(MS);
        let parts = crate::rooms::parts::cut(&sheet.write().unwrap()).unwrap();
        let mut chosen = chosen();
        chosen.parts = u16::try_from(parts.len()).unwrap();
        let song = (chosen, Arc::new(sheet), parts.into());
        let to_do = self.all[0].choose(Some(song)).unwrap();
        self.does(0, to_do);
        let number = self.all[0].song().unwrap().0;
        let to_do = self.all[0].copy(number, RoomCopy::Ready, Some(7), None);
        self.does(0, to_do);
        self.heard.clear();
    }

    /// The host orders something.
    pub fn orders(&mut self, order: impl FnOnce(&mut State) -> CmdResult<Vec<Do>>) {
        let to_do = order(&mut self.all[0]).unwrap();
        self.does(0, to_do);
    }

    /// Plans who sings, and begins.
    pub fn play(&mut self, who: &[u8]) {
        self.orders(|host| host.plan(who, SingDifficulty::Normal));
        self.orders(State::start);
    }

    pub fn begin(&mut self, who: u8) -> Go {
        let (go, to_do) = self.all[usize::from(who)].begin().unwrap();
        self.does(who, to_do);
        go
    }

    /// They go on with what they were singing.
    pub fn resumes(&mut self, who: u8, go: Go) {
        let to_do = self.all[usize::from(who)].resume(go).unwrap();
        self.does(who, to_do);
    }

    /// Somebody sings some of it. The server only lets it through if it is their turn.
    pub fn sings(&mut self, who: u8, go: Go) {
        let beat = Beat {
            ms: 1000,
            points: 10,
            ..Beat::default()
        };
        if self.singer != Some(who) {
            return;
        }
        for id in (0..u8::try_from(self.all.len()).unwrap()).filter(|id| *id != who) {
            let to_do = self.all[usize::from(id)].beat(who, go, beat.clone());
            self.does(id, to_do);
        }
    }

    pub fn ends(&mut self, who: u8, go: Go, how: Ended) {
        let to_do = self.all[usize::from(who)].ends(go, how);
        self.does(who, to_do);
    }

    /// The state of each turn, which has to be the same for everybody.
    pub fn table(&self) -> Vec<(u16, RoomTurnState, Option<u32>)> {
        let of = |state: &State| -> Vec<_> {
            let turns = state.room().turns.iter();
            let points = |turn: &crate::model::RoomTurn| turn.score.as_ref().map(|s| s.points);
            turns.map(|t| (t.who, t.state, points(t))).collect()
        };
        let table = of(&self.all[0]);
        for state in &self.all {
            assert_eq!(of(state), table);
        }
        table
    }
}
