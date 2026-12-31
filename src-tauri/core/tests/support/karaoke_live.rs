//! `ymd-karaoke` when somebody sings for others or is heard, in time and without a sound: part of the
//! fake of `karaoke.rs`. What it says follows the clock and the orders, so it is not a script.

use super::Key;
use crate::{append, arg_value, say};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::BufRead;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// A tenth of a second, which is what each `sound` lasts.
const TICK: Duration = Duration::from_millis(100);
/// Five packets of a voice. A test can look for what is in them.
const VOICE: &str = "bGEgdm96IGRlIHF1aWVuIGNhbnRh";
/// The sounds that it waits for before it plays, and that it goes behind.
const BEHIND: usize = 4;
/// Without a sound for this long it waits.
const WAITS: Duration = Duration::from_secs(2);

fn song(argv: &[String]) -> Value {
    let folder = Path::new(arg_value(argv, "--song").expect("--song"));
    let text = std::fs::read(folder.join("song.json")).expect("the song");
    serde_json::from_slice(&text).expect("what the song is like")
}

/// The orders, as they come. It ends when nobody can give any more.
fn orders() -> Receiver<Value> {
    let (sends, orders) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let line = line.expect("read an order");
            let order = serde_json::from_str(&line).expect("an order is JSON");
            if sends.send(order).is_err() {
                break;
            }
        }
    });
    orders
}

/// Somebody sings the notes of the song as they are. Each tenth of a second goes `step` milliseconds
/// further in it. After a pause that lasts `alone`, it closes as if nobody were there.
pub fn performs(argv: &[String], step: u64, alone: Option<Duration>, notes: &str) {
    let song = song(argv);
    let total = song["ms"].as_u64().expect("how long it is");
    let sung = |at: u64| {
        let all = song["notes"].as_array().expect("its notes").iter();
        let is = |n: &&Value| n[0].as_u64() <= Some(at) && Some(at) < n[1].as_u64();
        all.clone().find(is).map(|note| note[2].clone())
    };
    let mut share = arg_value(argv, "--share").map(|share| share == "1");
    let mut key = Key::of(argv);
    let (mut playing, mut microphone, mut ms) = (false, false, 0);
    let orders = orders();
    say(&json!({ "type": "ready", "protocol": 1, "ms": total }).to_string());
    let (mut next, mut paused) = (Instant::now(), None);
    loop {
        let wait = next.saturating_duration_since(Instant::now());
        match orders.recv_timeout(wait) {
            Ok(order) => {
                if order["do"] != "alive" {
                    append(notes, &order.to_string());
                }
                let was = playing;
                match order["do"].as_str().expect("what to do") {
                    "play" => (playing, microphone) = (true, order["microphone"] == true),
                    "pause" => playing = false,
                    "seek" => {
                        // In pause, as when it goes on from where another one was.
                        ms = order["ms"].as_u64().expect("where to");
                        say(&json!({ "type": "paused", "ms": ms, "why": "asked" }).to_string());
                    }
                    "share" => {
                        assert!(share.is_some(), "nobody asked it to share");
                        share = order["on"].as_bool();
                    }
                    "key" => {
                        if key.is_ordered(&order) && playing {
                            let says =
                                json!({ "type": "playing", "ms": ms, "microphone": microphone });
                            say(&says.to_string());
                        }
                    }
                    "volume" | "alive" | "delay" => {}
                    other => panic!("{other} is not an order"),
                }
                if playing && !was {
                    say(
                        &json!({ "type": "playing", "ms": ms, "microphone": microphone })
                            .to_string(),
                    );
                    next = Instant::now() + TICK;
                } else if was && !playing {
                    say(&json!({ "type": "paused", "ms": ms, "why": "asked" }).to_string());
                    paused = Some(Instant::now());
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                next = Instant::now() + TICK;
                if !playing {
                    let lasts = paused.map(|paused: Instant| paused.elapsed());
                    if alone.zip(lasts).is_some_and(|(most, lasts)| lasts >= most) {
                        return say(r#"{"type":"error","kind":"silence"}"#);
                    }
                    continue;
                }
                for at in (ms..(ms + step).min(total))
                    .step_by(30)
                    .filter(|_| microphone)
                {
                    let note = sung(at);
                    let level = if note.is_some() { 0.6 } else { 0.0 };
                    say(
                        &json!({ "type": "voice", "ms": at, "note": note, "level": level })
                            .to_string(),
                    );
                }
                if let Some(heard) = share {
                    let opus = if heard { vec![VOICE; 5] } else { vec![] };
                    say(&json!({ "type": "sound", "ms": ms, "opus": opus }).to_string());
                }
                ms += step;
                if ms >= total {
                    return say(r#"{"type":"done","ended":true}"#);
                }
                say(&json!({ "type": "position", "ms": ms }).to_string());
            }
        }
    }
}

/// Plays what comes of who sings, some sounds later. It notes each one: its place and its packets.
pub fn follows(argv: &[String], notes: &str) {
    let mut last = song(argv)["ms"].as_u64().expect("how long it is");
    say(&json!({ "type": "ready", "protocol": 1, "ms": last }).to_string());
    let orders = orders();
    let mut sounds = VecDeque::new();
    let (mut playing, mut since) = (false, Instant::now());
    let says = |what: &str, ms: u64| json!({ "type": what, "ms": ms });
    loop {
        match orders.recv_timeout(TICK) {
            Ok(order) => match order["do"].as_str().expect("what to do") {
                "sound" => {
                    let ms = order["ms"].as_u64().expect("its place");
                    let packets = order["opus"].as_array().expect("its packets").len();
                    append(notes, &json!([ms, packets]).to_string());
                    since = Instant::now();
                    sounds.push_back(ms);
                    if sounds.len() > BEHIND {
                        last = sounds.pop_front().expect("there is one");
                        let what = if playing { "position" } else { "playing" };
                        let mut said = says(what, last);
                        said["microphone"] = false.into();
                        say(&said.to_string());
                        playing = true;
                    }
                }
                "pause" => {
                    sounds.clear();
                    if std::mem::take(&mut playing) {
                        let mut said = says("paused", last);
                        said["why"] = "asked".into();
                        say(&said.to_string());
                    }
                }
                "end" => {
                    // What is left is heard, here without waiting for it.
                    for ms in sounds {
                        say(&says("position", ms).to_string());
                    }
                    return say(r#"{"type":"done","ended":true}"#);
                }
                "volume" => append(notes, &order.to_string()),
                "alive" => {}
                other => panic!("{other} is not an order"),
            },
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                if playing && since.elapsed() > WAITS {
                    playing = false;
                    let mut said = says("paused", last);
                    said["why"] = "waiting".into();
                    say(&said.to_string());
                }
            }
        }
    }
}
