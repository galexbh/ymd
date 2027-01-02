//! What goes wrong in the middle of a turn, and how everybody sings again after it.

use super::server::Server;
use super::ymd::{chooses, done, plays, together, Told, Ymd};
use pretty_assertions::assert_eq;
use std::time::Duration;
use ymd_core::model::{
    JobId, Room, RoomKnock, RoomPhase, RoomTurnState as Turn, SingDifficulty, SingOrder, SingPause,
    SingPhase, SingState, SoundCheckKind, SoundCheckRequest,
};

/// F1 and F6: Cloudflare can lose the room while somebody sings. Whoever sang is at the door, as if they
/// had just knocked, and the host is not left with a song that nobody sings.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_room_that_was_lost_while_they_sang_can_sing_again() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, item).await;
    beto.does("sing", "performs 200");
    plays(&all, &[1]).await;
    let song = beto.sings().await;
    ana.hears().await;
    server.forgets().await;
    beto.sung(&song, SingPhase::Ended).await;
    let waits = |room: &Room| room.phase == RoomPhase::Waiting;
    let door = beto.until("at the door", waits).await;
    assert_eq!((door.me, door.playing, door.ends_at), (0, false, 0));
    assert!(door.people.is_empty() && door.turns.is_empty() && door.song.is_none());
    let room = ana.until("a knock", |room| !room.knocks.is_empty()).await;
    assert!(room.playing && room.people[1].away_until.is_some());
    assert_eq!((room.turns[0].state, room.turns[0].who), (Turn::Next, 256));

    // They can get tired of waiting, and come back too late.
    beto.rooms.leave().await;
    let room = ana.until("it is over", |room| !room.playing).await;
    assert_eq!((room.turns[0].state, room.people.len()), (Turn::Left, 1));
    ana.until("nobody", |room| room.knocks.is_empty()).await;
    let invitation = ana.room().invitation.unwrap();
    beto.rooms.join(&invitation, beto.me()).await.unwrap();
    let room = ana.until("a knock", |room| !room.knocks.is_empty()).await;
    ana.rooms.answer(room.knocks[0].call, true).unwrap();
    for ymd in all {
        ymd.is_ready(2).await;
    }
    beto.does("sing", "performs 4000");
    ana.rooms.turns(&[1], SingDifficulty::Easy).unwrap();
    plays(&all, &[1]).await;
    let song = beto.sings().await;
    beto.sung(&song, SingPhase::Ended).await;
    done(&all, 0, Turn::Done).await;
    let over = |state: &SingState| state.remote && state.phase == SingPhase::Ended;
    assert!(!ana.states(over).is_empty());
}

/// F6: the same while the host sings. Whoever waited for their turn has another number once they are back,
/// and it is still their turn after that.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whoever_waited_for_their_turn_still_has_it() {
    let server = Server::new().await;
    let (ana, beto, caro) = (
        Ymd::new("Ana", &server),
        Ymd::new("Beto", &server),
        Ymd::new("Caro", &server),
    );
    let item = ana.has(1, 0);
    beto.has(1, 0);
    caro.has(1, 0);
    let all = [&ana, &beto, &caro];
    together(&all).await;
    chooses(&all, item).await;
    plays(&all, &[0, 2, 1]).await;
    ana.does("sing", "performs 500");
    let song = ana.sings().await;
    caro.hears().await;
    server.forgets().await;
    ana.sung(&song, SingPhase::Ended).await;
    // Caro comes first, so her number is the one that Beto had.
    assert_eq!(lets_in(&ana, &caro).await.me, 1);
    assert_eq!(lets_in(&ana, &beto).await.me, 2);
    for ymd in all {
        ymd.is_ready(3).await;
        let waits = |room: &Room| {
            let turns = room.turns.iter();
            let turns: Vec<_> = turns.map(|turn| (turn.who, turn.state)).collect();
            turns == [(0, Turn::Next), (1, Turn::Next), (2, Turn::Next)]
        };
        ymd.until("the three turns", waits).await;
    }
    ana.does("sing", "performs 4000");
    let song = ana.sings().await;
    ana.sung(&song, SingPhase::Ended).await;
    done(&all, 0, Turn::Done).await;
    caro.does("sing", "performs 4000");
    let song = caro.sings().await;
    beto.hears().await;
    caro.sung(&song, SingPhase::Ended).await;
    done(&all, 1, Turn::Done).await;
    assert_eq!(server.cuts(), [""; 0]);
}

/// F6: Ana sang, and Beto and Caro have to. The server loses the room, and the round goes on until
/// everybody sang or left.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_round_goes_on_while_somebody_has_to_sing() {
    let server = Server::new().await;
    let (ana, beto, caro) = (
        Ymd::new("Ana", &server),
        Ymd::new("Beto", &server),
        Ymd::new("Caro", &server),
    );
    goes_on_without_the_room([&ana, &beto, &caro], || server.forgets()).await;
    assert_eq!(server.cuts(), [""; 0]);
}

/// The host lets in who has that name.
async fn lets_in(host: &Ymd, guest: &Ymd) -> Room {
    let is = |knock: &RoomKnock| knock.name == guest.name;
    let room = host.until("a knock", |room| room.knocks.iter().any(is));
    let room = room.await;
    let call = room.knocks.iter().find(|knock| is(knock)).unwrap().call;
    host.rooms.answer(call, true).unwrap();
    guest.is_in().await
}

/// The same with any server that can `forget` the room.
pub async fn goes_on_without_the_room(all: [&Ymd; 3], forget: impl AsyncFnOnce()) {
    let [ana, beto, caro] = all;
    let item = ana.has(1, 0);
    beto.has(1, 0);
    caro.has(1, 0);
    together(&all).await;
    chooses(&all, item).await;
    plays(&all, &[0, 1, 2]).await;
    ana.does("sing", "performs 4000");
    let song = ana.sings().await;
    ana.sung(&song, SingPhase::Ended).await;
    done(&all, 0, Turn::Done).await;
    let points = ana.room().turns[0].score.clone();
    assert!(points.is_some());
    beto.does("sing", "performs 200");
    let song = beto.sings().await;
    ana.hears().await;
    forget().await;
    beto.sung(&song, SingPhase::Ended).await;
    let lost = |room: &Room| {
        let lost = room.people.iter().filter(|one| one.away_until.is_some());
        lost.count() == 2 && room.knocks.len() == 2
    };
    let room = ana.until("both are at the door", lost).await;
    assert!(room.playing);

    // Beto comes in, and sees how long Caro is still waited for.
    lets_in(ana, beto).await;
    let caro_of = |room: &Room| {
        let mut people = room.people.iter();
        people.find(|one| one.id > 255)?.away_until
    };
    let seen = beto.until("Caro is not here", |room| caro_of(room).is_some());
    let (seen, told) = (caro_of(&seen.await), caro_of(&ana.room()));
    assert!((seen.unwrap() - told.unwrap()).abs() < 1500);
    lets_in(ana, caro).await;
    for ymd in all {
        ymd.is_ready(3).await;
    }
    // It is still the turn of Beto, from the start.
    beto.does("sing", "performs 4000");
    let song = beto.sings().await;
    ana.hears().await;
    beto.sung(&song, SingPhase::Ended).await;
    done(&all, 1, Turn::Done).await;

    // Now it is of nobody but Caro, who leaves.
    caro.rooms.leave().await;
    done(&[ana, beto], 2, Turn::Left).await;
    let room = ana.until("it is over", |room| !room.playing).await;
    assert!(room.turns[0].score == points && room.turns[1].score.is_some());
}

/// F6 and F11: Beto sang, and then the server lost the room. Whoever comes in with the number that Beto
/// had does not see his turn as theirs.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nobody_sees_as_theirs_the_turn_of_who_left() {
    let server = Server::new().await;
    let (ana, beto, caro) = (
        Ymd::new("Ana", &server),
        Ymd::new("Beto", &server),
        Ymd::new("Caro", &server),
    );
    let item = ana.has(1, 0);
    beto.has(1, 0);
    caro.has(1, 0);
    let all = [&ana, &beto, &caro];
    together(&all).await;
    chooses(&all, item).await;
    plays(&all, &[1, 0]).await;
    beto.does("sing", "performs 4000");
    let song = beto.sings().await;
    beto.sung(&song, SingPhase::Ended).await;
    done(&all, 0, Turn::Done).await;
    beto.rooms.leave().await;
    server.forgets().await;
    let room = ana.until("a knock", |room| !room.knocks.is_empty()).await;
    ana.rooms.answer(room.knocks[0].call, true).unwrap();
    assert_eq!(caro.is_in().await.me, 1);
    for ymd in [&ana, &caro] {
        let is_all = |room: &Room| (room.turns.len(), room.people.len()) == (2, 2);
        let room = ymd.until("the table", is_all).await;
        assert_eq!((room.turns[0].who, &*room.turns[0].name), (256, "Beto"));
        assert_eq!(room.turns[0].state, Turn::Done);
        assert_eq!((room.turns[1].who, &*room.turns[1].name), (0, "Ana"));
        assert_eq!(room.people[1].name, "Caro");
    }
    assert_eq!(server.cuts(), [""; 0]);
}

/// How each one sees the first turn.
fn first(all: &[&Ymd]) -> Vec<Turn> {
    all.iter().map(|ymd| ymd.room().turns[0].state).collect()
}

impl Ymd {
    /// Sings some of the song, and leaves it in pause until its program closes. Gives how it was.
    async fn rests(&self) -> SingState {
        let argv = self.path("argv");
        self.does("sing", &format!("argv {argv}\nperforms 500 300"));
        let song = self.sings().await;
        let own = |state: &SingState| state.run_id == song.run_id;
        let points = |state: &SingState| state.score.as_ref().is_some_and(|s| s.points > 0);
        self.sees(|state| own(state) && state.ms > 5000 && points(state))
            .await;
        assert!(self.order(&song, SingOrder::Pause));
        let closed = self.sung(&song, SingPhase::Ended).await;
        assert_eq!(closed.why, Some(SingPause::Silence));
        assert!(!closed.microphone);
        closed
    }
}

/// F6: a long pause closes the program, as when somebody sings alone. The turn is still theirs, with
/// its points, and it goes on where it was: also for whoever hears it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_long_pause_does_not_lose_the_turn() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, item).await;
    plays(&all, &[1, 0]).await;
    let closed = beto.rests().await;
    let heard = ana.sees(|state| state.remote).await;
    let turn = ana.room().turns[0].turn;
    let waits = |state: &SingState| state.remote && state.why == Some(SingPause::Asked);
    ana.sees(waits).await;
    // Nothing happens by itself.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(first(&all), [Turn::Singing, Turn::Singing]);
    assert_eq!(ana.room().turns[0].turn, turn);

    beto.does("sing", "performs 2000");
    let song = beto.sings().await;
    assert_eq!(song.ms, closed.ms);
    let points = |state: &SingState| state.score.as_ref().map(|score| (score.points, score.hits));
    assert_eq!(points(&song), points(&closed));
    let over = beto.sung(&song, SingPhase::Ended).await;
    let points = done(&all, 0, Turn::Done).await;
    assert!(points > 9000, "{points}");
    assert_eq!(over.score.map(|score| score.points), Some(points));
    // They heard it in one piece.
    let runs = ana.states(|state| state.remote && state.run_id != heard.run_id);
    assert_eq!(runs.len(), 0);
    let ends = |state: &SingState| state.run_id == heard.run_id && state.phase == SingPhase::Ended;
    assert_eq!(
        ana.sees(ends).await.score.map(|score| score.points),
        Some(points)
    );
}

/// A turn that waits goes on as it began, whatever is chosen meanwhile, and the next
/// one is as it was chosen last. Whoever hears it has nothing to choose.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_turn_goes_on_with_its_noise_or_without_it() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, item).await;
    let noting = |who: &Ymd, does: &str| format!("argv {}\n{does}", who.path("argv"));
    ana.does("hear", &noting(&ana, "follows"));
    plays(&all, &[1, 1]).await;
    let closed = beto.rests().await;
    beto.does("sing", &noting(&beto, "performs 500"));
    let song = beto.begins_with(false).await.unwrap();
    assert_eq!(song.ms, closed.ms);
    beto.sung(&song, SingPhase::Paused).await;
    beto.order(&song, SingOrder::Play { microphone: true });
    beto.sung(&song, SingPhase::Playing).await;
    // The same when it is the connection that was lost.
    server.cut(1).await;
    beto.sung(&song, SingPhase::Ended).await;
    beto.is_in().await;
    beto.does("sing", &noting(&beto, "performs 4000"));
    let song = beto.begins_with(false).await.unwrap();
    assert!(song.ms >= closed.ms);
    beto.sung(&song, SingPhase::Paused).await;
    beto.order(&song, SingOrder::Play { microphone: true });
    beto.sung(&song, SingPhase::Ended).await;
    done(&all, 0, Turn::Done).await;
    let song = beto.begins_with(false).await.unwrap();
    beto.sung(&song, SingPhase::Paused).await;
    let argv = |who: &Ymd| std::fs::read_to_string(who.path("argv")).unwrap();
    let all = argv(&beto);
    let clean = all.lines().map(|argv| {
        let argv: Vec<String> = serde_json::from_str(argv).unwrap();
        argv[argv.iter().position(|arg| arg == "--clean").unwrap() + 1].clone()
    });
    assert_eq!(clean.collect::<Vec<_>>(), ["1", "1", "1", "0"]);
    assert!(!argv(&ana).contains("--clean"));
}

/// Nobody waits for ever for who does not come back, and what is no longer their turn does not go on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_long_pause_can_be_skipped_or_cut() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, item).await;
    plays(&all, &[1, 0]).await;
    let closed = beto.rests().await;
    let folders = std::fs::read_dir(beto.env.root.join("karaoke")).unwrap();
    let folders = folders.map(|folder| folder.unwrap().file_name().into_string().unwrap());
    let folders: Vec<JobId> = folders.filter_map(|name| name.parse().ok()).collect();
    let waits = || {
        let mut folders = folders.iter();
        folders.any(|folder| beto.karaoke.waits(&closed.run_id, folder))
    };
    assert!(waits());
    // Without a connection it still waits, as with the song open.
    server.cut(1).await;
    ana.until("again", |room| room.turns[0].state == Turn::Next)
        .await;
    beto.is_in().await;
    beto.until("again", |room| room.turns[0].state == Turn::Next)
        .await;
    assert!(waits());
    let song = beto.sings().await;
    assert_eq!(song.ms, closed.ms);
    assert!(beto.order(&song, SingOrder::Pause));
    beto.sung(&song, SingPhase::Ended).await;
    assert_eq!(first(&all), [Turn::Singing, Turn::Singing]);
    ana.rooms.skip(ana.room().turns[0].turn).unwrap();
    done(&all, 0, Turn::Left).await;
    assert!(!waits());
    assert!(beto.begins().await.is_err());
    // And the next one sings.
    ana.sings().await;
    beto.hears().await;
}

/// F6: the cut can come between two places of the song that the program tells. What was sung since the
/// last one counts, and the window sees the same points when they go on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_was_sung_until_the_cut_counts() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, item).await;
    plays(&all, &[1]).await;
    let script = [
        r#"{"type":"ready","protocol":1}"#,
        "until play",
        r#"{"type":"playing","ms":0,"microphone":true}"#,
        "voice 1000 3000 57.1 0.6",
        r#"{"type":"playing","ms":3100,"microphone":true}"#,
        "voice 3100 4900 57.1 0.6",
        "orders",
    ];
    beto.does("sing", &script.join("\n"));
    let song = beto.sings().await;
    let points = |state: &SingState| state.score.as_ref().map_or(0, |score| score.points);
    let told = beto.sees(|state| state.ms == 3100).await;
    assert!(points(&told) > 0);
    let last = |told: &Told| matches!(told, Told::Voice(voice) if voice.ms > 4860);
    while !beto.told().iter().any(last) {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    server.cut(1).await;
    let closed = beto.sung(&song, SingPhase::Ended).await;
    assert!(points(&closed) > points(&told), "{closed:?}");
    beto.is_in().await;
    beto.does("sing", "performs 4000");
    let song = beto.begins().await.unwrap();
    assert_eq!((song.ms, points(&song)), (3100, points(&closed)));
}

/// F6: whoever tries their microphone before going on still has their place and their points: it is what
/// the window does right before a turn.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn to_try_a_microphone_does_not_lose_the_place() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, item).await;
    plays(&all, &[1]).await;
    beto.does("sing", "performs 500");
    let song = beto.sings().await;
    let points = |state: &SingState| state.score.as_ref().map_or(0, |score| score.points);
    let sung = |state: &SingState| state.run_id == song.run_id && points(state) > 0;
    beto.sees(sung).await;
    server.cut(1).await;
    let closed = beto.sung(&song, SingPhase::Ended).await;
    beto.is_in().await;
    let microphone = SoundCheckRequest {
        kind: SoundCheckKind::Level,
        microphone: Some("usb".into()),
        clean: true,
    };
    beto.karaoke.check(microphone).await.unwrap();
    let song = beto.sings().await;
    assert_eq!((song.ms, points(&song)), (closed.ms, points(&closed)));
}

/// F6: the connection can be lost while the song opens. It waits too: nobody sings without knowing that
/// there is no way to the others.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_song_that_was_opening_waits_too() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, item).await;
    beto.does("sing", "performs 4000");
    plays(&all, &[1]).await;
    server.is_down(true);
    // They begin before their ymd knows of it.
    server.cut(1).await;
    let opened = beto.begins().await.map(|song| song.phase);
    beto.until("lost", |room| room.phase == RoomPhase::Lost)
        .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let last = beto.states(|state| !state.remote).pop();
    let is_closed = last.is_none_or(|last| last.phase == SingPhase::Ended);
    assert!(is_closed, "{opened:?}");
    server.is_down(false);
    beto.is_in().await;
    let song = beto.sings().await;
    for ymd in all {
        ymd.until("they sing", |room| room.turns[0].state == Turn::Singing)
            .await;
    }
    beto.sung(&song, SingPhase::Ended).await;
    done(&all, 0, Turn::Done).await;
}

/// F5: whoever hears is not told that something is wrong while «3, 2, 1» goes by. Only of a voice that
/// was heard, and no longer comes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_voice_that_did_not_begin_is_not_a_lost_one() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    // The place where the own copy begins is not that of the song.
    let item = beto.has(1, 730);
    ana.has(1, 0);
    let all = [&beto, &ana];
    together(&all).await;
    chooses(&all, item).await;
    ana.does("sing", "performs 200");
    plays(&all, &[1]).await;
    let song = ana.begins().await.unwrap();
    beto.sees(|state| state.remote).await;
    tokio::time::sleep(Duration::from_millis(1000)).await;
    let phases = |ymd: &Ymd| -> Vec<_> {
        let states = ymd.states(|state| state.remote).into_iter();
        states.map(|state| (state.phase, state.why)).collect()
    };
    assert!(phases(&beto)
        .iter()
        .all(|how| *how == (SingPhase::Loading, None)));
    ana.order(&song, SingOrder::Play { microphone: true });
    beto.hears().await;
    let how = phases(&beto);
    let begins = how
        .iter()
        .position(|(phase, _)| *phase == SingPhase::Playing);
    let before = &how[..begins.unwrap()];
    assert!(
        before.iter().all(|how| *how == (SingPhase::Loading, None)),
        "{before:?}"
    );
    server.is_dumb(true);
    let lost = |state: &SingState| state.remote && state.why == Some(SingPause::Waiting);
    beto.sees(lost).await;
    assert_eq!(
        phases(&beto).pop(),
        Some((SingPhase::Paused, Some(SingPause::Waiting)))
    );
    server.is_dumb(false);
}
