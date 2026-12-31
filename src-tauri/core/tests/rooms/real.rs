//! A trial by hand: these same ymds with the server of `rooms/server.js`, in Cloudflare's runtime on
//! this computer, and with the real `ymd-karaoke`, that neither sounds nor opens a microphone.
//!
//! `rooms/try.mjs` says how to run the server; its `HOST_KEY` has to be [`super::server::KEY`]. Then:
//!
//! ```sh
//! export YMD_TEST_ROOMS=127.0.0.1:8787     # the server
//! export YMD_TEST_KARAOKE=…/ymd-karaoke    # the program
//! export YMD_TEST_SONG=…/song              # what its `prepare` left, of two minutes or more
//! export YMD_TEST_VOICE=…/voice.pcm        # who sings it, as `prepare` takes it
//! export YMD_TEST_WORKERD=…/workerd        # to lose the room, on another port
//! export YMD_TEST_CONFIG=…/rooms.capnp     # what it serves
//! cargo test -p ymd-core --features test-support --test rooms -- --ignored --nocapture \
//!   --test-threads 1 real
//! ```

use super::again::goes_on_without_the_room;
use super::way::Way;
use super::ymd::{hurry, together, Real, Told, Ymd};
use pretty_assertions::assert_eq;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ymd_core::model::{
    JobId, LyricLine, LyricWord, Room, RoomOut, RoomPhase, RoomTurnState as Turn, SingDifficulty,
    SingOrder, SingPause, SingPhase, SingState,
};
use ymd_core::rooms::link::Patience;

/// Puts the song in the catalog, with one word for each note.
fn has(ymd: &Ymd, song: &Path) -> i64 {
    let (folder, place) = ymd.folder();
    for file in ["song.json", "voice.opus", "instrumental.opus"] {
        std::fs::copy(song.join(file), place.join(file)).unwrap();
    }
    let sheet = std::fs::read(place.join("song.json")).unwrap();
    let sheet: Value = serde_json::from_slice(&sheet).unwrap();
    let notes = sheet["notes"].as_array().unwrap();
    let words = notes.iter().map(|note| LyricWord {
        text: "la".into(),
        start: note[0].as_u64().unwrap(),
        end: note[1].as_u64().unwrap(),
    });
    let words: Vec<_> = words.collect();
    let lines = words.chunks(5).map(|words| LyricLine {
        start: words[0].start,
        end: words[words.len() - 1].end,
        words: words.to_vec(),
        sure: true,
    });
    ymd.keeps(folder, sheet["ms"].as_u64().unwrap(), lines.collect())
}

/// Begins its turn, with a window that says that somebody still sees it while `alive` lasts.
async fn sings(ymd: &Ymd, alive: &Arc<AtomicBool>) -> SingState {
    let song = ymd.sings().await;
    let (karaoke, run_id) = (Arc::clone(&ymd.karaoke), song.run_id);
    alive.store(true, Ordering::Relaxed);
    let alive = Arc::clone(alive);
    tokio::spawn(async move {
        while alive.load(Ordering::Relaxed) {
            if !karaoke.order(&run_id, SingOrder::Alive).is_ok_and(|is| is) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    });
    song
}

/// How far behind of who sings somebody hears, in milliseconds, each time that they are told.
fn behind(sings: &Ymd, song: &SingState, hears: &Ymd) -> Vec<i64> {
    let playing = |state: &SingState| state.phase == SingPhase::Playing;
    let sung = sings.states(|state| playing(state) && state.run_id == song.run_id);
    let heard = hears.states(|state| playing(state) && state.remote && state.ms > 0);
    let begins = sung.first().map_or(i64::MAX, |state| state.at);
    let place = |at: i64| {
        let last = sung.iter().rev().find(|state| state.at <= at)?;
        // Nobody told that it stopped.
        (at - last.at < 1000).then(|| last.ms as i64 + at - last.at)
    };
    let heard = heard.iter().filter(|state| state.at > begins);
    let mut all: Vec<_> = heard
        .filter_map(|state| Some(place(state.at)? - state.ms as i64))
        .collect();
    all.sort_unstable();
    all
}

/// How many moments of who sings they saw.
fn seen(ymd: &Ymd) -> usize {
    let told = ymd.told().into_iter();
    told.filter(|told| matches!(told, Told::Voice(_))).count()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[ignore = "needs the server of rooms/server.js and the real ymd-karaoke"]
async fn the_real_server_and_the_real_program() {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let (Ok(server), Some(karaoke), Some(song), Some(voice)) = (
        std::env::var("YMD_TEST_ROOMS"),
        var("YMD_TEST_KARAOKE"),
        var("YMD_TEST_SONG"),
        var("YMD_TEST_VOICE"),
    ) else {
        panic!("it needs YMD_TEST_ROOMS, YMD_TEST_KARAOKE, YMD_TEST_SONG and YMD_TEST_VOICE");
    };
    let mut ways = Vec::new();
    let mut all = Vec::new();
    for name in ["Ana", "Beto", "Caro", "Dani"] {
        let way = Way::to(server.clone()).await;
        let origin = format!("http://127.0.0.1:{}", way.port);
        // As ymd has it.
        let ymd = Ymd::at(name, origin, None, Patience::default());
        let real = Real {
            karaoke: karaoke.clone(),
            voice: voice.clone(),
        };
        assert!(ymd.env.real.set(real).is_ok());
        ways.push(way);
        all.push(ymd);
    }
    let [ana, beto, caro, dani] = [&all[0], &all[1], &all[2], &all[3]];
    let items = [ana, beto, caro, dani].map(|ymd| has(ymd, &song));
    let began = Instant::now();
    let since = |what: &str| println!("{:>6.1} s {what}", began.elapsed().as_secs_f64());
    together(&[ana, beto, caro, dani]).await;
    since("four people are in");
    let before = ways[1].passed()[1];
    ana.rooms.song(Some(items[0])).await.unwrap();
    for ymd in [ana, beto, caro, dani] {
        ymd.is_ready(4).await;
    }
    since("everybody has the song of the host");
    let came = ways[1].passed()[1] - before;
    println!("it took {came} bytes for each one");
    // None of the messages of the server is of more than 4096.
    assert!(came > 2 * 4096, "it is too short to go in parts");
    ana.rooms.turns(&[1, 0, 3], SingDifficulty::Easy).unwrap();
    ana.rooms.start().unwrap();
    beto.until("their turn", |room| room.playing).await;

    // A minute of voice, while others come and go.
    let before = ways[1].passed();
    let alive = Arc::<AtomicBool>::default();
    let sung = sings(beto, &alive).await;
    let singing = Instant::now();
    for ymd in [ana, caro, dani] {
        ymd.hears().await;
    }
    since("the three hear Beto");
    tokio::time::sleep(Duration::from_secs(15)).await;
    // Dani comes back while Caro is not there, and sees the same time as the others for her.
    let meanwhile = async {
        tokio::time::sleep(Duration::from_secs(3)).await;
        ways[3].cut(Duration::from_millis(100)).await;
        dani.until("lost", |room| room.phase == RoomPhase::Lost)
            .await;
        dani.is_in().await;
        let [ana, dani] = [ana, dani].map(|ymd| ymd.room().people[2].away_until.unwrap());
        println!("Caro is waited for {} ms more for Dani", dani - ana);
        assert!((dani - ana).abs() < 2000);
    };
    tokio::join!(ways[2].cut(Duration::from_secs(6)), meanwhile);
    let moments = seen(caro);
    caro.is_in().await;
    since("Caro is back");
    while seen(caro) < moments + 100 {
        assert!(
            singing.elapsed() < Duration::from_secs(50),
            "Caro hears nothing"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    since("and hears Beto");
    ana.rooms.put_out(3).unwrap();
    let out = RoomPhase::Out {
        why: RoomOut::PutOut,
        until: None,
    };
    dani.until("out", |room| room.phase == out).await;
    since("Dani is out");
    // Whoever comes in now did not know Dani, and sees who had that turn.
    let origin = format!("http://{server}");
    let eva = Ymd::at("Eva", origin, None, Patience::default());
    let invitation = ana.room().invitation.unwrap();
    eva.rooms.join(&invitation, eva.me()).await.unwrap();
    let room = ana.until("a knock", |room| !room.knocks.is_empty()).await;
    ana.rooms.answer(room.knocks[0].call, true).unwrap();
    for ymd in [&eva, ana, beto, caro] {
        let has = |room: &Room| room.turns.len() == 3 && room.turns[2].who > 255;
        let room = ymd.until("the turn of Dani", has).await;
        assert_eq!(room.turns[2].name, "Dani");
        assert_eq!(room.turns[2].state, Turn::Left);
    }
    eva.rooms.leave().await;
    ana.until("Eva left", |room| room.people.len() == 3).await;
    since("Eva saw who Dani was");
    tokio::time::sleep(Duration::from_secs(62).saturating_sub(singing.elapsed())).await;
    let up = ways[1].passed()[0] - before[0];
    let seconds = singing.elapsed().as_secs_f64();
    println!(
        "Beto sends {:.1} kbit/s",
        up as f64 * 8.0 / 1000.0 / seconds
    );
    for ymd in [ana, caro] {
        let late = behind(beto, &sung, ymd);
        let at = |part: usize| late[(late.len() - 1) * part / 100];
        println!(
            "{} hears {} places, {} ms behind, 95 of 100 within {}, at most {}",
            ymd.name,
            late.len(),
            at(50),
            at(95),
            at(100)
        );
        assert!(at(50) <= 1000, "it is too late");
    }
    let score = |ymd: &Ymd| ymd.states(|state| state.score.is_some()).pop().unwrap();
    let points = |state: SingState| state.score.unwrap().points;
    println!(
        "points: Beto {}, Ana {}, Caro {}",
        points(score(beto)),
        points(score(ana)),
        points(score(caro))
    );
    assert!(points(score(ana)) > 0);
    beto.rooms.pass().unwrap();
    for ymd in [ana, beto, caro] {
        ymd.until("Beto left it", |room| room.turns[0].state == Turn::Left)
            .await;
    }

    // The host sings, and the network stands still for a while: the server hears it all at once.
    let sung = sings(ana, &alive).await;
    beto.hears().await;
    tokio::time::sleep(Duration::from_secs(8)).await;
    ways[0].stands(true);
    ana.until("not heard for now", |room| room.unheard).await;
    since("Ana knows that she may not be heard");
    tokio::time::sleep(Duration::from_secs(6)).await;
    ways[0].stands(false);
    ana.until("heard again", |room| !room.unheard).await;
    since("Ana is heard again");
    let moments = seen(beto);
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(seen(beto) > moments + 20, "it goes on");
    // It is still the same connection.
    let lost = |told: &Told| matches!(told, Told::Room(room) if room.phase == RoomPhase::Lost);
    assert!(!ana.told().iter().any(lost));

    // Then the connection is lost: they go on where they were.
    ways[0].cut(Duration::from_secs(3)).await;
    let closed = ana.sung(&sung, SingPhase::Ended).await;
    ana.is_in().await;
    since("Ana is back");
    let again = |room: &Room| room.turns[1].state == Turn::Next && room.people.len() == 3;
    for ymd in [ana, beto, caro] {
        ymd.until("again", again).await;
    }
    let sung = sings(ana, &alive).await;
    assert_eq!((sung.ms, points(sung.clone())), (closed.ms, points(closed)));
    let turn = ana
        .until("again", |room| room.turns[1].state == Turn::Singing)
        .await
        .turns[1]
        .turn;
    tokio::time::sleep(Duration::from_secs(12)).await;

    // The program closes after half a minute in pause, and they go on from there.
    let heard = |ymd: &Ymd| ymd.states(|state| state.remote).pop().unwrap();
    let their = heard(beto).run_id;
    // In pause the window says nothing.
    alive.store(false, Ordering::Relaxed);
    ana.order(&sung, SingOrder::Pause);
    let closed = ana.sung(&sung, SingPhase::Ended).await;
    since("Ana was in pause for long");
    assert_eq!(closed.why, Some(SingPause::Silence));
    assert_eq!(
        (heard(beto).phase, heard(beto).why),
        (SingPhase::Paused, Some(SingPause::Asked))
    );
    let sung = sings(ana, &alive).await;
    assert_eq!((sung.ms, points(sung)), (closed.ms, points(closed)));
    since("and goes on");
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(
        (heard(beto).run_id, heard(beto).phase),
        (their, SingPhase::Playing)
    );
    assert_eq!(ana.room().turns[1].turn, turn);
    // Of each voice that they heard, nothing was missing before it began.
    for ymd in [ana, beto, caro] {
        let mut runs: Vec<JobId> = Vec::new();
        for state in ymd.states(|state| state.remote) {
            let begun = runs.contains(&state.run_id);
            if !begun && state.phase == SingPhase::Playing {
                runs.push(state.run_id);
            }
            assert!(begun || state.why != Some(SingPause::Waiting), "{state:?}");
        }
    }
    ana.rooms.stop().unwrap();
    for ymd in [ana, beto, caro] {
        let room = ymd.until("the end", |room| !room.playing).await;
        assert_eq!(room.phase, RoomPhase::In);
    }
    ana.rooms.leave().await;
    for ymd in [beto, caro] {
        let over = RoomPhase::Out {
            why: RoomOut::Over,
            until: None,
        };
        ymd.until("over", |room| room.phase == over).await;
    }
    since("the room is over");
}

/// Where this one is, while it is not the other test.
const ALONE: &str = "127.0.0.1:8799";

/// The server of the rooms, that keeps nothing once it is closed.
struct Workerd(Child);

impl Workerd {
    async fn begins() -> Self {
        let var = |name: &str| std::env::var_os(name).unwrap_or_else(|| panic!("it needs {name}"));
        let mut command = Command::new(var("YMD_TEST_WORKERD"));
        let command = command.arg("serve").arg(var("YMD_TEST_CONFIG"));
        let child = command.arg(format!("--socket-addr=http={ALONE}")).spawn();
        let begun = Self(child.unwrap());
        while tokio::net::TcpStream::connect(ALONE).await.is_err() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        begun
    }
}

impl Drop for Workerd {
    fn drop(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
}

/// The server begins again in the middle of a round, and knows nothing of the room.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs workerd and rooms/server.js"]
async fn the_real_server_loses_the_room() {
    let mut server = Some(Workerd::begins().await);
    let patience = Patience {
        lost: Duration::from_secs(20),
        ..hurry()
    };
    let [ana, beto, caro] = ["Ana", "Beto", "Caro"]
        .map(|name| Ymd::at(name, format!("http://{ALONE}"), None, patience));
    let forget = async || {
        drop(server.take());
        server = Some(Workerd::begins().await);
    };
    goes_on_without_the_room([&ana, &beto, &caro], forget).await;
}
