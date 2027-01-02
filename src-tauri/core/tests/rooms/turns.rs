//! Singing by turns: who sings, who hears them and what goes from one to the others.

use super::own::own;
use super::server::Server;
use super::ymd::{chooses, done, notes, plays, together, Told, Ymd};
use pretty_assertions::assert_eq;
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use ymd_core::karaoke::share::Beat;
use ymd_core::model::{
    ErrorCode, Room, RoomCopy, RoomPhase, RoomTurnState as Turn, SingDifficulty, SingOrder,
    SingPause, SingPhase, SingState, SongKey, SoundCheckKind, SoundCheckRequest,
};
use ymd_core::rooms::beat;
use ymd_core::rooms::invite::Invitation;
use ymd_core::rooms::parts::Parts;
use ymd_core::rooms::seal::{Opener, RoomKey};
use ymd_core::rooms::wire::{self, Channel};

const NORMAL: SingDifficulty = SingDifficulty::Normal;

/// Everything that went through the server, as whoever has the invitation can read it.
struct Read {
    /// Who said it, what and when.
    said: Vec<(u8, Value, Instant)>,
    beats: Vec<(u8, Beat, Instant)>,
}

fn read(server: &Server, invitation: &str) -> Read {
    let invitation = Invitation::parse(invitation).unwrap();
    let mut opener = Opener::new(RoomKey::new(&invitation.room, &invitation.secret));
    let mut read = Read {
        said: Vec::new(),
        beats: Vec::new(),
    };
    for passed in server.passed() {
        let (Some(from), Some(mut sealed)) = (passed.from, passed.sealed) else {
            continue;
        };
        // As the server hands it: with who says it in the place of who it is for.
        sealed[1] = from;
        let (channel, _, sealed) = wire::read(&sealed).unwrap();
        let plain = opener.open(channel, from, sealed).expect("it opens");
        if channel == Channel::Voice {
            let (_, beat) = beat::read(&plain).unwrap();
            read.beats.push((from, beat, passed.at));
        } else {
            let said = serde_json::from_slice(&plain).unwrap();
            read.said.push((from, said, passed.at));
        }
    }
    read
}

fn turns(room: &Room) -> Vec<(u16, Turn)> {
    let turns = room.turns.iter();
    turns.map(|turn| (turn.who, turn.state)).collect()
}

/// Everybody has the song and the turns are those.
/// The whole of it: two sing by turns, with copies that do not begin at the same time, and everybody
/// hears them and sees the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn everybody_hears_who_sings() {
    let server = Server::new().await;
    let (ana, beto, caro) = (
        Ymd::new("Ana", &server),
        Ymd::new("Beto", &server),
        Ymd::new("Caro", &server),
    );
    let item = ana.has(1, 0);
    // Theirs begins three quarters of a second later.
    beto.has(1, 730);
    caro.has(1, 0);
    let all = [&ana, &beto, &caro];
    together(&all).await;
    chooses(&all, item).await;
    let sheet = beto.rooms.sheet().await.unwrap();
    assert!((sheet.lines[0].start as i64 - 1730).abs() <= 20);
    assert_eq!(ana.rooms.sheet().await.unwrap().lines[0].start, 1000);
    plays(&all, &[1, 0]).await;

    let song = beto.sings().await;
    let mut heard = Vec::new();
    for ymd in [&ana, &caro] {
        let state = ymd.hears().await;
        assert!(state.item_id == 1 && !state.microphone);
        heard.push((ymd, state.run_id));
    }
    let over = beto.sung(&song, SingPhase::Ended).await;
    let points = done(&all, 0, Turn::Done).await;
    assert!(points > 9000, "{points}");
    assert_eq!(over.score.as_ref().map(|score| score.points), Some(points));
    for (ymd, run) in heard {
        let ends = |state: &SingState| state.run_id == run && state.phase == SingPhase::Ended;
        let last = ymd.sees(ends).await;
        let (theirs, its) = (last.score.unwrap(), over.score.clone().unwrap());
        assert_eq!((theirs.points, theirs.hits), (its.points, its.hits));
        assert_eq!((theirs.last, theirs.best), (its.last, its.best));
        // Each line was told once and in order, and nothing before it was heard.
        let (mut place, mut lines) = (0, Vec::new());
        for told in ymd.told() {
            match told {
                Told::Sing(state) if state.run_id == run => {
                    assert!(state.ms >= place, "{} after {place}", state.ms);
                    place = state.ms;
                    let line = state.score.and_then(|score| score.last);
                    lines.extend(line.map(|line| line.line));
                }
                Told::Voice(voice) if voice.run_id == run => {
                    assert!(voice.ms <= place + 2500, "{} at {place}", voice.ms);
                    // It is seen where these copies have it, and not where that of Beto does.
                    let is =
                        |(from, to, _): &(u64, u64, f64)| (from - 20..to + 20).contains(&voice.ms);
                    let there = voice.note.is_none() || notes(0).iter().any(is);
                    assert!(there, "there is no note at {}", voice.ms);
                }
                _ => {}
            }
        }
        lines.dedup();
        assert_eq!(lines, (0..29).collect::<Vec<u32>>());
        // The program got their voice, in the places of the song of the host.
        let sounds = ymd.noted("heard");
        assert!(sounds.len() > 20, "{}", sounds.len());
        assert!(sounds.iter().all(|sound| sound[1] == 5));
        // `FAST` says one every two seconds of the copy of Beto.
        let place = |sound: &Value| (sound[0].as_u64().unwrap() + 730 + 20) % 2000;
        assert!(sounds.iter().all(|sound| place(sound) <= 40), "{sounds:?}");
    }

    // Now the host, and the other two hear.
    let song = ana.sings().await;
    let run = beto.hears().await.run_id;
    caro.hears().await;
    ana.sung(&song, SingPhase::Ended).await;
    done(&all, 1, Turn::Done).await;
    // Beto follows it in the places of their own copy, up to its end.
    let is = |state: &SingState| state.run_id == run && state.phase == SingPhase::Playing;
    let places: Vec<_> = beto.states(is).into_iter().map(|state| state.ms).collect();
    assert!(places.len() > 10);
    let far = |ms: u64| (ms + 2000 + 20 - 730) % 2000;
    assert!(places.iter().all(|ms| far(*ms) <= 40), "{places:?}");
    for ymd in all {
        ymd.until("the end", |room| !room.playing).await;
    }
    // It is no mark of anybody.
    for ymd in all {
        assert_eq!(ymd.karaoke.songs().await.unwrap()[0].best, []);
    }
    assert_eq!(server.cuts(), [""; 0]);
}

/// Long, so that they cannot come out by chance in what is sealed: three letters do, once in 600.
const HOST: &str = "Ana Pineda";
const GUEST: &str = "Beto Zelaya";

/// A room where somebody has a character and sings, with everything that the server saw.
async fn somebody_sang() -> (Server, String) {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new(HOST, &server), Ymd::new(GUEST, &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    together(&[&ana, &beto]).await;
    let me = |id: &str| ymd_core::model::RoomMe {
        name: GUEST.into(),
        character: Some(ymd_core::model::RoomCharacter {
            id: id.into(),
            version: 7,
        }),
    };
    beto.rooms.me(&me("xolo-1")).unwrap();
    let its = |room: &Room| room.people[1].character.as_ref().map(|c| c.id.clone());
    ana.until("a character", |room| its(room).as_deref() == Some("xolo-1"))
        .await;
    // The host says it to everybody, but not at once if they just said who they are.
    let invitation = ana.room().invitation.unwrap();
    let is_told = || {
        let said = read(&server, &invitation).said;
        said.iter()
            .any(|(_, said, _)| said["people"][1]["character"]["id"] == "xolo-1")
    };
    while !is_told() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // One of their own is nobody else's.
    beto.rooms.me(&me("mine")).unwrap();
    ana.until("no character", |room| its(room).is_none()).await;
    for muted in [true, false] {
        beto.rooms.mute(muted).unwrap();
        ana.until("their voice", |room| room.people[1].muted == muted)
            .await;
    }
    chooses(&[&ana, &beto], item).await;
    plays(&[&ana, &beto], &[1]).await;
    let song = beto.sings().await;
    beto.sung(&song, SingPhase::Ended).await;
    done(&[&ana, &beto], 0, Turn::Done).await;
    (server, invitation)
}

/// F3: what goes is the lyrics, the notes and how loud the music is, and who sings.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_song_never_goes_through_the_room() {
    let (server, invitation) = somebody_sang().await;
    let Read { said, beats } = read(&server, &invitation);
    let mut parts: Option<Parts> = None;
    for (from, said, _) in said {
        let kind = said["t"].as_str().unwrap().to_owned();
        match &*kind {
            "song" if !said["is"].is_null() => {
                let is = said["is"].as_object().unwrap();
                let keys: Vec<_> = is.keys().map(String::as_str).collect();
                assert_eq!(keys, ["extractor", "id", "ms", "parts", "title"]);
                let many = u16::try_from(is["parts"].as_u64().unwrap()).unwrap();
                parts = Parts::new(many);
            }
            "part" => {
                let part = u16::try_from(said["part"].as_u64().unwrap()).unwrap();
                let parts = parts.as_mut().unwrap();
                assert!(from == 0);
                parts.add(part, said["data"].as_str().unwrap());
            }
            "song" | "people" | "gone" | "turns" => assert_eq!(from, 0),
            "card" | "copy" | "sung" | "stopped" | "listens" | "mutes" => {}
            other => panic!("{other}"),
        }
    }
    let sheet = parts.unwrap().whole().unwrap();
    let sheet: Value = serde_json::from_slice(&sheet).unwrap();
    let keys: Vec<_> = sheet.as_object().unwrap().keys().cloned().collect();
    let text = keys.join(" ");
    for no in ["opus", "sound", "audio", "voice", "file"] {
        assert!(!text.contains(no), "{text}");
    }
    // Of sound there is only the voice of who sings.
    assert!(!beats.is_empty());
    for (from, beat, _) in beats {
        assert_eq!(from, 1);
        for packet in beat.opus {
            assert_eq!(packet.0, b"la voz de quien canta");
        }
    }
}

/// F10: which one it is, and nothing of how it looks.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_character_never_goes_through_the_room() {
    let (server, invitation) = somebody_sang().await;
    let mut told = Vec::new();
    for (_, said, _) in read(&server, &invitation).said {
        let people = said["people"].as_array().cloned().unwrap_or_default();
        told.extend(people.into_iter().map(|person| person["character"].clone()));
        told.push(said["character"].clone());
    }
    told.retain(|character| !character.is_null());
    assert!(told.len() >= 2, "{told:?}");
    for character in told {
        assert_eq!(character, json!({ "id": "xolo-1", "version": 7 }));
    }
}

/// S4: what the server gets has nothing that anybody could read.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_server_reads_nothing() {
    let (server, invitation) = somebody_sang().await;
    let secret = invitation.rsplit_once('.').unwrap().1;
    let mut all = server.requests().join("\n").into_bytes();
    for passed in server.passed() {
        all.extend(passed.text.unwrap_or_default().into_bytes());
        all.extend(passed.sealed.unwrap_or_default());
    }
    assert!(all.len() > 10_000);
    // Those with the invitation do read who is there.
    let said = read(&server, &invitation).said;
    let people = said.iter().map(|(_, said, _)| said["people"].to_string());
    let people: String = people.collect();
    assert!(people.contains(HOST) && people.contains(GUEST));
    let has = |what: &[u8]| all.windows(what.len()).any(|some| some == what);
    for no in [
        secret,
        HOST,
        GUEST,
        "xolo-1",
        "canción",
        "quiero",
        "SkVqJ1SGeL0",
        "Youtube",
        "points",
        "la voz de",
        "bGEgdm96",
    ] {
        assert!(!has(no.as_bytes()), "{no}");
    }
    // What it does see: numbers, and the door.
    assert!(has(b"\"singer\"") && has(b"\"door\""));
}

/// F5: who sings is no longer heard, and their points go on. What was about to go out does not, and
/// neither does what they try a microphone with.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_voice_stops_at_once() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, item).await;
    let invitation = ana.room().invitation.unwrap();
    let voices = |since: Instant| {
        let beats = read(&server, &invitation).beats.into_iter();
        let beats = beats.filter(move |(.., at)| *at > since);
        beats
            .map(|(_, beat, _)| beat.opus.len())
            .collect::<Vec<_>>()
    };
    let begins = Instant::now();
    let microphone = SoundCheckRequest {
        kind: SoundCheckKind::Level,
        microphone: None,
        clean: true,
    };
    let check = beto.karaoke.check(microphone).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    beto.karaoke.order(&check.run_id, SingOrder::Stop).unwrap();
    assert_eq!(voices(begins), [0; 0]);

    beto.does("sing", "performs 500");
    plays(&all, &[1, 1]).await;
    let song = beto.sings().await;
    ana.hears().await;
    beto.rooms.mute(true).unwrap();
    let muted = Instant::now();
    assert!(beto.room().muted && !ana.room().muted);
    // They still sing, and their points go out.
    while voices(muted).len() < 8 {
        assert!(muted.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let quiet = voices(muted);
    // One can be in the connection already.
    assert_eq!(quiet[1..].iter().sum::<usize>(), 0, "{quiet:?}");
    let orders = beto.noted("orders");
    assert!(orders.contains(&json!({ "do": "share", "on": false })));

    beto.rooms.mute(false).unwrap();
    while voices(muted).last() != Some(&5) {
        assert!(muted.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    beto.rooms.mute(true).unwrap();
    beto.sung(&song, SingPhase::Ended).await;
    let points = done(&all, 0, Turn::Done).await;
    assert!(points > 9000, "{points}");
    // The next one begins like that.
    let next = Instant::now();
    beto.sings().await;
    let is = |state: &SingState| state.remote && state.score.is_some() && state.ms > 0;
    ana.sees(is).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(voices(next).iter().sum::<usize>(), 0);
}

/// A file of the host is of no use for the others: nobody could download it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_song_without_a_link_is_not_for_a_room() {
    let server = Server::new().await;
    let ana = Ymd::new("Ana", &server);
    let item = ana.has(1, 0);
    together(&[&ana]).await;
    own(&ana.env.root.join("history.sqlite3"), item);
    let refused = ana.rooms.song(Some(item)).await.unwrap_err();
    assert_eq!(refused.code, ErrorCode::UnsupportedUrl);
    assert!(ana.room().song.is_none());
}

/// F4. Whoever comes in with the invitation has the key of the room, and that is not enough.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_the_host_gives_orders() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    let own = beto.has(1, 0);
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, item).await;
    plays(&all, &[0, 1]).await;
    let before = ana.room();
    assert!(beto.rooms.song(Some(own)).await.is_err());
    assert!(beto.rooms.song(None).await.is_err());
    assert!(beto.rooms.turns(&[1], NORMAL).is_err());
    assert!(beto.rooms.start().is_err() && beto.rooms.stop().is_err());
    assert!(beto.rooms.skip(before.turns[0].turn).is_err());
    assert!(beto.rooms.put_out(0).is_err());
    assert!(beto.rooms.answer(1, true).is_err());
    // It is the turn of the host.
    assert!(beto.rooms.pass().is_err());
    let request = ymd_core::model::RoomSingRequest {
        music: 0.8,
        voice: 0.0,
        microphone: None,
        delay: 0,
        clean: true,
    };
    assert!(beto.rooms.sing(request).await.is_err());
    assert!(ana.room() == before);
    let said = read(&server, &before.invitation.unwrap()).said;
    let orders = ["people", "song", "part", "gone", "turns"];
    let of_guest = said.iter().filter(|(from, ..)| *from == 1);
    for (_, said, _) in of_guest {
        assert!(!orders.contains(&said["t"].as_str().unwrap()));
    }
    // Everybody plays with the lyrics of the host.
    let sheets = (ana.rooms.sheet().await, beto.rooms.sheet().await);
    assert!(sheets.0.unwrap() == sheets.1.unwrap());
}

/// F9. They can stay, and see the points.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn another_version_is_not_played() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    let other = beto.has(2, 0);
    let all = [&ana, &beto];
    together(&all).await;
    ana.rooms.song(Some(item)).await.unwrap();
    let is = |room: &Room| room.people[1].copy == RoomCopy::Other;
    for ymd in all {
        ymd.until("another version", is).await;
    }
    assert_eq!(beto.room().song.unwrap().item_id, Some(other));
    assert!(beto.rooms.get_song().is_err());
    ana.does("sing", "performs 4000");
    plays(&all, &[0, 1]).await;
    let song = ana.sings().await;
    let points = |room: &Room| room.turns[0].score.is_some();
    beto.until("the points", points).await;
    ana.sung(&song, SingPhase::Ended).await;
    done(&all, 0, Turn::Done).await;
    assert_eq!(beto.states(|_| true).len(), 0, "they hear nothing");
    let request = ymd_core::model::RoomSingRequest {
        music: 0.8,
        voice: 0.0,
        microphone: None,
        delay: 0,
        clean: true,
    };
    assert!(beto.rooms.sing(request).await.is_err());
    // With the same one they can: it is their turn.
    beto.has(1, 0);
    beto.rooms.songs_changed();
    beto.is_ready(2).await;
    beto.sings().await;
    ana.hears().await;
}

/// F6: whoever was singing goes on where they were, with their points, once they are back and want to.
/// What others did stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whoever_was_singing_goes_on() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, item).await;
    ana.does("sing", "performs 4000");
    plays(&all, &[0, 1, 0]).await;
    let song = ana.sings().await;
    ana.sung(&song, SingPhase::Ended).await;
    let first = done(&all, 0, Turn::Done).await;

    // A guest, while they sing.
    beto.does("sing", "performs 500");
    let song = beto.sings().await;
    let heard = ana.hears().await;
    let number = ana.room().turns[1].turn;
    let points = |state: &SingState| state.score.as_ref().is_some_and(|s| s.points > 0);
    let sung = |state: &SingState| state.run_id == song.run_id && state.ms > 5000 && points(state);
    beto.sees(sung).await;
    server.is_down(true);
    server.cut(1).await;
    let closed = beto.sung(&song, SingPhase::Ended).await;
    assert_eq!(closed.why, Some(SingPause::Silence));
    assert!(closed.ms > 5000);
    // Nobody would hear them.
    assert!(beto.begins().await.is_err());
    let run = |state: &SingState| state.run_id == heard.run_id && state.phase == SingPhase::Ended;
    ana.sees(run).await;
    server.is_down(false);
    beto.is_in().await;
    beto.is_ready(2).await;
    for ymd in all {
        ymd.until("again", |room| turns(room)[1] == (1, Turn::Next))
            .await;
        let room = ymd.room();
        assert_eq!(room.turns[0].score.as_ref().unwrap().points, first);
        assert_eq!(room.turns[1].turn, number);
    }
    beto.does("sing", "performs 4000");
    let song = beto.sings().await;
    assert_eq!(song.ms, closed.ms);
    let points = |state: &SingState| state.score.as_ref().map(|score| (score.points, score.hits));
    assert_eq!(points(&song), points(&closed));
    let over = beto.sung(&song, SingPhase::Ended).await;
    let second = done(&all, 1, Turn::Done).await;
    assert!(second > 9000, "{second}");
    assert_eq!(over.score.map(|score| score.points), Some(second));
    let over = |state: &SingState| {
        let points = state.score.as_ref().map(|score| score.points);
        state.phase == SingPhase::Ended && points == Some(second)
    };
    ana.sees(|state| state.remote && over(state)).await;

    // And the host.
    ana.does("sing", "performs 500");
    let song = ana.sings().await;
    beto.hears().await;
    ana.sees(|state| state.run_id == song.run_id && state.ms > 5000)
        .await;
    server.cut(0).await;
    let closed = ana.sung(&song, SingPhase::Ended).await;
    ana.is_in().await;
    for ymd in all {
        ymd.until("again", |room| turns(room)[2] == (0, Turn::Next))
            .await;
    }
    let song = ana.sings().await;
    assert_eq!(song.ms, closed.ms);
    ana.until("they sing", |room| turns(room)[2] == (0, Turn::Singing))
        .await;
    assert_eq!(server.cuts(), [""; 0]);
}

/// Whoever sings passes or is skipped, and it is the end of what sounds in both sides.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_turn_that_is_left_stops_sounding() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, item).await;
    // Nobody gets to the end.
    beto.does("sing", "performs 100");
    ana.does("sing", "performs 100");
    plays(&all, &[1, 1, 1, 0]).await;
    for (turn, how) in ["passes", "is skipped", "closes it"].iter().enumerate() {
        let song = beto.sings().await;
        let playing = |state: &SingState| state.remote && state.phase == SingPhase::Playing;
        let before = ana
            .states(|state| state.remote && state.phase == SingPhase::Ended)
            .len();
        let started = Instant::now();
        while ana.states(playing).last().is_none_or(|state| {
            let ended =
                |other: &SingState| other.run_id == state.run_id && other.phase == SingPhase::Ended;
            !ana.states(ended).is_empty()
        }) {
            assert!(started.elapsed() < Duration::from_secs(20));
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        match *how {
            "passes" => beto.rooms.pass().unwrap(),
            "is skipped" => ana.rooms.skip(ana.room().turns[turn].turn).unwrap(),
            _ => assert!(beto.order(&song, SingOrder::Stop)),
        }
        beto.sung(&song, SingPhase::Ended).await;
        done(&all, turn, Turn::Left).await;
        let ended = |state: &SingState| state.remote && state.phase == SingPhase::Ended;
        while ana.states(ended).len() == before {
            assert!(started.elapsed() < Duration::from_secs(20), "{how}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
    // The host ends it all while they sing.
    let song = ana.sings().await;
    beto.hears().await;
    ana.rooms.stop().unwrap();
    ana.sung(&song, SingPhase::Ended).await;
    for ymd in all {
        let room = ymd.until("the end", |room| !room.playing).await;
        assert!(room.turns.iter().all(|turn| turn.state == Turn::Left));
    }
}

/// Whoever hears can choose how loud it is, or not to hear it. They cannot tell who sings to wait.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whoever_hears_only_orders_what_they_hear() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, item).await;
    beto.does("sing", "performs 500");
    plays(&all, &[1, 1]).await;
    let song = beto.sings().await;
    let heard = ana.hears().await;
    assert!(!ana.order(&heard, SingOrder::Pause));
    assert!(!ana.order(&heard, SingOrder::Seek { ms: 0 }));
    assert!(ana.order(&heard, SingOrder::Alive));
    let quiet = SingOrder::Volume {
        music: 0.5,
        voice: 0.25,
    };
    assert!(ana.order(&heard, quiet));
    // Who sings cannot go elsewhere: the song is the same for everybody.
    assert!(!beto.order(&song, SingOrder::Seek { ms: 30_000 }));
    // They wait, and so does what is heard.
    assert!(beto.order(&song, SingOrder::Pause));
    let waits = |state: &SingState| state.remote && state.why == Some(SingPause::Asked);
    ana.sees(waits).await;
    assert!(beto.order(&song, SingOrder::Play { microphone: true }));
    let after = heard.ms + 500;
    ana.sees(|s| s.remote && s.phase == SingPhase::Playing && s.ms > after)
        .await;
    assert!(ana
        .noted("heard")
        .contains(&json!({ "do": "volume", "music": 0.5, "voice": 0.25 })));

    // It does not come back in this turn, and in the next one it does, as loud as it was.
    assert!(ana.order(&heard, SingOrder::Stop));
    tokio::time::sleep(Duration::from_millis(500)).await;
    let its = |state: &SingState| state.remote && state.run_id != heard.run_id;
    assert_eq!(ana.states(its).len(), 0);
    ana.rooms.skip(ana.room().turns[0].turn).unwrap();
    beto.until("the next one", |room| turns(room)[0].1 == Turn::Left)
        .await;
    ana.does("hear", &format!("argv {}\nfollows", ana.path("argv")));
    beto.sings().await;
    ana.sees(|state| its(state) && state.phase == SingPhase::Playing)
        .await;
    let argv = std::fs::read_to_string(ana.path("argv")).unwrap();
    let argv: Vec<String> = serde_json::from_str(argv.trim()).unwrap();
    let after = |name: &str| &argv[argv.iter().position(|arg| arg == name).unwrap() + 1];
    assert_eq!((&**after("--music"), &**after("--voice")), ("0.5", "0.25"));
    assert_eq!((&*argv[0], &**after("--shift")), ("hear", "0"));
}

/// F8 of the key: in a room a song is as it was recorded for everybody, whatever each one has.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_song_of_a_room_is_in_its_own_key() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let (hers, his) = (ana.has(1, 0), beto.has(1, 0));
    let key = |semitones: i64| SongKey::try_from(semitones).unwrap();
    ana.karaoke.set_key(hers, key(4)).await.unwrap();
    beto.karaoke.set_key(his, key(-2)).await.unwrap();
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, hers).await;
    let noting = |who: &Ymd, does: &str| format!("argv {}\n{does}", who.path("argv"));
    beto.does("sing", &noting(&beto, "performs 500"));
    ana.does("hear", &noting(&ana, "follows"));
    plays(&all, &[1]).await;
    beto.sings().await;
    ana.hears().await;
    // It is saved for when they sing alone. Here the program would complain, as nobody can order it.
    beto.karaoke.set_key(his, key(3)).await.unwrap();
    ana.karaoke.set_key(hers, key(5)).await.unwrap();
    let points = done(&all, 0, Turn::Done).await;
    assert!(points > 9000, "{points}");
    for (who, saved) in [(&ana, 5), (&beto, 3)] {
        let argv = std::fs::read_to_string(who.path("argv")).unwrap();
        assert!(!argv.contains("--key"), "{argv}");
        let songs = who.karaoke.songs().await.unwrap();
        assert_eq!(songs[0].key, key(saved));
    }
    let orders = beto.noted("orders");
    assert!(
        orders.iter().all(|order| order["do"] != "key"),
        "{orders:?}"
    );
}

/// Only one thing sounds, and what somebody does here goes first. The room goes on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_opened_here_goes_before_who_sings() {
    let server = Server::new().await;
    let (ana, beto) = (Ymd::new("Ana", &server), Ymd::new("Beto", &server));
    let item = ana.has(1, 0);
    beto.has(1, 0);
    let all = [&ana, &beto];
    together(&all).await;
    chooses(&all, item).await;
    beto.does("sing", "performs 500");
    plays(&all, &[1]).await;
    beto.sings().await;
    let heard = ana.hears().await;
    let microphone = SoundCheckRequest {
        kind: SoundCheckKind::Level,
        microphone: None,
        clean: true,
    };
    let check = ana.karaoke.check(microphone).await.unwrap();
    ana.sung(&heard, SingPhase::Ended).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let other = |state: &SingState| state.remote && state.run_id != heard.run_id;
    assert_eq!(ana.states(other).len(), 0);
    ana.karaoke.order(&check.run_id, SingOrder::Stop).unwrap();
    ana.sees(|state| other(state) && state.phase == SingPhase::Playing)
        .await;
    // When the room is over, nothing sounds.
    ana.rooms.leave().await;
    ana.sees(|state| other(state) && state.phase == SingPhase::Ended)
        .await;
    beto.until("over", |room| matches!(room.phase, RoomPhase::Out { .. }))
        .await;
    beto.sees(|state| !state.remote && state.phase == SingPhase::Ended)
        .await;
}
