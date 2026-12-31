//! What the room is after somebody loses the connection, or the server loses the room.

use super::gone::comes_in;
use super::party::{again, comes, Party};
use super::*;
use pretty_assertions::assert_eq;

/// F1: nobody has to close the room to sing again. The server lost it while somebody sang, and nobody
/// comes back.
#[test]
fn a_room_that_was_lost_while_they_sang_can_sing_again() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 2]);
    let go = party.begin(1);
    party.sings(1, go);
    let host = starts_over(&mut party);
    assert_eq!(turns_of(host), [(256, Next), (257, Next)]);
    host.stop().unwrap();
    assert_eq!(turns_of(host), [(256, Left), (257, Left)]);
    assert_eq!((host.room().playing, host.room().people.len()), (false, 1));
    // «Otra vez» is of the same people, and they are not here: there has to be a plan.
    assert!(host.start().is_err());
    host.plan(&[0], SingDifficulty::Hard).unwrap();
    host.start().unwrap();
    assert!(host.room().playing);
}

/// The same if whoever has the turn left while the host had no connection.
#[test]
fn who_left_while_the_host_was_away_is_no_turn() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[0, 2]);
    let go = party.begin(0);
    party.ends(0, go, Ended::Sung(GOOD));
    let go = party.begin(2);
    party.sings(2, go);
    party.cut(0);
    party.server(1, FromServer::Left { id: 2 });
    party.all.pop();
    party.comes_back(0);
    assert_eq!(party.table(), [(0, Done, Some(8420)), (256, Left, None)]);
    for state in &party.all {
        assert!(!state.room().playing);
    }
    // «Otra vez», with who is still there.
    party.orders(State::start);
    assert_eq!(party.table(), [(0, Next, None)]);
}

/// A table with nobody to sing is over, whoever says that it is not.
#[test]
fn a_table_that_is_over_is_not_played() {
    let mut party = Party::of(2);
    party.choose();
    let turn = |state| Turn {
        turn: 9,
        who: 1,
        state,
        points: None,
    };
    let table = |state| Order::Turns {
        turns: vec![turn(state)],
        difficulty: SingDifficulty::Normal,
        playing: true,
    };
    party.all[1].ordered(HOST, table(TurnState::Next));
    assert!(party.all[1].room().playing);
    party.all[1].ordered(HOST, table(TurnState::Left));
    assert!(!party.all[1].room().playing);
}

/// F6: the server lost the room, and whoever was in it is at its door as anybody who knocks.
#[test]
fn who_is_at_the_door_again_is_as_who_just_knocked() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 2]);
    let go = party.begin(1);
    party.sings(1, go);
    party.all[2].mute(true);
    party.cut(2);
    party.heard.clear();
    party.server(2, FromServer::Wait);
    let mut new = State::new("s".into(), None, &card("Guest 2"));
    new.server(FromServer::Wait, None, 0);
    new.mute(true);
    let mut expected = new.room().clone();
    expected.room_id = party.all[2].room().room_id;
    assert!(party.all[2].room() == &expected);
    assert_eq!(party.heard, [(2, None)], "nothing sounds");
    assert!(party.all[2].song().is_none());
    assert!(party.all[2].begin().is_err());

    // Inside again, with another number, the same song is the one that they had.
    party.cut = None;
    party.server(0, again(0, &[0]));
    party.all.swap(1, 2);
    party.all.pop();
    let to_do = party.all[0].knock(30, Some(card("Guest 2")));
    party.does(0, to_do);
    let to_do = party.all[1].server(again(1, &[0, 1]), None, 0);
    party.server(0, FromServer::Joined { id: 1, call: 30 });
    party.does(1, to_do);
    let guest = party.all[1].room();
    let song = guest.song.as_ref().unwrap();
    assert_eq!(
        (song.item_id, guest.people[1].copy),
        (Some(7), RoomCopy::Ready)
    );
    assert_eq!(party.all[0].room().people[1].copy, RoomCopy::Ready);
    // It was their turn.
    party.orders(State::stop);
    party.play(&[1]);
    party.begin(1);
}

/// Somebody calls with this name, and the host lets them in. Gives what they see.
fn comes_back(host: &mut State, id: u8, name: &str) -> State {
    comes_in(host, id, &card(name))
}

/// The host loses the connection, and the server the room. Gives the host.
fn starts_over(party: &mut Party) -> &mut State {
    party.cut(0);
    party.server(0, again(0, &[0]));
    &mut party.all[0]
}

fn beat(points: u32) -> Beat {
    Beat {
        ms: 1000,
        points,
        ..Beat::default()
    }
}

fn turns_of(host: &State) -> Vec<(u16, RoomTurnState)> {
    let turns = host.room().turns.iter();
    turns.map(|turn| (turn.who, turn.state)).collect()
}

/// F6: the server lost the room. Whoever waited for their turn is waited for, as anybody who loses the
/// connection, and has it once they are back.
#[test]
fn whoever_waited_for_their_turn_still_has_it() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[0, 1, 2, 1]);
    let go = party.begin(0);
    let host = starts_over(&mut party);
    let turns = [(0, Next), (256, Next), (257, Next), (256, Next)];
    assert_eq!(turns_of(host), turns);
    host.resume(go).unwrap();
    // They come in another order, so their numbers are others.
    comes_back(host, 1, "Guest 2");
    let turns = [(0, Singing), (256, Next), (1, Next), (256, Next)];
    assert_eq!(turns_of(host), turns);
    // Nobody else gets one, nor anybody twice.
    comes_back(host, 2, "Eva");
    comes_back(host, 3, "Guest 2");
    assert_eq!(turns_of(host), turns);
    comes_back(host, 4, "Guest 1");
    let turns = [(0, Singing), (4, Next), (1, Next), (4, Next)];
    assert_eq!(turns_of(host), turns);
    assert!(host.waits_until().is_none());
    // If it happens once more, it is the same.
    host.lost();
    host.server(comes(0, &[0], &[]), None, 0);
    host.resume(go).unwrap();
    comes_back(host, 1, "Guest 1");
    let turns = [(0, Singing), (1, Next), (258, Next), (1, Next)];
    assert_eq!(turns_of(host), turns);
}

/// F6: the host sang already, somebody sings and another one waits. The round goes on without anybody
/// here who has to sing, and nothing of what was done is lost.
#[test]
fn a_round_goes_on_while_somebody_has_to_sing() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[0, 1, 2]);
    let go = party.begin(0);
    party.ends(0, go, Ended::Sung(GOOD));
    let go = party.begin(1);
    party.sings(1, go);
    party.cut(0);
    let to_do = party.all[0].server(again(0, &[0]), None, 7000);
    assert!(to_do
        .iter()
        .any(|one| matches!(one, Do::Ask(ToServer::Singer { id: None }))));
    let host = &mut party.all[0];
    assert!(host.room().playing);
    assert_eq!(turns_of(host), [(0, Done), (256, Next), (257, Next)]);
    assert_eq!(host.room().turns[0].score.as_ref().unwrap().points, 8420);
    let away = |state: &State| -> Vec<_> {
        let people = state.room().people.iter();
        let mut away: Vec<_> = people.map(|one| (one.id, one.away_until)).collect();
        away.sort_unstable();
        away
    };
    let both = [(0, None), (256, Some(127_000)), (257, Some(127_000))];
    assert_eq!(away(host), both);

    // Beto comes back, and it is his turn again, from the start. What he did in the other room is of
    // another number.
    let before = go;
    host.at(37_000);
    let mut beto = comes_back(host, 1, "Guest 1");
    assert_eq!(turns_of(host), [(0, Done), (1, Next), (257, Next)]);
    assert_eq!(host.singer, Some(1));
    for state in [&*host, &beto] {
        assert_eq!(away(state), [(0, None), (1, None), (257, Some(127_000))]);
        assert_eq!(turns_of(state), [(0, Done), (1, Next), (257, Next)]);
        assert!(state.room().playing);
    }
    assert_eq!(host.sang(1, before.turn, GOOD).len(), 0);
    beto.copy(1, RoomCopy::Ready, Some(7), None);
    let (go, _) = beto.begin().unwrap();
    assert_ne!(go.turn, before.turn);
    host.beat(1, go, beat(10));
    assert_eq!(turns_of(host), [(0, Done), (1, Singing), (257, Next)]);
    host.sang(1, go.turn, GOOD);

    // Caro does not, and the round is over as any other.
    assert_eq!(host.waits_until(), Some(127_000));
    assert_eq!(host.at(126_999).gives_up().len(), 0);
    assert!(host.room().playing);
    let to_do = host.at(127_000).gives_up();
    for one in to_do {
        if let Do::Tell(ALL, order) = one {
            beto.ordered(HOST, order);
        }
    }
    for state in [&*host, &beto] {
        assert_eq!(turns_of(state), [(0, Done), (1, Done), (257, Left)]);
        assert_eq!(away(state), [(0, None), (1, None)]);
        assert!(!state.room().playing);
        assert_eq!(state.room().turns[2].name, "Guest 2");
    }
    assert_eq!(host.waits_until(), None);
}

/// The host does not have to wait for them.
#[test]
fn who_is_waited_for_can_be_skipped_or_put_out() {
    let mut party = Party::of(4);
    party.choose();
    party.play(&[1, 2, 3, 0]);
    let host = starts_over(&mut party);
    let turn = host.room().turns[0].turn;
    host.skip(turn).unwrap();
    assert_eq!(host.room().people.len(), 3);
    let door = Door::fresh().unwrap();
    let to_do = host.put_out(257, &door, "new".into()).unwrap();
    assert!(matches!(&to_do[0], Do::Ask(ToServer::Open { door: said }) if said == door.text()));
    assert_eq!(host.room().invitation.as_deref(), Some("new"));
    assert!(host.put_out(257, &door, "new".into()).is_err());
    let turns = [(256, Left), (257, Left), (258, Next), (0, Next)];
    assert_eq!(turns_of(host), turns);
    host.gives_up();
    assert_eq!(turns_of(host), turns, "there is time left");
    host.at(120_000).gives_up();
    assert_eq!(host.room().people.len(), 1);
    // Whoever is here is next.
    assert!(host.begin().is_ok());
}

/// Whoever sang keeps their points once they are back, but not a turn whose time went by. To come back
/// again and again does not begin a turn without end.
#[test]
fn nobody_sings_twice_after_the_room_was_lost() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 2, 1]);
    let go = party.begin(1);
    party.ends(1, go, Ended::Sung(GOOD));
    let host = starts_over(&mut party);
    let turn = host.room().turns[1].turn;
    host.skip(turn).unwrap();
    comes_back(host, 1, "Guest 2");
    comes_back(host, 2, "Guest 1");
    assert_eq!(turns_of(host), [(2, Done), (1, Left), (2, Next)]);
    let mut begun = 0;
    for n in 0..20 {
        let turn = host.room().turns[2].turn;
        let who = u8::try_from(host.room().turns[2].who).unwrap();
        let heard = host.beat(who, Go { turn, time: 1 }, beat(10));
        begun += heard
            .iter()
            .filter(|one| matches!(one, Do::Hear(..)))
            .count();
        host.lost();
        // Each time with another place in the server.
        let place = [comes(0, &[0], &[]), again(0, &[0])];
        let place = place.into_iter().nth(n % 2).unwrap();
        host.server(place, None, 0);
        comes_back(host, 1, "Guest 1");
        assert_eq!(turns_of(host)[0], (1, Done));
    }
    assert_eq!(begun, 10);
    // Another table is another thing.
    host.stop().unwrap();
    host.lost();
    host.server(comes(0, &[0], &[]), None, 0);
    comes_back(host, 1, "Guest 1");
    host.start().unwrap();
    assert_eq!(turns_of(host), [(1, Next); 2]);
}

/// F11: whoever comes in while who sings has no connection did not hear them, and sees what they had.
#[test]
fn what_they_had_when_they_lost_the_connection_is_seen() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 2]);
    let go = party.begin(1);
    party.sings(1, go);
    party.cut(1);
    for id in [0, 2] {
        party.server(id, FromServer::Away { id: 1 });
    }
    let late = comes_back(&mut party.all[0], 3, "Eva");
    for state in [&party.all[0], &party.all[2], &late] {
        let turn = &state.room().turns[0];
        let points = turn.score.as_ref().map(|score| score.points);
        assert_eq!((turn.state, points), (Next, Some(10)));
    }
    // From the start they have nothing.
    let host = &mut party.all[0];
    host.server(FromServer::Back { id: 1 }, None, 0);
    host.beat(1, go, beat(20));
    let turn = go.turn;
    host.said(1, Said::Stopped { turn, again: true });
    assert!(host.room().turns[0].score.is_none());
}

/// Between coming in again and hearing which song it is, there is none: nobody has it ready.
#[test]
fn nobody_is_ready_before_there_is_a_song() {
    let mut party = Party::of(2);
    party.choose();
    party.cut(1);
    let copies = |state: &State| -> Vec<_> {
        let people = state.room().people.iter();
        people.map(|person| person.copy).collect()
    };
    let [host, guest] = &mut party.all[..] else {
        panic!("there are two");
    };
    guest.server(FromServer::Wait, None, 0);
    guest.server(again(1, &[0, 1]), None, 0);
    assert_eq!(copies(guest), [RoomCopy::Missing]);
    guest.ordered(HOST, host.people());
    let copy = Said::Copy {
        song: 1,
        state: say::Copy::Ready,
        progress: None,
    };
    guest.said(HOST, copy);
    assert!(guest.room().song.is_none());
    assert_eq!(copies(guest), [RoomCopy::Missing; 2]);
    // It is the one that they had.
    guest.ordered(HOST, host.song_now());
    assert!(guest.room().song.is_some());
    assert_eq!(copies(guest), [RoomCopy::Ready; 2]);
}

/// The door is only for who comes in: a server cannot leave the host out of their room.
#[test]
fn the_host_is_never_at_the_door() {
    let mut party = Party::of(2);
    party.choose();
    party.server(0, FromServer::Wait);
    assert_eq!(party.all[0].room().phase, RoomPhase::In);
    assert_eq!(party.all[0].room().people.len(), 2);
}
