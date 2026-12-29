//! Stand-in for `ymd-karaoke`, and part of `fake-ytdlp` (see `fake_ytdlp.rs`). It neither plays
//! anything nor opens a microphone.
//!
//! What it does is in a file next to the program with the name of what was asked, `prepare` or
//! `sing`, or in [`PREPARES`] and [`SINGS`] without one. Its lines are those of the transcriber, and:
//! - `song <ms>` leaves in `--out` a song that lasts that: the two tracks and `song.json`. That of the
//!   voice is a copy of the file `voice` next to the program, for the transcriber to do what it says;
//! - `until <order>` waits for that order, and `orders` answers all of them as the real program does.
//!   Both add each one to the file `orders` next to the program, and end it when nobody can give any
//!   more.

use crate::{append, arg_value, note_pid, say, sleep_forever};
use serde_json::{json, Value};
use std::io::BufRead;
use std::path::Path;

const PREPARES: &str = r#"{"type":"ready","protocol":1,"total":10}
{"type":"progress","done":5,"total":10}
{"type":"progress","done":10,"total":10}
song 100000
{"type":"done"}"#;

const SINGS: &str = r#"{"type":"ready","protocol":1,"ms":100000}
orders"#;

pub fn karaoke(me: Option<&Path>, argv: &[String]) -> i32 {
    let me = me.expect("its path");
    let does = argv.first().expect("what to do").as_str();
    let usual = match does {
        "prepare" => PREPARES,
        "sing" => SINGS,
        other => panic!("{other} is not for ymd to ask yet"),
    };
    let script = std::fs::read_to_string(me.with_file_name(does)).unwrap_or(usual.into());
    let orders = me.with_file_name("orders");
    let orders = orders.to_string_lossy();
    for line in script.lines() {
        match line.split_once(' ').unwrap_or((line, "")) {
            ("argv", to) => append(to, &serde_json::to_string(argv).expect("argv")),
            ("pid", to) => note_pid(to),
            ("exit", code) => return code.parse().expect("an exit code"),
            ("hang", _) => sleep_forever(),
            ("song", ms) => leave_song(me, argv, ms.parse().expect("milliseconds")),
            ("until", wanted) => loop {
                match order(&orders) {
                    Some(order) if order["do"] == wanted => break,
                    Some(_) => {}
                    None => return 0,
                }
            },
            ("orders", _) => {
                answer(&orders);
                return 0;
            }
            _ => say(line),
        }
    }
    0
}

fn leave_song(me: &Path, argv: &[String], ms: u64) {
    let out = Path::new(arg_value(argv, "--out").expect("--out"));
    for track in ["--voice", "--instrumental"] {
        std::fs::metadata(arg_value(argv, track).expect(track)).expect("the track");
    }
    let voice = std::fs::read(me.with_file_name("voice"));
    std::fs::write(out.join("voice.opus"), voice.unwrap_or(b"100 s".into())).expect("the voice");
    std::fs::write(out.join("instrumental.opus"), "100 s").expect("the music");
    // More than ymd reads of it.
    let sheet = json!({
        "version": 1, "ms": ms, "notes": [[1000, 1300, 57.1]], "bpm": null, "beats": null,
        "melody": { "pitch": [null, 57.1], "sure": [0, 93] }, "loudness": [0, 0.31],
    });
    std::fs::write(out.join("song.json"), sheet.to_string()).expect("the song");
}

/// The next order, once it is noted.
fn order(orders: &str) -> Option<Value> {
    let line = std::io::stdin()
        .lock()
        .lines()
        .next()?
        .expect("read an order");
    append(orders, &line);
    Some(serde_json::from_str(&line).expect("an order is JSON"))
}

fn answer(orders: &str) {
    let (mut playing, mut ms) = (false, 0);
    while let Some(order) = order(orders) {
        match order["do"].as_str().expect("what to do") {
            // It already plays.
            "play" if playing => continue,
            "play" => playing = true,
            "pause" if !playing => continue,
            "pause" => playing = false,
            "seek" => ms = order["ms"].as_u64().expect("where to"),
            "volume" | "alive" => continue,
            other => panic!("{other} is not an order"),
        }
        let line = if playing {
            json!({ "type": "playing", "ms": ms, "microphone": order["microphone"] })
        } else {
            json!({ "type": "paused", "ms": ms, "why": "asked" })
        };
        say(&line.to_string());
    }
}
