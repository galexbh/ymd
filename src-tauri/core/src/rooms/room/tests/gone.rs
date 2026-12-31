//! What is seen in the table of whoever is no longer in the room.

use super::super::gone::GONE_MAX;
use super::super::turns::TURNS_MAX;
use super::party::{again, comes, Party};
use super::*;
use crate::rooms::say::{Gone, Person};
use crate::rooms::wire::SAID_MAX;
use pretty_assertions::assert_eq;

/// Whose each turn is: the number and the name.
fn whose(state: &State) -> Vec<(u16, &str)> {
    let turns = state.room().turns.iter();
    turns.map(|turn| (turn.who, &*turn.name)).collect()
}

/// Somebody calls with this card, and the host lets them in. Gives what they see.
pub fn comes_in(host: &mut State, id: u8, card: &Card) -> State {
    let (call, now) = (u32::from(id) + 40, host.now);
    host.knock(call, Some(card.clone()));
    host.answer(call, true).unwrap();
    let to_do = host.server(FromServer::Joined { id, call }, None, now);
    let mut guest = State::new("s".into(), None, card);
    guest.server(comes(id, &[0, id], &[]), None, now);
    let orders = to_do.into_iter().flat_map(|one| match one {
        Do::Tell(_, order) => vec![order],
        Do::Hand(_, song, texts) => {
            let parts = (0..).zip(texts.iter().cloned());
            let order = |(part, data)| Order::Part { song, part, data };
            parts.map(order).collect()
        }
        _ => Vec::new(),
    });
    for order in orders {
        for one in guest.ordered(HOST, order) {
            if let Do::Unpack(number, parts, ms) = one {
                guest.unpacked(number, Sheet::read(&parts.whole().unwrap(), ms));
            }
        }
    }
    guest
}

fn beto() -> Card {
    let id = "xolo-1".into();
    let character = Some(RoomCharacter { id, version: 2 });
    Card {
        character,
        ..card("Beto")
    }
}

/// F6 and F11: the server gives the numbers again when it loses the room, and what somebody did is still
/// theirs for everybody.
#[test]
fn nobody_sees_as_theirs_the_turn_of_who_left() {
    let mut party = Party::of(3);
    party.choose();
    let to_do = party.all[1].rename(&beto());
    party.does(1, to_do);
    party.play(&[1, 0, 2]);
    let go = party.begin(1);
    party.ends(1, go, Ended::Sung(GOOD));
    party.cut(0);
    party.server(0, again(0, &[0]));
    let mut host = party.all.swap_remove(0);
    assert_eq!(whose(&host), [(256, "Beto"), (0, "Ana"), (257, "Guest 2")]);
    // They have the number that Beto had, and another name later.
    let mut eva = comes_in(&mut host, 1, &card("Eva"));
    for order in [host.people(), host.table()] {
        eva.ordered(HOST, order);
    }
    for to_do in host.said(1, Said::Card(card("Eva María"))) {
        if let Do::Tell(_, order) = to_do {
            eva.ordered(HOST, order);
        }
    }
    for state in [&host, &eva] {
        assert_eq!(whose(state), [(256, "Beto"), (0, "Ana"), (257, "Guest 2")]);
        let turn = &state.room().turns[0];
        assert_eq!((turn.state, &turn.character), (Done, &beto().character));
        let mut people = state.room().people.iter();
        assert_eq!(people.find(|one| one.id == 1).unwrap().name, "Eva María");
    }
}

/// F11: the same when they left on their own, for whoever did not know them. Those who are here are what
/// they say themselves.
#[test]
fn whoever_comes_in_late_knows_who_left() {
    let mut party = Party::of(3);
    party.choose();
    party.play(&[2, 1, 0]);
    let go = party.begin(2);
    party.ends(2, go, Ended::Sung(GOOD));
    party.all.pop();
    for id in [0, 1] {
        party.server(id, FromServer::Left { id: 2 });
    }
    let to_do = party.all[1].rename(&beto());
    party.does(1, to_do);
    assert_eq!(
        party.table(),
        [(256, Done, Some(8420)), (1, Next, None), (0, Next, None)]
    );
    let late = comes_in(&mut party.all[0], 3, &card("Dani"));
    for state in party.all.iter().chain([&late]) {
        assert_eq!(whose(state), [(256, "Guest 2"), (1, "Beto"), (0, "Ana")]);
        assert_eq!(state.room().turns[1].character, beto().character);
    }
    // Of who is here, the host has nothing else to say.
    let told = party.all[0].tells_turns(ALL);
    let [Do::Tell(ALL, Order::Gone { gone }), Do::Tell(ALL, Order::Turns { .. })] = &told[..]
    else {
        panic!("who left goes first");
    };
    assert_eq!(gone.iter().map(|one| one.id).collect::<Vec<_>>(), [256]);
    // At the door again, they know as much as anybody.
    let mut late = late;
    late.server(FromServer::Wait, None, 0);
    assert!(late.gone.is_empty());
}

/// S7: it is of somebody else, as every card, and only the host says it.
#[test]
fn who_left_is_told_by_the_host_and_looked_at() {
    let gone = |id, name: &str, character: &str| Gone {
        id,
        name: name.into(),
        character: Some(RoomCharacter {
            id: character.into(),
            version: 1,
        }),
        left: None,
    };
    // Nobody is waited for longer than a place waits.
    let waited = |id, left| Gone {
        left: Some(left),
        ..gone(id, "Caro", "xolo-1")
    };
    let long = "a".repeat(300);
    let said = [
        gone(1, "Not Guest 1", "xolo-1"),
        // The host did not say yet who that is.
        gone(5, "Eva", "xolo-1"),
        gone(300, "Be\u{202e}to\n", "../../a"),
        gone(301, &long, "xolo-1"),
        waited(302, i64::MAX),
        waited(303, i64::MIN),
        waited(304, 92),
        // They have nothing to sing.
        waited(305, 92),
    ];
    let more = (306..400).map(|id| gone(id, "Eva", "xolo-1"));
    let gone: Vec<_> = said.into_iter().chain(more).collect();
    let turns = [1, 5, 300, 301, 302, 303, 304, 305, 399].map(|who| Turn {
        turn: who.into(),
        who,
        state: match who {
            302..=304 => TurnState::Next,
            _ => TurnState::Done,
        },
        points: None,
    });
    let table = Order::Turns {
        turns: turns.into(),
        difficulty: SingDifficulty::Normal,
        playing: true,
    };
    let mut party = Party::of(3);
    let guest = &mut party.all[2];
    guest.ordered(1, Order::Gone { gone: gone.clone() });
    assert!(guest.gone.is_empty());
    guest.ordered(HOST, Order::Gone { gone });
    assert_eq!(guest.gone.len(), GONE_MAX);
    guest.ordered(HOST, table);
    let names = [
        (1, "Guest 1"),
        (5, ""),
        (300, "Beto"),
        (301, &long[..40]),
        (302, "Caro"),
        (303, "Caro"),
        (304, "Caro"),
        (305, "Caro"),
        (399, ""),
    ];
    assert_eq!(whose(guest), names);
    let turns = guest.room().turns.iter();
    let has: Vec<_> = turns.map(|turn| turn.character.is_some()).collect();
    let yes = true;
    assert_eq!(has, [false, false, false, yes, yes, yes, yes, yes, false]);
    let people = guest.room().people.iter();
    let waits: Vec<_> = people
        .filter_map(|one| Some((one.id, one.away_until?)))
        .collect();
    assert_eq!(waits, [(302, 120_000), (303, 0), (304, 92_000)]);
}

/// S7: whatever they are called, each one fits in a message. Both in one would not.
#[test]
fn the_longest_table_fits() {
    let name = "🎤".repeat(40);
    let longest = Card {
        name: name.clone(),
        character: Some(RoomCharacter {
            id: "a".repeat(40),
            version: u32::MAX,
        }),
        ymd: String::new(),
    };
    assert!(trust::card(&longest) == longest);
    let mut party = Party::of(1);
    let host = &mut party.all[0];
    let turns = (0..TURNS_MAX).map(|n| crate::model::RoomTurn {
        turn: u32::MAX,
        who: u16::MAX - u16::try_from(n).unwrap(),
        name: name.clone(),
        character: longest.character.clone(),
        state: Done,
        score: Some(crate::model::SingScore {
            points: 10_000,
            hits: 100,
            last: None,
            best: Some(u32::MAX),
            record: false,
        }),
    });
    host.room.turns = turns.collect();
    // All of them could be waited for.
    let people = host.room.turns.iter().map(|turn| crate::model::RoomPerson {
        id: turn.who,
        name: name.clone(),
        character: None,
        away_until: Some(120_000),
        listens: false,
        muted: false,
        copy: RoomCopy::Ready,
    });
    host.room.people.extend(people);
    let told: Vec<_> = host.tells_turns(ALL).into_iter().collect();
    let sizes: Vec<_> = told
        .iter()
        .map(|one| match one {
            Do::Tell(_, order) => serde_json::to_vec(order).unwrap().len(),
            _ => panic!("the host tells it"),
        })
        .collect();
    let [gone, table] = sizes[..] else {
        panic!("there are two: {sizes:?}");
    };
    println!("{gone} and {table} of {SAID_MAX}");
    assert!(gone <= SAID_MAX && table <= SAID_MAX, "{gone} and {table}");
    // Also with the 7 who can leave a room.
    assert!(table + gone * 7 / GONE_MAX > SAID_MAX);
    // Nor do they make the people longer.
    let people = (0..8).map(|n| Person {
        id: 243 + n,
        name: name.clone(),
        character: longest.character.clone(),
    });
    let people = Order::People {
        people: people.collect(),
    };
    assert!(serde_json::to_vec(&people).unwrap().len() <= SAID_MAX);
}

/// «Otra vez» is with the same people, whatever their number is now, and with nobody in the place of
/// somebody else.
#[test]
fn whoever_came_back_sings_again() {
    let mut party = Party::of(4);
    party.choose();
    party.play(&[1, 2, 1, 0, 3]);
    party.orders(State::stop);
    party.cut(0);
    party.server(0, again(0, &[0]));
    let mut host = party.all.swap_remove(0);
    for (id, name) in [(1, "Eva"), (2, "Guest 1"), (3, "Guest 1"), (4, "Guest 3")] {
        comes_in(&mut host, id, &card(name));
    }
    host.start().unwrap();
    assert_eq!(
        whose(&host),
        [(2, "Guest 1"), (2, "Guest 1"), (0, "Ana"), (4, "Guest 3")]
    );
    // Nor is it for somebody with their name who was here already.
    host.stop().unwrap();
    host.server(FromServer::Left { id: 2 }, None, 0);
    comes_in(&mut host, 5, &card("Ana"));
    host.start().unwrap();
    assert_eq!(whose(&host), [(0, "Ana"), (4, "Guest 3")]);
}
