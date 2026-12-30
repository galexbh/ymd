//! What each one sees of the others.

use super::party::{comes, Party};
use super::*;
use pretty_assertions::assert_eq;

/// The results are of who sang, also once they are gone.
#[test]
fn whoever_leaves_keeps_their_character() {
    let mut party = Party::of(3);
    party.choose();
    let mut beto = card("Beto");
    beto.character = Some(RoomCharacter {
        id: "xolo-1".into(),
        version: 2,
    });
    let to_do = party.all[2].rename(&beto);
    party.does(2, to_do);
    party.play(&[2, 1]);
    // They can change it while the others sing.
    beto.character = Some(RoomCharacter {
        id: "luna-3".into(),
        version: 1,
    });
    let to_do = party.all[2].rename(&beto);
    party.does(2, to_do);
    let go = party.begin(2);
    party.ends(2, go, Ended::Sung(GOOD));
    party.all.pop();
    for id in [1, 0] {
        party.server(id, FromServer::Left { id: 2 });
    }
    let go = party.begin(1);
    party.ends(1, go, Ended::Sung(GOOD));
    for state in &party.all {
        let room = state.room();
        assert_eq!(room.people.len(), 2);
        let turn = &room.turns[0];
        assert_eq!((&*turn.name, &turn.character), ("Beto", &beto.character));
        assert_eq!(room.turns[1].character, None);
    }
}

/// F5: who does not want to be heard says so, and nobody takes their silence for a fault.
#[test]
fn everybody_knows_who_is_not_heard() {
    let muted = |state: &State| -> Vec<_> {
        let people = state.room().people.iter();
        people.map(|person| person.muted).collect()
    };
    let mut party = Party::of(2);
    let to_do = party.all[1].mute(true);
    party.does(1, to_do);
    assert!(party.all[1].room().muted && !party.all[0].room().muted);
    // Also whoever comes later.
    party.joins();
    for state in &party.all {
        assert_eq!(muted(state), [false, true, false]);
    }
    // And whoever was not there when they changed their mind.
    party.cut(0);
    let to_do = party.all[1].mute(false);
    party.does(1, to_do);
    party.comes_back(0);
    for state in &party.all {
        assert_eq!(muted(state), [false, false, false]);
    }
    // It is theirs at the door too.
    let to_do = party.all[2].mute(true);
    party.does(2, to_do);
    party.server(2, FromServer::Wait);
    party.server(2, party::again(2, &[0, 1, 2]));
    assert!(party.all[2]
        .room()
        .people
        .iter()
        .any(|person| person.id == 2 && person.muted));
}

/// Nothing comes from the server for a while: whoever sings knows it, and it is not to lose it.
#[test]
fn whoever_is_not_heard_for_now_goes_on() {
    let mut party = Party::of(2);
    party.choose();
    party.play(&[1]);
    let go = party.begin(1);
    party.sings(1, go);
    let to_do = party.all[1].quiet(true);
    assert!(to_do.is_empty());
    let room = party.all[1].room();
    assert!(room.unheard && room.phase == RoomPhase::In);
    assert!(party.all[1].is_now(go));
    party.all[1].quiet(false);
    assert!(!party.all[1].room().unheard);
    // Without a connection, that is what there is to know.
    party.all[1].quiet(true);
    party.cut(1);
    assert!(!party.all[1].room().unheard);
}

/// F6: whoever comes in late sees the same time as the others for who lost the connection. The server
/// says it, so it is never more than what it can be.
#[test]
fn how_long_a_place_waits_is_the_same_for_everybody() {
    let mut party = Party::of(3);
    let until = |state: &State| -> Vec<_> {
        let people = state.room().people.iter();
        people.map(|person| person.away_until).collect()
    };
    party.all[0].server(FromServer::Away { id: 1 }, None, 5000);
    assert_eq!(until(&party.all[0]), [None, Some(125_000), None]);
    // 28 seconds later.
    let late = |left: i64| {
        let mut late = State::new("s".into(), None, &card("Eva"));
        late.server(comes(3, &[0, 1, 2, 3], &[(1, left)]), None, 33_000);
        late.ordered(HOST, party.all[0].people());
        until(&late)
    };
    assert_eq!(late(92), [None, Some(125_000), None]);
    assert_eq!(late(0), [None, Some(33_000), None]);
    assert_eq!(late(-7), late(0));
    assert_eq!(late(i64::MIN), late(0));
    assert_eq!(late(i64::MAX), late(120));
}
