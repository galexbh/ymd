//! Stand-in for `ymd-karaoke`, and part of `fake-ytdlp` (see `fake_ytdlp.rs`). It neither plays
//! anything nor opens a microphone.
//!
//! What it does is in a file next to the program with the name of what was asked (`prepare`, `sing`,
//! `listen`, `delay`, `devices`, `template`, `character`, `stage-template`, `stage` or `art`), or in
//! the script it has here without one.
//! Its lines are those of the transcriber, and:
//! - `song <ms>` leaves in `--out` a song that lasts that: the two tracks and `song.json`, with a voice
//!   that sings the notes of [`NOTES`]. That of the voice is a copy of the file `voice` next to the
//!   program, for the transcriber to do what it says;
//! - `until <order>` waits for that order, and `orders` answers all of them as the real program does.
//!   Both add each one to the file `orders` next to the program, and end it when nobody can give any
//!   more;
//! - `voice <from> <to> <note> <level>` hears that note from one place of the song to the other;
//! - `paper` leaves in `--out` what there is to paint, and `drawn` a character with the name and the
//!   author of the folder `--in`, whose sheet is always the same one. It only looks at whether the
//!   two files of the folder are there and make some sense;
//! - `stage-paper` and `stage-drawn` do the same for a stage;
//! - `included` leaves the drawings that come with Karaoke: each one only has its own name;
//! - `copy <path>` leaves in `--out` all the files of that folder;
//! - `performs <ms>` is somebody who sings the song well, for others too, and `performs <ms> <alone>`
//!   closes after a pause of those milliseconds. `follows` plays what comes of them: see [`live`]. They note what they are told in `orders` and in `heard`.
//!
//! As the real one, only `sing` and `listen` take `--clean`, with `1` or `0`.
//!
//! With a file `loudness` next to it, every song that it prepares is that loud. A song that is sung for
//! others has no key of its own, and one that nobody can sing in is an error: see [`Key`].

#[path = "karaoke_live.rs"]
mod live;

use crate::{append, arg_value, note_pid, say, sleep_forever};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::Path;
use std::time::Duration;

const PREPARES: &str = r#"{"type":"ready","protocol":1,"total":10}
{"type":"progress","done":5,"total":10}
{"type":"progress","done":10,"total":10}
song 100000
{"type":"done"}"#;

const SINGS: &str = r#"{"type":"ready","protocol":1,"ms":100000}
orders"#;

const HEARS: &str = "follows";

const LISTENS: &str = r#"{"type":"ready","protocol":1}
{"type":"voice","note":57.12,"level":0.61}
orders"#;

const MEASURES: &str = r#"{"type":"ready","protocol":1,"total":8}
{"type":"progress","done":4,"total":8}
{"type":"progress","done":8,"total":8}
{"type":"delay","ms":120}
{"type":"done","ended":true}"#;

const FINDS: &str = r#"{"type":"devices","protocol":1,"microphones":[{"id":"usb","name":"Micrófono (USB)","default":true}],"outputs":[{"id":"hdmi","name":"Tele","default":false}]}
{"type":"done"}"#;

const TEMPLATE: &str = r#"{"type":"ready","protocol":1}
paper
{"type":"done"}"#;

const CHARACTER: &str = r#"{"type":"ready","protocol":1}
drawn
{"type":"done"}"#;

const STAGE_TEMPLATE: &str = r#"{"type":"ready","protocol":1}
stage-paper
{"type":"done"}"#;

const ART: &str = r#"{"type":"ready","protocol":1}
included
{"type":"done"}"#;
/// Those that come with Karaoke.
const INCLUDED: [&str; 11] = [
    "theater-sky",
    "theater-drape",
    "theater-props",
    "patio-sky",
    "patio-drape",
    "patio-props",
    "terrace-sky",
    "terrace-drape",
    "terrace-props",
    "kiri",
    "amate",
];

const STAGE: &str = r#"{"type":"ready","protocol":1}
stage-drawn
{"type":"done"}"#;

/// The notes of the voice of every song: from, to, and which one.
const NOTES: [(u64, u64, f64); 2] = [(10_000, 11_900, 57.1), (13_000, 15_000, 60.0)];

pub fn karaoke(me: Option<&Path>, argv: &[String]) -> i32 {
    let me = me.expect("its path");
    let does = argv.first().expect("what to do").as_str();
    let usual = match does {
        "prepare" => PREPARES,
        "sing" => SINGS,
        "hear" => HEARS,
        "listen" => LISTENS,
        "delay" => MEASURES,
        "devices" => FINDS,
        "template" => TEMPLATE,
        "character" => CHARACTER,
        "stage-template" => STAGE_TEMPLATE,
        "stage" => STAGE,
        "art" => ART,
        other => panic!("{other} is not for ymd to ask yet"),
    };
    let takes = match arg_value(argv, "--clean") {
        Some(clean) => matches!((does, clean), ("sing" | "listen", "0" | "1")),
        None => true,
    };
    if !takes {
        say(r#"{"type":"error","kind":"internal","detail":"it does not know --clean"}"#);
        return 1;
    }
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
                answer(&orders, Key::of(argv));
                return 0;
            }
            ("voice", what) => sing(what),
            ("paper", _) => leave_paper(argv, "character.json", WRITTEN),
            ("stage-paper", _) => leave_paper(argv, "stage.json", STAGE_WRITTEN),
            ("included", _) => leave_included(argv),
            ("copy", from) => {
                let out = Path::new(arg_value(argv, "--out").expect("--out"));
                for file in std::fs::read_dir(from).expect("a folder") {
                    let file = file.expect("a file");
                    std::fs::copy(file.path(), out.join(file.file_name())).expect("a copy");
                }
            }
            ("drawn", _) => {
                if let Err(why) = leave_character(argv) {
                    return wrong("character", why);
                }
            }
            ("stage-drawn", _) => {
                if let Err(why) = leave_stage(argv) {
                    return wrong("stage", why);
                }
            }
            ("performs", how) => {
                let mut how = how.split(' ').map(|n| n.parse().expect("milliseconds"));
                let step = how.next().expect("how fast");
                live::performs(argv, step, how.next().map(Duration::from_millis), &orders);
                return 0;
            }
            ("follows", _) => {
                live::follows(argv, &me.with_file_name("heard").to_string_lossy());
                return 0;
            }
            _ => say(line),
        }
    }
    0
}

/// Each one has the header of a WebP and, after it, its name.
fn leave_included(argv: &[String]) {
    let out = Path::new(arg_value(argv, "--out").expect("--out"));
    for name in INCLUDED {
        let size = u32::try_from(name.len() + 4).expect("a short name");
        let file = [b"RIFF", &size.to_le_bytes()[..], b"WEBP", name.as_bytes()].concat();
        std::fs::write(out.join(format!("{name}.webp")), file).expect("a drawing");
    }
}

fn leave_song(me: &Path, argv: &[String], ms: u64) {
    let out = Path::new(arg_value(argv, "--out").expect("--out"));
    for track in ["--voice", "--instrumental"] {
        std::fs::metadata(arg_value(argv, track).expect(track)).expect("the track");
    }
    let voice = std::fs::read(me.with_file_name("voice"));
    std::fs::write(out.join("voice.opus"), voice.unwrap_or(b"100 s".into())).expect("the voice");
    std::fs::write(out.join("instrumental.opus"), "100 s").expect("the music");
    let note = |at: u64| {
        NOTES
            .iter()
            .find(|(from, to, _)| (*from..*to).contains(&at))
    };
    let moments = || (0..ms.min(1_000_000) / 10).map(|moment| note(moment * 10));
    let pitch: Vec<_> = moments().map(|note| note.map(|note| note.2)).collect();
    let sure: Vec<_> = moments()
        .map(|n| if n.is_some() { 93 } else { 0 })
        .collect();
    let notes = NOTES.iter().filter(|(_, to, _)| *to <= ms);
    let loudness = std::fs::read(me.with_file_name("loudness"));
    let loudness: Value = loudness.map_or(json!([0, 0.31]), |text| {
        serde_json::from_slice(&text).expect("how loud it is")
    });
    // More than ymd reads of it.
    let sheet = json!({
        "version": 1, "ms": ms, "notes": notes.collect::<Vec<_>>(), "bpm": null, "beats": null,
        "melody": { "pitch": pitch, "sure": sure }, "loudness": loudness,
    });
    std::fs::write(out.join("song.json"), sheet.to_string()).expect("the song");
}

/// The data of who draws, as in `docs/specs/personajes.md`.
const WRITTEN: &str = r##"{
  "version": 1,
  "name": "Luna",
  "author": "Ana",
  "license": "CC-BY-4.0",
  "face": { "ink": "#2a1840", "eye": [19, 27] }
}"##;

/// That of a stage. It has no colors and no points.
const STAGE_WRITTEN: &str = r#"{
  "version": 1,
  "name": "Azotea",
  "author": "Ana",
  "license": "CC-BY-4.0"
}"#;

/// Says what is wrong with what somebody drew, and how the program ends.
fn wrong(kind: &str, why: &str) -> i32 {
    let detail = "what the program says";
    say(&json!({ "type": "error", "kind": kind, "why": why, "detail": detail }).to_string());
    1
}

fn leave_paper(argv: &[String], data: &str, written: &str) {
    let out = Path::new(arg_value(argv, "--out").expect("--out"));
    for (name, what) in [
        ("sheet.png", "blank"),
        ("guide.png", "cells"),
        (data, written),
    ] {
        let mut file = std::fs::File::create_new(out.join(name)).expect("a new file");
        file.write_all(what.as_bytes())
            .expect("what there is to paint");
    }
}

/// Or what is wrong with it.
fn leave_character(argv: &[String]) -> Result<(), &'static str> {
    const SHEET: &[u8] = include_bytes!("../fixtures/gallery/xolo-1.1.png");
    const DATA: &str = include_str!("../fixtures/gallery/character.json");
    let folder = Path::new(arg_value(argv, "--in").expect("--in"));
    let written = std::fs::read(folder.join("character.json")).map_err(|_| "missing")?;
    std::fs::metadata(folder.join("sheet.png")).map_err(|_| "missing")?;
    let written: Value = serde_json::from_slice(&written).map_err(|_| "data")?;
    let mut data: Value = serde_json::from_str(DATA).expect("a character");
    for text in ["name", "author", "license"] {
        data[text] = written.get(text).ok_or("text")?.clone();
    }
    let out = Path::new(arg_value(argv, "--out").expect("--out"));
    std::fs::write(out.join("sheet.png"), SHEET).expect("the sheet");
    std::fs::write(out.join("small.png"), SHEET).expect("the small one");
    std::fs::write(out.join("character.json"), data.to_string()).expect("the data");
    Ok(())
}

/// Or what is wrong with it. As the real one, it only takes the fields that it knows.
fn leave_stage(argv: &[String]) -> Result<(), &'static str> {
    const SHEET: &[u8] = include_bytes!("../fixtures/stages/patio-1.1.png");
    const SMALL: &[u8] = include_bytes!("../fixtures/stages/patio-1.1-small.png");
    const DATA: &str = include_str!("../fixtures/stages/stage.json");
    const FIELDS: [&str; 4] = ["version", "name", "author", "license"];
    let folder = Path::new(arg_value(argv, "--in").expect("--in"));
    let written = std::fs::read(folder.join("stage.json")).map_err(|_| "missing")?;
    std::fs::metadata(folder.join("sheet.png")).map_err(|_| "missing")?;
    let written: Value = serde_json::from_slice(&written).map_err(|_| "data")?;
    let fields = written.as_object().ok_or("data")?;
    if !fields.keys().all(|name| FIELDS.contains(&name.as_str())) {
        return Err("data");
    }
    let mut data: Value = serde_json::from_str(DATA).expect("a stage");
    for text in ["name", "author", "license"] {
        data[text] = written.get(text).ok_or("text")?.clone();
    }
    let out = Path::new(arg_value(argv, "--out").expect("--out"));
    std::fs::write(out.join("sheet.png"), SHEET).expect("the sheet");
    std::fs::write(out.join("small.png"), SMALL).expect("the small one");
    std::fs::write(out.join("stage.json"), data.to_string()).expect("the data");
    Ok(())
}

/// Somebody sings, some thirty times a second.
fn sing(what: &str) {
    let what: Vec<f64> = what
        .split(' ')
        .map(|n| n.parse().expect("a number"))
        .collect();
    let (from, to) = (what[0] as u64, what[1] as u64);
    for ms in (from..to).step_by(33) {
        say(&json!({ "type": "voice", "ms": ms, "note": what[2], "level": what[3] }).to_string());
    }
}

/// How much lower or higher it sounds, as `--key` and the order `key` say.
struct Key {
    semitones: i64,
    shared: bool,
}

impl Key {
    fn of(argv: &[String]) -> Self {
        let mut key = Self {
            semitones: 0,
            shared: arg_value(argv, "--share").is_some(),
        };
        if let Some(semitones) = arg_value(argv, "--key") {
            let semitones = semitones.parse().expect("a whole number");
            assert!(key.changes(semitones), "the original one is not said");
        }
        key
    }

    /// Whether it sounds different now.
    fn changes(&mut self, semitones: i64) -> bool {
        assert!(!self.shared, "it is sung for others");
        assert!((-6..=6).contains(&semitones), "{semitones} is not a key");
        std::mem::replace(&mut self.semitones, semitones) != semitones
    }

    fn is_ordered(&mut self, order: &Value) -> bool {
        self.changes(order["semitones"].as_i64().expect("a whole number"))
    }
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

fn answer(orders: &str, mut key: Key) {
    let (mut playing, mut microphone, mut ms) = (false, false, 0);
    while let Some(order) = order(orders) {
        match order["do"].as_str().expect("what to do") {
            // It already plays.
            "play" if playing => continue,
            "play" => (playing, microphone) = (true, order["microphone"] == true),
            "pause" if !playing => continue,
            "pause" => playing = false,
            "seek" => ms = order["ms"].as_u64().expect("where to"),
            // It goes on in the same place, and says so. In pause there is nothing to say.
            "key" if key.is_ordered(&order) && playing => {}
            "key" | "volume" | "alive" | "delay" => continue,
            other => panic!("{other} is not an order"),
        }
        let line = if playing {
            json!({ "type": "playing", "ms": ms, "microphone": microphone })
        } else {
            json!({ "type": "paused", "ms": ms, "why": "asked" })
        };
        say(&line.to_string());
    }
}
