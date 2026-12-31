mod cuts;
mod gone;
mod party;
mod seen;

use super::*;
use crate::model::{CmdResult, ErrorCode, RoomCharacter, RoomCopy, RoomTurnState, SingVerdict};
use crate::rooms::say::{Turn, TurnState};
use crate::rooms::sheet::tests::sheet;
use party::{again, card, comes, Party, MS};
use pretty_assertions::assert_eq;

const GOOD: Points = Points {
    points: 8420,
    hits: 84,
    best: Some(2),
};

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

/// Whoever comes in when the others already sing gets the song, the turns and how everybody is.
#[test]
fn whoever_comes_in_late_sees_the_same() {
    let mut party = Party::of(3);
    party.choose();
    let to_do = party.all[2].listen(true);
    party.does(2, to_do);
    party.play(&[1, 0]);
    let go = party.begin(1);
    party.sings(1, go);
    party.joins();
    let all = [(0, false), (1, false), (2, true), (3, false)];
    for state in &party.all {
        let people = state.room().people.iter();
        let people: Vec<_> = people.map(|p| (p.id, p.listens, p.copy)).collect();
        assert_eq!(
            people,
            all.map(|(id, listens)| (id, listens, RoomCopy::Ready))
        );
    }
    assert_eq!(party.table(), [(1, Singing, None), (0, Next, None)]);
    party.heard.clear();
    party.sings(1, go);
    assert_eq!(party.heard.last(), Some(&(3, Some(go.turn))));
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
        let turns = &state.room().turns;
        assert_eq!((&*turns[0].name, &*turns[1].name), ("Beto", "Eva"));
    }
    // To say the same again says nothing to the others.
    assert!(party.all[0].said(1, Said::Card(new)).is_empty());
    assert!(party.all[0].said(9, Said::Card(card("Nobody"))).is_empty());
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
    // They go on from there if they lose the connection.
    let to_do = party.all[0].copy(1, RoomCopy::Other, None, None);
    party.does(0, to_do);
    party.all[0].beat(1, go, beat);
    assert_eq!(points(&party.all[0]), Some(700));
    party.server(0, FromServer::Away { id: 1 });
    let had = Some(700);
    assert_eq!((points(&party.all[0]), points(&party.all[2])), (had, had));
}

/// The server forgot the room, and it is another one with the same name: the host keeps the song and
/// what was sung, and the others knock again. It waits for whoever has to sing.
#[test]
fn a_room_that_started_over_has_nobody_else() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 2, 0]);
    let go = party.begin(1);
    party.sings(1, go);
    party.ends(1, go, Ended::Sung(GOOD));
    party.cut(0);
    party.server(0, again(0, &[0]));
    let host = party.all[0].room();
    let people: Vec<_> = host.people.iter().map(|person| person.id).collect();
    assert_eq!(people, [0, 257]);
    assert!(host.song.is_some());
    let states: Vec<_> = host.turns.iter().map(|turn| turn.state).collect();
    assert_eq!(states, [Done, Next, Next]);
    assert_eq!(party.singer, None);

    party.server(2, again(1, &[0, 1]));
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

/// F6: the points stay, and whoever was singing goes on in the same turn.
#[test]
fn whoever_was_singing_goes_on() {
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
    assert!(party.all[1].resume(go).is_err(), "nobody would hear it");
    assert!(party.all[1].is_now(go), "but it waits");

    party.comes_back(1);
    assert_eq!(party.all[2].room().people[1].away_until, None);
    assert_eq!(party.table(), [(1, Next, Some(10)), (2, Next, None)]);
    party.heard.clear();
    party.resumes(1, go);
    party.sings(1, go);
    assert_eq!(party.heard, [(0, Some(go.turn)), (2, Some(go.turn))]);
    assert_eq!(party.table(), [(1, Singing, Some(10)), (2, Next, None)]);
    // A cut that nobody noticed is the same.
    party.cut(1);
    party.comes_back(1);
    assert_eq!(party.table()[0], (1, Next, Some(10)));
    // If what they sang does not wait any more, they start again.
    let new = party.begin(1);
    assert!(new.turn == go.turn && new.time > go.time);
    party.sings(1, new);
    assert!(party.all[1].resume(go).is_err());
    // If they had finished, it counts, although nobody had heard.
    let go = new;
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
    // If it is the host who sings, they go on too.
    let go = party.begin(0);
    party.cut(0);
    party.comes_back(0);
    assert_eq!(party.table()[1], (0, Next, None));
    party.resumes(0, go);
    assert_eq!(party.table()[1], (0, Singing, None));
    // Also if the server lost the room: the turn is of the host.
    party.cut(0);
    party.server(0, again(0, &[0]));
    party.resumes(0, go);
    assert_eq!(party.all[0].room().turns[1].state, Singing);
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
        [(256, Left, None), (2, Next, None), (256, Left, None)]
    );
    assert_eq!(party.all[1].room().turns[0].name, "Guest 1");
    assert_eq!(party.singer, Some(2));
    assert!(party.heard.contains(&(0, None)));
    assert!(party.all[0].put_out(0, &door, String::new()).is_err());
}

/// What the host asked can be lost with the connection. Who the server has and they do not know does not
/// stay there without anybody seeing them.
#[test]
fn who_the_host_does_not_know_is_put_out() {
    let mut party = Party::of(2);
    let host = &mut party.all[0];
    let puts_out = |to_do: &[Do], door: &Door| -> Vec<u8> {
        let ids = to_do.iter().filter_map(|one| match one {
            Do::Ask(ToServer::PutOut { id, door: said }) if said == door.text() => Some(*id),
            _ => None,
        });
        ids.collect()
    };
    // One is put out and another one is let in, and nobody hears of it.
    let door = Door::fresh().unwrap();
    host.put_out(1, &door, "new".into()).unwrap();
    host.knock(12, Some(card("Caro")));
    host.answer(12, true).unwrap();
    host.lost();
    let to_do = host.server(comes(0, &[0, 1, 2], &[(1, 92)]), Some(&door), 0);
    assert!(matches!(&to_do[0], Do::Ask(ToServer::Open { door: said }) if said == door.text()));
    assert_eq!(puts_out(&to_do, &door), [1, 2]);
    assert_eq!(host.room().people.len(), 1);
    // Nor does somebody who comes in without having been let in.
    let to_do = host.server(FromServer::Joined { id: 3, call: 99 }, Some(&door), 0);
    assert_eq!(puts_out(&to_do, &door), [3]);
    // Who they know stays.
    host.knock(13, Some(card("Dani")));
    host.answer(13, true).unwrap();
    let to_do = host.server(FromServer::Joined { id: 4, call: 13 }, Some(&door), 0);
    assert_eq!(puts_out(&to_do, &door), [0; 0]);
    let to_do = host.server(comes(0, &[0, 4], &[]), Some(&door), 0);
    assert_eq!(puts_out(&to_do, &door), [0; 0]);
    assert_eq!(host.room().people.len(), 2);
    // A guest puts out nobody.
    let guest = &mut party.all[1];
    let to_do = guest.server(comes(1, &[0, 1, 7], &[]), None, 0);
    assert_eq!(puts_out(&to_do, &door), [0; 0]);
}

/// F18: only the invitation is another one.
#[test]
fn a_new_invitation_puts_nobody_out() {
    let mut party = Party::of(3);
    let door = Door::fresh().unwrap();
    assert!(party.all[1].renew_invitation(&door, "new".into()).is_err());
    let host = &mut party.all[0];
    let to_do = host.renew_invitation(&door, "new".into()).unwrap();
    let [Do::Ask(ToServer::Open { door: said })] = &to_do[..] else {
        panic!("only the door changes");
    };
    assert_eq!(said, door.text());
    let room = host.room();
    assert_eq!(
        (room.people.len(), room.invitation.as_deref()),
        (3, Some("new"))
    );
    host.lost();
    let refused = host.renew_invitation(&door, "other".into());
    assert_eq!(refused.err().unwrap().code, ErrorCode::RoomUnreachable);
    assert_eq!(host.room().invitation.as_deref(), Some("new"));
}

/// S4: which number each one has is what they say with it, and not only what the server told the host.
#[test]
fn a_name_is_of_who_has_the_number() {
    let mut party = Party::of(3);
    // The server gives to each one the number of the other.
    for (who, number) in [(1, 2), (2, 1)] {
        let to_do = party.all[who].server(comes(number, &[0, 1, 2], &[]), None, 0);
        for one in to_do {
            if let Do::Say(HOST, said @ Said::Card(_)) = one {
                party.all[0].said(number, said);
            }
        }
    }
    let people = &party.all[0].room().people;
    assert_eq!((&*people[1].name, &*people[2].name), ("Guest 2", "Guest 1"));
}

/// S7: a server can show again, without end, the card of somebody who called.
#[test]
fn only_some_can_be_at_the_door() {
    let mut party = Party::of(1);
    let host = &mut party.all[0];
    for call in 100..104 {
        assert!(host.knock(call, Some(card("Eva"))).is_empty());
    }
    let refused = host.knock(104, Some(card("Eva")));
    assert!(matches!(
        refused[..],
        [Do::Ask(ToServer::Refuse { call: 104 })]
    ));
    assert_eq!(host.room().knocks.len(), 4);
    host.server(FromServer::Unknock { call: 100 }, None, 0);
    assert!(host.knock(105, Some(card("Eva"))).is_empty());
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
    // Nor does anybody trust the host.
    let people = vec![crate::rooms::say::Person {
        id: 1,
        name: long.name.clone(),
        character: long.character.clone(),
    }];
    party.all[1].ordered(0, Order::People { people });
    let person = &party.all[1].room().people[0];
    assert_eq!(
        (person.name.chars().count(), &person.character),
        (40, &None)
    );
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

/// Nothing of the song that there was stays.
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

/// S7: each time that a turn begins, the song opens in every computer. It goes forward, and not without
/// end.
#[test]
fn a_turn_does_not_begin_without_end() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 2]);
    let first = party.begin(1);
    party.sings(1, first);
    let again = party.begin(1);
    party.sings(1, again);
    assert!(again.turn == first.turn && again.time > first.time);
    party.heard.clear();
    party.sings(1, first);
    assert_eq!(party.heard, [], "what was sung before is not");
    party.sings(1, again);
    assert_eq!(party.heard.len(), 2);
    // To fail is to begin again too, with another number.
    party.ends(1, again, Ended::Failed);
    let other = party.begin(1);
    assert_ne!(other.turn, first.turn);
    party.sings(1, other);
    let mut last = other;
    for _ in 3..10 {
        last = party.begin(1);
        party.sings(1, last);
    }
    assert!(party.all[1].begin().is_err());
    // To go on after a cut opens it again, so it is to begin.
    party.cut(1);
    party.comes_back(1);
    assert!(party.all[1].resume(last).is_err());
    party.heard.clear();
    party.sings(1, last);
    assert_eq!(party.heard, []);
    // Somebody whose ymd is another one does not get further.
    party.heard.clear();
    let time = 200;
    party.sings(1, Go { time, ..last });
    assert_eq!(party.heard, []);
    // It is only that turn, and only this time.
    party.orders(|host| host.skip(last.turn));
    let next = party.begin(2);
    party.sings(2, next);
    party.ends(2, next, Ended::Left);
    party.orders(State::start);
    party.heard.clear();
    let go = party.begin(1);
    party.sings(1, go);
    assert_eq!(party.heard.len(), 2);
}

/// F16: whoever closes what they hear is not made to hear it by who sings.
#[test]
fn what_somebody_closed_does_not_open_again_in_that_turn() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 1]);
    let first = party.begin(1);
    party.sings(1, first);
    party.all[2].closes_ears(first);
    party.heard.clear();
    party.sings(1, first);
    let again = party.begin(1);
    party.sings(1, again);
    party.ends(1, again, Ended::Failed);
    let other = party.begin(1);
    party.sings(1, other);
    let heard = |party: &Party, who| {
        party
            .heard
            .iter()
            .any(|(id, go)| *id == who && go.is_some())
    };
    assert!(heard(&party, 0) && !heard(&party, 2));
    // The next turn is another thing, although it is of the same person.
    party.ends(1, other, Ended::Left);
    let next = party.begin(1);
    party.sings(1, next);
    assert!(heard(&party, 2));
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
