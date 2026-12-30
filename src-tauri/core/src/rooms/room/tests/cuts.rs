//! What the room is after somebody loses the connection, or the server loses the room.

use super::party::{again, comes, Party};
use super::*;
use pretty_assertions::assert_eq;

/// F1: nobody has to close the room to sing again. The server lost it while somebody sang.
#[test]
fn a_room_that_was_lost_while_they_sang_can_sing_again() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 2]);
    let go = party.begin(1);
    party.sings(1, go);
    party.cut(0);
    party.server(0, again(0, &[0]));
    let host = party.all[0].room();
    let states: Vec<_> = host.turns.iter().map(|turn| turn.state).collect();
    assert_eq!((states, host.playing), (vec![Left, Left], false));
    assert_eq!(party.singer, None);
    // «Otra vez» is of the same people, and they are others: there has to be a plan.
    let plan = party.all[0].plan(&[0], SingDifficulty::Hard);
    assert!(plan.is_ok());
    assert!(party.all[0].start().is_ok());
    assert!(party.all[0].room().playing);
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
    party.play(&[1]);
    party.begin(1);
}

/// The host loses the connection, and the server the room. Gives the host, who sings again.
fn starts_over(party: &mut Party) -> &mut State {
    party.cut(0);
    party.server(0, again(0, &[0]));
    &mut party.all[0]
}

/// Somebody calls with this name, and the host lets them in.
fn comes_back(host: &mut State, id: u8, name: &str) {
    let call = u32::from(id) + 40;
    host.knock(call, Some(card(name)));
    host.answer(call, true).unwrap();
    host.server(FromServer::Joined { id, call }, None, 0);
}

fn turns_of(host: &State) -> Vec<(u16, RoomTurnState)> {
    let turns = host.room().turns.iter();
    turns.map(|turn| (turn.who, turn.state)).collect()
}

/// F6: the server lost the room while the host sang. Whoever waited for their turn did not sing it, and
/// has it again once they are back.
#[test]
fn whoever_waited_for_their_turn_still_has_it() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[0, 1, 2, 1]);
    let go = party.begin(0);
    let host = starts_over(&mut party);
    assert_eq!(
        turns_of(host),
        [(0, Next), (256, Left), (257, Left), (256, Left)]
    );
    host.resume(go).unwrap();
    // They come in another order, so their numbers are others.
    comes_back(host, 1, "Guest 2");
    let turns = [(0, Singing), (256, Left), (1, Next), (256, Left)];
    assert_eq!(turns_of(host), turns);
    // Nobody else gets one, nor anybody twice.
    comes_back(host, 2, "Eva");
    comes_back(host, 3, "Guest 2");
    assert_eq!(turns_of(host), turns);
    comes_back(host, 4, "Guest 1");
    assert_eq!(
        turns_of(host),
        [(0, Singing), (4, Next), (1, Next), (4, Next)]
    );
    // If it happens once more, it is the same.
    host.lost();
    host.server(comes(0, &[0], &[]), None, 0);
    host.resume(go).unwrap();
    comes_back(host, 1, "Guest 1");
    assert_eq!(
        turns_of(host),
        [(0, Singing), (1, Next), (258, Left), (1, Next)]
    );
}

/// What somebody had begun is not given back, nor what its time went by of: it would stop who sings now.
#[test]
fn nobody_sings_twice_after_the_room_was_lost() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[1, 0, 2, 0, 2, 1]);
    let go = party.begin(1);
    party.sings(1, go);
    let host = starts_over(&mut party);
    let (go, _) = host.begin().unwrap();
    host.ends(go, Ended::Sung(GOOD));
    let (go, _) = host.begin().unwrap();
    comes_back(host, 1, "Guest 2");
    comes_back(host, 2, "Guest 1");
    assert_eq!(
        turns_of(host),
        [
            (256, Left),
            (0, Done),
            (257, Left),
            (0, Singing),
            (1, Next),
            (2, Next)
        ]
    );
    assert!(host.is_now(go));
    // Another table is another thing.
    host.lost();
    host.server(comes(0, &[0], &[]), None, 0);
    host.stop().unwrap();
    host.start().unwrap();
    comes_back(host, 1, "Guest 2");
    assert_eq!(turns_of(host), [(0, Next); 2]);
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
