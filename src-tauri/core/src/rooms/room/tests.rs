use super::*;
use crate::model::{CmdResult, ErrorCode, RoomCharacter, RoomCopy, RoomTurnState, SingVerdict};
use crate::rooms::say::{Turn, TurnState};
use crate::rooms::sheet::tests::sheet;
use pretty_assertions::assert_eq;

const MS: u64 = 60_000;
const GOOD: Points = Points {
    points: 8420,
    hits: 84,
    best: Some(2),
};

fn card(name: &str) -> Card {
    Card {
        name: name.into(),
        character: None,
        ymd: String::new(),
    }
}

/// What the server says when somebody comes in.
fn comes(you: u8, people: &[u8], away: &[u8]) -> FromServer {
    let said = format!(
        r#"{{"t":"in","you":{you},"seat":"abc","left":60,"people":{people:?},"away":{away:?}}}"#
    );
    FromServer::read(&said).unwrap()
}

fn chosen() -> Chosen {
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
struct Party {
    door: Door,
    all: Vec<State>,
    /// Who the server lets sing.
    singer: Option<u8>,
    /// Who lost the connection.
    cut: Option<u8>,
    /// Those that heard something, with the turn, or that had to be quiet.
    heard: Vec<(u8, Option<u32>)>,
    /// Those that were told that a turn is over.
    over: Vec<(u8, u32)>,
}

impl Party {
    fn of(many: u8) -> Self {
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
        for id in 1..many {
            let name = format!("Guest {id}");
            party.all.push(State::new("s".into(), None, &card(&name)));
            let call = u32::from(id) + 10;
            let to_do = party.all[0].knock(call, Some(card(&name)));
            party.does(0, to_do);
            let to_do = party.all[0].answer(call, true).unwrap();
            assert!(matches!(
                to_do[..],
                [Do::Ask(ToServer::Admit { call: said })] if said == call
            ));
            let people: Vec<_> = (0..=id).collect();
            party.server(id, comes(id, &people, &[]));
            for other in 0..id {
                party.server(other, FromServer::Joined { id, call });
            }
        }
        party
    }

    fn server(&mut self, who: u8, said: FromServer) {
        let door = (who == HOST).then(|| self.door.clone());
        let to_do = self.all[usize::from(who)].server(said, door.as_ref(), 0);
        self.does(who, to_do);
    }

    fn cut(&mut self, who: u8) {
        self.cut = Some(who);
        let to_do = self.all[usize::from(who)].lost();
        self.does(who, to_do);
    }

    fn comes_back(&mut self, who: u8) {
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

    fn does(&mut self, who: u8, to_do: Vec<Do>) {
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
                Do::Hush => self.heard.push((who, None)),
                Do::Over(go) => self.over.push((who, go.turn)),
                Do::Ask(_) | Do::Close => {}
            }
        }
    }

    fn choose(&mut self) {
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
    fn orders(&mut self, order: impl FnOnce(&mut State) -> CmdResult<Vec<Do>>) {
        let to_do = order(&mut self.all[0]).unwrap();
        self.does(0, to_do);
    }

    /// Plans who sings, and begins.
    fn play(&mut self, who: &[u8]) {
        self.orders(|host| host.plan(who, SingDifficulty::Normal));
        self.orders(State::start);
    }

    fn begin(&mut self, who: u8) -> Go {
        let (go, to_do) = self.all[usize::from(who)].begin().unwrap();
        self.does(who, to_do);
        go
    }

    /// Somebody sings some of it. The server only lets it through if it is their turn.
    fn sings(&mut self, who: u8, go: Go) {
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

    fn ends(&mut self, who: u8, go: Go, how: Ended) {
        let to_do = self.all[usize::from(who)].ends(go, how);
        self.does(who, to_do);
    }

    /// The state of each turn, which has to be the same for everybody.
    fn table(&self) -> Vec<(u8, RoomTurnState, Option<u32>)> {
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

use RoomTurnState::{Done, Left, Next, Singing};

#[test]
fn everybody_sees_the_same_room() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 0, 2]);
    let names = |state: &State| -> Vec<_> {
        let people = state.room().people.iter();
        people.map(|p| (p.id, p.name.clone(), p.copy)).collect()
    };
    let all = [(0, "Ana"), (1, "Guest 1"), (2, "Guest 2")];
    for (id, state) in (0..).zip(&party.all) {
        assert_eq!(
            names(state),
            all.map(|(id, name)| (id, name.to_owned(), RoomCopy::Ready))
        );
        let room = state.room();
        assert_eq!((room.me, room.phase), (id, RoomPhase::In));
        assert_eq!(room.invitation.is_some(), id == 0);
        let song = room.song.as_ref().unwrap();
        assert_eq!((song.title.as_str(), song.gettable), ("Una canción", true));
        assert!(**state.song().unwrap().2.unwrap() == sheet(MS));
    }
    assert_eq!(
        party.table(),
        [(1, Next, None), (0, Next, None), (2, Next, None)]
    );
    assert_eq!(party.all[1].room().ends_at, 60_000);
}

#[test]
fn they_sing_by_turns() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 0]);
    assert_eq!(party.singer, Some(1));
    assert!(party.all[0].begin().is_err(), "it is not their turn");
    let go = party.begin(1);
    party.sings(1, go);
    assert_eq!(party.table()[0], (1, Singing, None));
    assert_eq!(party.heard, [(0, Some(go.turn)), (2, Some(go.turn))]);
    party.ends(1, go, Ended::Sung(GOOD));
    assert_eq!(party.table()[0], (1, Done, Some(8420)));
    // Its end is still heard.
    assert_eq!(party.heard.len(), 2);
    party.over.sort();
    assert_eq!(party.over, [(0, go.turn), (2, go.turn)]);
    assert_eq!(party.singer, Some(0));
    let go = party.begin(0);
    assert_eq!(party.table()[1], (0, Singing, None));
    party.ends(0, go, Ended::Left);
    assert_eq!(party.table()[1], (0, Left, None));
    assert_eq!(party.singer, None);
    // That was the last one. The results stay until it begins again, with the same people.
    assert!(party.all.iter().all(|state| !state.room().playing));
    assert_eq!(party.table()[0], (1, Done, Some(8420)));
    party.orders(State::start);
    assert_eq!(party.table(), [(1, Next, None), (0, Next, None)]);
    assert!(party.all.iter().all(|state| state.room().playing));
    assert_eq!(party.singer, Some(1));
}

/// The plan is one thing, and to begin is another one.
#[test]
fn nobody_sings_until_it_starts() {
    let mut party = Party::of(3);
    party.choose();
    assert!(party.all[0].start().is_err(), "nobody was planned");
    party.orders(|host| host.plan(&[1, 0, 2], SingDifficulty::Hard));
    assert_eq!(
        party.table(),
        [(1, Next, None), (0, Next, None), (2, Next, None)]
    );
    let room = party.all[2].room();
    assert_eq!(
        (room.playing, room.difficulty),
        (false, SingDifficulty::Hard)
    );
    assert_eq!(party.singer, None);
    assert!(party.all[1].begin().is_err());
    party.orders(|host| host.plan(&[1, 0], SingDifficulty::Normal));
    party.orders(State::start);
    assert_eq!(party.singer, Some(1));
    // Meanwhile it does not change.
    let changed = party.all[0].plan(&[2], SingDifficulty::Normal);
    assert!(changed.is_err() && party.all[0].start().is_err());
    let go = party.begin(1);
    party.sings(1, go);
    party.heard.clear();
    party.orders(State::stop);
    assert_eq!(party.table(), [(1, Left, None), (0, Left, None)]);
    assert!(party.all.iter().all(|state| !state.room().playing));
    assert_eq!(party.singer, None);
    party.heard.sort();
    assert_eq!(party.heard, [(0, None), (1, None), (2, None)]);
}

/// Whoever only listens is in no plan, and says it to those who come later too.
#[test]
fn whoever_only_listens_is_left_out() {
    let mut party = Party::of(3);
    party.choose();
    party.orders(|host| host.plan(&[0, 1, 2], SingDifficulty::Normal));
    let to_do = party.all[1].listen(true);
    party.does(1, to_do);
    assert_eq!(party.table(), [(0, Next, None), (2, Next, None)]);
    let listen = |state: &State| -> Vec<_> {
        state
            .room()
            .people
            .iter()
            .map(|person| person.listens)
            .collect()
    };
    for state in &party.all {
        assert_eq!(listen(state), [false, true, false]);
    }
    party.play(&[1, 2, 0]);
    assert_eq!(party.table(), [(2, Next, None), (0, Next, None)]);
    let go = party.begin(2);
    party.sings(2, go);
    party.heard.clear();
    let to_do = party.all[2].listen(true);
    party.does(2, to_do);
    assert_eq!(party.table()[0], (2, Left, None));
    assert_eq!(party.singer, Some(0));
    party.heard.sort();
    assert_eq!(party.heard, [(0, None), (1, None), (2, None)]);
    party.cut(0);
    party.comes_back(0);
    assert_eq!(listen(&party.all[0]), [false, true, true]);
}

#[test]
fn a_turn_can_be_passed_or_skipped() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 2, 1, 0]);
    assert!(party.all[2].pass().is_err(), "it is not their turn");
    // Before they sing, and while they do.
    let to_do = party.all[1].pass().unwrap();
    party.does(1, to_do);
    let go = party.begin(2);
    party.sings(2, go);
    party.heard.clear();
    let to_do = party.all[2].pass().unwrap();
    party.does(2, to_do);
    assert_eq!(party.table()[..2], [(1, Left, None), (2, Left, None)]);
    party.heard.sort();
    assert_eq!(party.heard, [(0, None), (1, None), (2, None)]);
    // The host skips one while it is sung, and the last one before.
    let go = party.begin(1);
    party.sings(1, go);
    party.heard.clear();
    let last = party.all[0].room().turns[3].turn;
    assert!(party.all[1].skip(last).is_err(), "only the host");
    party.orders(|host| host.skip(last));
    assert_eq!(party.heard, []);
    party.orders(|host| host.skip(go.turn));
    party.heard.sort();
    assert_eq!(party.heard, [(0, None), (1, None), (2, None)]);
    assert!(party.table().iter().all(|(_, state, _)| *state == Left));
    assert!(!party.all[1].room().playing);
    assert!(party.all[0].skip(last).is_err());
}

#[test]
fn somebody_can_change_their_name() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 0]);
    let character = Some(RoomCharacter {
        id: "xolo-1".into(),
        version: 2,
    });
    let mut new = card("Beto");
    new.character = character.clone();
    let to_do = party.all[1].rename(&new);
    party.does(1, to_do);
    let to_do = party.all[0].rename(&card("Eva"));
    party.does(0, to_do);
    for state in &party.all {
        let people = &state.room().people;
        assert_eq!((&*people[0].name, &*people[1].name), ("Eva", "Beto"));
        assert_eq!(people[1].character, character);
    }
    assert_eq!(party.all[0].room().turns[0].name, "Beto");
    // Also if the host was not there to hear of it.
    party.cut(0);
    let to_do = party.all[2].rename(&card("Dani"));
    party.does(2, to_do);
    party.comes_back(0);
    assert!(party
        .all
        .iter()
        .all(|state| state.room().people[2].name == "Dani"));
}

/// Without the song, or with another version of it, the points are seen anyway.
#[test]
fn whoever_cannot_hear_sees_the_points() {
    let mut party = Party::of(3);
    party.choose();
    let to_do = party.all[2].copy(1, RoomCopy::Other, None, None);
    party.does(2, to_do);
    party.play(&[1]);
    let go = party.begin(1);
    let verdict = SingVerdict::Good;
    let beat = Beat {
        points: 700,
        lines: vec![crate::model::LineVerdict { line: 0, verdict }],
        ..Beat::default()
    };
    let points = |state: &State| state.room().turns[0].score.as_ref().map(|s| s.points);
    for id in [0, 2] {
        party.all[id].beat(1, go, beat.clone());
    }
    assert_eq!(
        (points(&party.all[0]), points(&party.all[2])),
        (None, Some(700))
    );
    // If they have to start again, those of the first time are of no use.
    let to_do = party.all[0].copy(1, RoomCopy::Other, None, None);
    party.does(0, to_do);
    party.all[0].beat(1, go, beat);
    assert_eq!(points(&party.all[0]), Some(700));
    party.server(0, FromServer::Away { id: 1 });
    assert_eq!((points(&party.all[0]), points(&party.all[2])), (None, None));
}

/// The server forgot the room, and it is another one with the same name: the host keeps the song and
/// what was sung, and the others knock again.
#[test]
fn a_room_that_started_over_has_nobody_else() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 2, 0]);
    let go = party.begin(1);
    party.sings(1, go);
    party.ends(1, go, Ended::Sung(GOOD));
    party.cut(0);
    let again = r#"{"t":"in","you":0,"seat":"def","left":60,"people":[0],"away":[]}"#;
    party.server(0, FromServer::read(again).unwrap());
    let host = party.all[0].room();
    assert_eq!(host.people.len(), 1);
    assert!(host.song.is_some());
    let states: Vec<_> = host.turns.iter().map(|turn| turn.state).collect();
    assert_eq!(states, [Done, Left, Next]);
    assert_eq!(party.singer, Some(0));

    let again = r#"{"t":"in","you":1,"seat":"def","left":60,"people":[0,1],"away":[]}"#;
    party.server(2, FromServer::read(again).unwrap());
    let guest = party.all[2].room();
    assert_eq!((guest.me, guest.people.len()), (1, 1));
    // They still have the song.
    assert_eq!(guest.people[0].copy, RoomCopy::Ready);
}

/// What the others say of themselves can come before what the host says of them and of the song.
#[test]
fn what_comes_early_is_not_lost() {
    let mut host = Party::of(3);
    host.choose();
    let mut guest = State::new("s".into(), None, &card("Beto"));
    guest.server(comes(3, &[0, 1, 2, 3], &[]), None, 0);
    let copy = Said::Copy {
        song: 1,
        state: say::Copy::Ready,
        progress: None,
    };
    guest.said(2, copy);
    guest.said(2, Said::Listens { listens: true });
    assert_eq!(guest.room().people.len(), 1);
    guest.ordered(HOST, host.all[0].people());
    guest.ordered(HOST, host.all[0].song_now());
    let copies: Vec<_> = guest
        .room()
        .people
        .iter()
        .map(|p| (p.copy, p.listens))
        .collect();
    // Nobody knows of the others yet.
    let unknown = (RoomCopy::Checking, false);
    assert_eq!(copies, [unknown, unknown, (RoomCopy::Ready, true)]);
    // Of another song it is of no use.
    let mut order = host.all[0].song_now();
    if let Order::Song { song, .. } = &mut order {
        *song = 2;
    }
    guest.ordered(HOST, order);
    assert_eq!(guest.room().people[2].copy, RoomCopy::Checking);
}

/// F6: the points stay, and whoever was singing starts again.
#[test]
fn whoever_was_singing_starts_again() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 2]);
    let go = party.begin(1);
    party.sings(1, go);
    party.heard.clear();
    party.cut(1);
    assert_eq!(party.all[1].room().phase, RoomPhase::Lost);
    for other in [0, 2] {
        party.server(other, FromServer::Away { id: 1 });
    }
    assert_eq!(party.heard, [(1, None), (0, None), (2, None)]);
    assert_eq!(party.all[2].room().people[1].away_until, Some(120_000));
    let states = |state: &State| state.room().turns[0].state;
    assert_eq!((states(&party.all[0]), states(&party.all[2])), (Next, Next));
    // What it was singing is of no turn, nor how it ended.
    party.heard.clear();
    party.sings(1, go);
    assert_eq!(party.heard, []);

    party.comes_back(1);
    assert_eq!(party.all[2].room().people[1].away_until, None);
    assert_eq!(party.table(), [(1, Next, None), (2, Next, None)]);
    let go = party.begin(1);
    party.sings(1, go);
    // A cut that nobody noticed is the same.
    party.cut(1);
    party.comes_back(1);
    assert_eq!(party.table()[0], (1, Next, None));
    // If they had finished, it counts, although nobody had heard.
    let go = party.begin(1);
    party.sings(1, go);
    party.cut = Some(1);
    party.ends(1, go, Ended::Sung(GOOD));
    party.cut(1);
    party.server(0, FromServer::Away { id: 1 });
    party.comes_back(1);
    assert_eq!(party.table()[0], (1, Done, Some(8420)));
}

/// The room goes on without the host, and they tell everything again when they come back.
#[test]
fn the_host_can_be_cut_too() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 0]);
    let go = party.begin(1);
    party.sings(1, go);
    party.cut(0);
    for other in [1, 2] {
        party.server(other, FromServer::Away { id: 0 });
    }
    let refused = party.all[0].plan(&[2], SingDifficulty::Normal);
    assert_eq!(refused.err().unwrap().code, ErrorCode::RoomUnreachable);
    // It ends meanwhile, and the host does not hear of it.
    party.ends(1, go, Ended::Sung(GOOD));
    assert_eq!(party.all[0].room().turns[0].state, Singing);
    // And somebody leaves.
    party.server(1, FromServer::Left { id: 2 });
    party.all.pop();
    party.comes_back(0);
    assert_eq!(party.table(), [(1, Done, Some(8420)), (0, Next, None)]);
    assert_eq!(party.singer, Some(0));
    assert_eq!(party.all[0].room().people.len(), 2);
    // If it is the host who sings, they start again.
    party.begin(0);
    let before = party.all[0].room().turns[1].turn;
    party.cut(0);
    party.comes_back(0);
    assert_eq!(party.table()[1], (0, Next, None));
    assert_ne!(party.all[0].room().turns[1].turn, before);
}

#[test]
fn whoever_leaves_or_is_put_out_sings_no_more() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 2, 1]);
    let go = party.begin(1);
    party.sings(1, go);
    party.heard.clear();
    let door = Door::fresh().unwrap();
    let to_do = party.all[0].put_out(1, &door, "new".into()).unwrap();
    let Do::Ask(ToServer::PutOut { id: 1, door: said }) = &to_do[0] else {
        panic!("they are put out first");
    };
    assert_eq!(said, door.text());
    party.does(0, to_do);
    party.server(0, FromServer::Left { id: 1 });
    party.server(2, FromServer::Left { id: 1 });
    let why = Why::PutOut;
    party.server(1, FromServer::Out { why });
    let why = RoomOut::PutOut;
    let out = party.all.remove(1);
    assert_eq!(out.room().phase, RoomPhase::Out { why, until: None });
    assert_eq!(party.all[0].room().invitation.as_deref(), Some("new"));
    assert_eq!(
        party.table(),
        [(1, Left, None), (2, Next, None), (1, Left, None)]
    );
    assert_eq!(party.all[1].room().turns[0].name, "Guest 1");
    assert_eq!(party.singer, Some(2));
    assert!(party.heard.contains(&(0, None)));
    assert!(party.all[0].put_out(0, &door, String::new()).is_err());
}

/// F4, with a guest that is no ymd: neither orders of a guest nor what they say of others count.
#[test]
fn only_the_host_decides() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 2]);
    let before = party.all[2].room().clone();
    let turns = vec![Turn {
        turn: 9,
        who: 2,
        state: TurnState::Next,
        points: None,
    }];
    let difficulty = SingDifficulty::Easy;
    let orders = [
        Order::Turns {
            turns,
            difficulty,
            playing: true,
        },
        Order::Song { song: 9, is: None },
        Order::People { people: vec![] },
    ];
    for order in orders {
        assert!(party.all[2].ordered(1, order.clone()).is_empty());
        assert!(party.all[0].ordered(1, order).is_empty());
    }
    assert!(*party.all[2].room() == before);
    assert!(party.all[1].plan(&[1], SingDifficulty::Easy).is_err());
    assert!(party.all[1].choose(None).is_err());
    assert!(party.all[1].answer(1, true).is_err());
    // Nobody ends the turn of somebody else, nor sings in it.
    let turn = before.turns[0].turn;
    assert!(party.all[0].sang(2, turn, GOOD).is_empty());
    let again = false;
    assert!(party.all[0]
        .said(2, Said::Stopped { turn, again })
        .is_empty());
    let go = Go { turn, time: 1 };
    assert!(party.all[0].beat(2, go, Beat::default()).is_empty());
    // Nor their own with more points than there are.
    let points = Points {
        points: 10_001,
        ..GOOD
    };
    assert!(party.all[0].sang(1, turn, points).is_empty());
    assert_eq!(party.table(), [(1, Next, None), (2, Next, None)]);
}

#[test]
fn what_others_say_is_a_short_text() {
    let mut party = Party::of(2);
    let character = Some(RoomCharacter {
        id: "../secret".into(),
        version: 1,
    });
    let mut long = card(&format!("Be\u{202e}a {}", "a".repeat(500)));
    long.character = character;
    let to_do = party.all[0].said(1, Said::Card(long.clone()));
    party.does(0, to_do);
    for state in &party.all {
        let person = &state.room().people[1];
        assert_eq!(
            (person.name.chars().count(), &person.character),
            (40, &None)
        );
        assert!(person.name.starts_with("Bea a"));
    }
    party.all[0].knock(77, Some(long));
    assert_eq!(party.all[0].room().knocks[0].name.chars().count(), 40);
    // Whoever does not have the key of the room is not even shown.
    let refused = party.all[0].knock(78, None);
    assert!(matches!(
        refused[..],
        [Do::Ask(ToServer::Refuse { call: 78 })]
    ));
    assert_eq!(party.all[0].room().knocks.len(), 1);
    party.server(0, FromServer::Unknock { call: 77 });
    assert_eq!(party.all[0].room().knocks.len(), 0);
}

/// Whoever comes in late, with the song already there.
#[test]
fn a_new_song_starts_the_table_again() {
    let mut party = Party::of(2);
    party.choose();
    party.play(&[1]);
    let go = party.begin(1);
    party.sings(1, go);
    party.heard.clear();
    let to_do = party.all[0].choose(None).unwrap();
    party.does(0, to_do);
    assert_eq!(party.heard, [(0, None), (1, None)]);
    assert_eq!(party.table(), []);
    assert_eq!(party.singer, None);
    assert!(party.all[1].room().song.is_none());
    assert!(party.all[0].plan(&[1], SingDifficulty::Normal).is_err());
    // What was of the song before is of none.
    party.sings(1, go);
    party.ends(1, go, Ended::Sung(GOOD));
    assert_eq!(party.table(), []);
}

#[test]
fn a_beat_can_only_be_of_the_song() {
    let mut party = Party::of(2);
    party.choose();
    party.play(&[1]);
    let go = party.begin(1);
    let verdict = SingVerdict::Good;
    let line = crate::model::LineVerdict { line: 999, verdict };
    for beat in [
        Beat {
            ms: MS * 2,
            ..Beat::default()
        },
        Beat {
            points: 20_000,
            ..Beat::default()
        },
        Beat {
            lines: vec![line],
            ..Beat::default()
        },
    ] {
        assert!(party.all[0].beat(1, go, beat).is_empty());
    }
    assert_eq!(party.table(), [(1, Next, None)]);
}
