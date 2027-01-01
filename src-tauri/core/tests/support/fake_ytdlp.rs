//! Test stand-in for yt-dlp. Owners: test-infra (H, script mode) and jobs (B, built-in scenarios).
//! Built only with `--features test-support`; integration tests get its path from
//! `env!("CARGO_BIN_EXE_fake-ytdlp")`. Never bundled.
//!
//! Behaviour (all optional, via env vars):
//! - `FAKE_YTDLP_ARGV_FILE`: append this invocation's argv as one JSON array per line, so tests can
//!   assert exactly what ymd passed (argv only, never a shell). Without it, the same goes to
//!   `<this program>.argv`, if there is such a file.
//! - `FAKE_YTDLP_VERSION`: what `--version` prints (default `2026.10.07`).
//! - `FAKE_YTDLP_SCRIPT`: path to a script; one directive per line (blank lines / `#` ignored):
//!   `out <text>`   print a line on stdout        `err <text>`   print a line on stderr
//!   `sleep <ms>`   wait                          `hang`         sleep forever (cancel tests)
//!   `touch <path>` create a file (+ parents)     `exit <code>`  stop with that exit code
//!   `cat <path>`   copy a file to stdout (e.g. a recorded `-J` JSON fixture)
//!   `leave <path>` leave a process behind that holds the output for a minute; its pid goes there
//!   Text and paths expand `{arg:-o}` / `{arg:-P}` (value after that flag; `-P` defaults to
//!   `.`), `{cwd}`, `{pid}` and `{env:NAME}`.
//! - Otherwise a built-in scenario, from `FAKE_YTDLP_SCENARIO` or else from the URL
//!   (`fake://<scenario>[/<arg>]`, so tests running in parallel can each pick their own; as
//!   `https://fake.example/<scenario>[/<arg>][?…]` for who only takes web pages):
//!   - `success[/<id>]` (default): one item, always with the same title; video (merge) or audio
//!     (`-x`) depending on argv;
//!   - `sized/<n>`: the same, with a file of n bytes, unless the argv asks for a height of 480 or
//!     less;
//!   - `titled/<n>`: the same, with a title of n characters that are not ASCII;
//!   - `playlist[/<ms>]`: three items (or the `--playlist-items` given), `<ms>` per step;
//!   - `playlist-fail`: the same, but the second item is unavailable: like yt-dlp, it goes on
//!     with the rest and exits 1;
//!   - `slow[/<ms>]`: like `success` with 20 steps of 100 ms (or `<ms>`) each;
//!   - `error/<fixture>`: prints `tests/fixtures/stderr/<fixture>.txt` to stderr, exits 1
//!     (`error-bot`, `error-private`, `error-ffmpeg` are aliases); like yt-dlp, it leaves the
//!     warnings out with `--no-warnings`;
//!   - `warned/<fixture>`: prints that fixture and exits 0, like yt-dlp when
//!     `--ignore-no-formats-error` turns what went wrong into a warning;
//!   - `hang`: starts downloading, spawns a grandchild (`sleep`), writes `<temp>/pids.txt`
//!     ("<own pid> <grandchild pid>") and a `.part` file, then never exits;
//!   - `hang-once[/pp]`: like `hang` while there is no `<temp>/pids.txt`, then like `success`, so
//!     a job can be stopped and resumed; `/pp` hangs in the first postprocessor;
//!   - `playlist-hang`: like `playlist`, hanging once in the second item;
//!   - `sleep[/<ms>]`: never exits (or after `<ms>`);
//!   - `breed`: starts another program every few milliseconds, which shares its output for 20 s,
//!     and never exits;
//!   - `orphan`: like `success`, but leaves a process behind that keeps its output open for up to
//!     a minute; its pid goes to `<home>/orphan.pid` so the test can end it;
//!   - `json/<path>`: prints that file (what the site says of a video) and appends its argv, one
//!     JSON array per line, to `<path>.argv`;
//!   - `probe-video` / `probe-playlist`, or any scenario with `-J`: prints the recorded real
//!     `-J` fixture (`playlist` scenarios print the playlist one).
//!
//! Built-in scenarios behave like the real yt-dlp for the argv ymd builds (`ytdlp::args`): they
//! parse `-P home:/temp:`, `-o`, `--print`, `--progress-template`, `-x`, `--audio-format`,
//! `--merge-output-format`, `--playlist-items`, `--download-archive` (items listed there are
//! skipped, saved ones are added), `--simulate` (nothing is saved) and `-- <url>`, leave a file that is already there as it is, render the requested marker
//! templates (`YMD|{json}`, `YMD_META|`, `YMD_ITEM|`, `YMD_FILE|` on stdout; `YMD_PP|` on stderr)
//! with a subset of yt-dlp's output-template syntax, and write a real file under `home:`. When
//! the argv carries no templates, ymd's default ones are used and the plain
//! `[download] Downloading item N of M` lines are printed too (non-quiet mode).
//! `FAKE_YTDLP_DELAY_MS` overrides the per-step delay.
//!
//! With `--load-info-json` it downloads a caption track of that file, whose `url` says what to do:
//! `copy:<path>` saves that file as `<home>/captions.<language>.<ext>`, `error:<fixture>` and
//! `warned:<fixture>` are the scenarios above, `flood` never stops sending and `hang` never ends. Its argv goes to the same
//! `.argv` file.
//!
//! Named `ffprobe`, it prints the number the file it is asked about starts with: its duration. Asked
//! for JSON, it adds a title, a cover and, unless the file says `mute`, sound. A file may also say
//! `by <artist>` or `untagged`, that it is only known by its name (`noise`), why it is not read
//! (`unreadable <why>`), or `asleep`, and then there is no answer.
//! Named `ffmpeg`, it takes the audio out of that file: what comes after its first line, or
//! nothing at all from a file that says `mute`. Asked for anything else, it writes its argv as a
//! JSON line, or fails with what the file says after `unsavable`. If the file says `swollen <n>`,
//! the pieces of more than n seconds are too large for Telegram. If it says `cover damaged`, its
//! cover has no size and cannot be copied; if it says `cover stuck`, it cannot be taken out. If it
//! says `film`, FFprobe sees a video in it. Asked to put captions in the picture, it writes them
//! below its argv, and says how it goes; if the file says `slowly <path>`, half way it writes that
//! file and waits until somebody deletes it.
//! Named `ymd-separate`, it reads that audio like `ymd-transcribe`: see [`separator`].
//! Named `ymd-karaoke`, it prepares and plays a song, and reads a character: see [`karaoke`].
//! Named `ymd-translate`, it shouts the sentences: see [`translator`].
//! Named `ymd-transcribe`, it reads that audio and does what each line says: `{…}` is said as it
//! is, `argv <path>` adds its arguments to a file as a JSON line, `pid <path>` its process id,
//! `endless` says a line that never ends, and `hang` and `exit <code>` are those of the scripts.
//! A line that starts with `auto:` is only for when it may use the graphics card.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

mod karaoke;

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let me = std::env::args().next().map(PathBuf::from);
    let name = me.as_deref().and_then(Path::file_stem);
    match name.and_then(|name| name.to_str()) {
        Some(name @ ("ffmpeg" | "ffprobe")) if argv == ["-version"] => {
            say(&format!("{name} version 8.0-fake"));
            std::process::exit(0);
        }
        Some("ffprobe") => std::process::exit(ffprobe(&argv)),
        Some("ffmpeg") => std::process::exit(ffmpeg(&argv)),
        Some("ymd-transcribe") => std::process::exit(transcriber(&argv)),
        Some("ymd-translate") => std::process::exit(translator(&argv)),
        Some("ymd-separate") => std::process::exit(separator(me.as_deref(), &argv)),
        Some("ymd-karaoke") => std::process::exit(karaoke::karaoke(me.as_deref(), &argv)),
        _ => {}
    }

    let beside = me.map(|me| me.with_extension("argv"));
    let beside = beside.filter(|file| file.exists());
    let asked = std::env::var_os("FAKE_YTDLP_ARGV_FILE").map(PathBuf::from);
    if let Some(file) = asked.or(beside) {
        let line = serde_json::to_string(&argv).expect("argv is serialisable");
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)
            .expect("open the file of the argv");
        writeln!(f, "{line}").expect("write argv");
    }

    // Like yt-dlp, rewrite the `--cookies` jar (here: append a line), so tests can tell which
    // file was handed over. A missing jar is an error, as in yt-dlp.
    if let Some(jar) = argv
        .iter()
        .position(|a| a == "--cookies")
        .and_then(|i| argv.get(i + 1))
    {
        let mut f = match std::fs::OpenOptions::new().append(true).open(jar) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("ERROR: cannot open cookies file {jar}: {e}");
                std::process::exit(1);
            }
        };
        writeln!(f, "# rewritten by fake-ytdlp").expect("write jar");
    }

    if argv.iter().any(|a| a == "--version") {
        let v = std::env::var("FAKE_YTDLP_VERSION").unwrap_or_else(|_| "2026.10.07".into());
        println!("{v}");
        return;
    }

    if let Some(path) = std::env::var_os("FAKE_YTDLP_SCRIPT") {
        let script = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read FAKE_YTDLP_SCRIPT {path:?}: {e}"));
        std::process::exit(run(&script, &argv));
    }

    std::process::exit(scenario(&argv));
}

// ───────────────────────────── Captions ─────────────────────────────

fn ffprobe(argv: &[String]) -> i32 {
    let file = arg_value(argv, "-i").unwrap_or_default();
    let file = file.strip_prefix("file:").unwrap_or(file);
    let json = arg_value(argv, "-of") == Some("json");
    match std::fs::read_to_string(file) {
        Ok(text) if json => {
            if text.lines().any(|line| line == "asleep") {
                sleep_forever();
            }
            let mut lines = text.lines();
            if let Some(why) = lines.find_map(|line| line.strip_prefix("unreadable ")) {
                say("{\n\n}");
                say_err(why);
                return 1;
            }
            say(&about(&text).to_string());
        }
        Ok(text) => say(text.split_whitespace().next().unwrap_or("N/A")),
        Err(e) => {
            say_err(&format!("{file}: {e}"));
            return 1;
        }
    }
    0
}

fn about(text: &str) -> serde_json::Value {
    let mut cover = serde_json::json!({
        "index": 1, "codec_type": "video", "codec_name": "mjpeg",
        "disposition": { "attached_pic": 1 },
    });
    if text.lines().any(|line| line == "cover damaged") {
        cover["width"] = 0.into();
        cover["height"] = 0.into();
    }
    let sound = serde_json::json!({ "index": 0, "codec_type": "audio", "codec_name": "aac" });
    let mut streams = vec![cover];
    if text.lines().any(|line| line == "film") {
        streams.push(serde_json::json!({
            "index": 2, "codec_type": "video", "codec_name": "h264", "width": 1920, "height": 1080,
        }));
    }
    if !text.ends_with("mute") {
        streams.push(sound);
    }
    let mut tags = serde_json::json!({ "TITLE": "Una canción" });
    for line in text.lines() {
        if let Some(artist) = line.strip_prefix("by ") {
            tags["ARTIST"] = artist.into();
        }
        if line == "untagged" {
            tags = serde_json::json!({ "encoder": "Lavf" });
        }
    }
    let score = if text.lines().any(|line| line == "noise") {
        1
    } else {
        100
    };
    let duration = text.split_whitespace().next();
    let format = serde_json::json!({ "duration": duration, "tags": tags, "probe_score": score });
    serde_json::json!({ "streams": streams, "format": format })
}

fn ffmpeg(argv: &[String]) -> i32 {
    let path = |arg: &str| arg.strip_prefix("file:").unwrap_or(arg).to_string();
    let to = path(argv.last().expect("where to write"));
    if !to.ends_with(".pcm") {
        return ffmpeg_saves(argv, &to);
    }
    let from = path(arg_value(argv, "-i").expect("-i"));
    let text = std::fs::read_to_string(from).expect("read the video");
    let audio = text.split_once('\n').map_or("", |(_, audio)| audio);
    if audio.trim() == "mute" {
        say_err("Stream map '0:a:0' matches no streams.");
        return 1;
    }
    std::fs::write(to, audio).expect("write the audio");
    0
}

fn ffmpeg_saves(argv: &[String], to: &str) -> i32 {
    let inputs = argv.windows(2).filter(|pair| pair[0] == "-i");
    let files = inputs.map(|pair| pair[1].strip_prefix("file:").expect("a path"));
    // The tracks are there, and are not text.
    let read = files.map(|file| std::fs::read(file).expect("read what it is made from"));
    let texts: Vec<_> = read
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .collect();
    let why = texts.iter().flat_map(|text| text.lines());
    let mut why = why.filter_map(|line| line.strip_prefix("unsavable "));
    if let Some(why) = why.next() {
        say_err(why);
        return 1;
    }
    let says = |what| {
        texts
            .iter()
            .any(|text| text.lines().any(|line| line == what))
    };
    let maps = |what: &[&str]| after_map(argv).any(|stream| what.contains(&stream));
    if says("cover damaged") && maps(&["1:1", "0:v"]) {
        say_err("Could not write header (incorrect codec parameters ?): Invalid argument");
        return 1;
    }
    if says("cover stuck") && argv.iter().any(|arg| arg == "image2") {
        say_err("Error submitting a packet to the muxer: Invalid argument");
        return 1;
    }
    let lines = texts.iter().flat_map(|text| text.lines());
    let most = lines
        .filter_map(|line| line.strip_prefix("swollen "))
        .next();
    let most = most.and_then(|n| n.trim_matches(['\0', ' ']).parse::<f64>().ok());
    let seconds = arg_value(argv, "-t").and_then(|t| t.parse::<f64>().ok());
    let has_captions = arg_value(argv, "-vf").is_some_and(|vf| vf.contains("subtitles="));
    let mut argv = serde_json::to_string(argv).expect("argv is serialisable");
    if has_captions {
        put_captions_in(&texts);
        let captions = std::fs::read_to_string("captions.srt").expect("read the captions");
        argv = format!("{argv}\n{captions}");
    }
    std::fs::write(to, argv).expect("write the file");
    if most
        .zip(seconds)
        .is_some_and(|(most, seconds)| seconds > most)
    {
        let file = std::fs::File::options().write(true).open(to);
        file.and_then(|f| f.set_len(50_000_001)).expect("swell it");
    }
    0
}

/// Says how it goes, like FFmpeg with `-progress`.
fn put_captions_in(texts: &[String]) {
    let text = texts.first().expect("a video");
    let seconds = text.split_whitespace().next().and_then(|n| n.parse().ok());
    let seconds: f64 = seconds.expect("its duration");
    let at = |seconds: f64| {
        say(&format!(
            "out_time_us={:.0}\nprogress=continue",
            seconds * 1e6
        ))
    };
    at(seconds / 2.0);
    let mut wait = text.lines().filter_map(|line| line.strip_prefix("slowly "));
    if let Some(file) = wait.next() {
        std::fs::write(file, "half way").expect("say that it waits");
        while Path::new(file).exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    at(seconds);
}

/// The streams an argv of FFmpeg takes.
fn after_map(argv: &[String]) -> impl Iterator<Item = &str> {
    let pairs = argv.windows(2).filter(|pair| pair[0] == "-map");
    pairs.map(|pair| pair[1].as_str())
}

/// Besides what the transcriber does, `tracks` leaves both of them, `music` leaves nothing in that of
/// the voice, `short` leaves one that is not whole and `wait <path>` waits for that file. A file
/// `probe` next to the program is what it says of the graphics card, or a script with `pid <path>`
/// and `hang`. A file `separate` there goes before what the audio says.
fn separator(me: Option<&Path>, argv: &[String]) -> i32 {
    if argv.iter().any(|a| a == "--probe") {
        let script = me.expect("its path").with_file_name("probe");
        let yes = r#"{"type":"probe","protocol":1,"gpu":true}"#;
        let script = std::fs::read_to_string(script).unwrap_or(yes.into());
        for line in script.lines() {
            match line.split_once(' ').unwrap_or((line, "")) {
                ("pid", to) => note_pid(to),
                ("hang", _) => sleep_forever(),
                _ => say(line),
            }
        }
        return 0;
    }
    let audio = std::fs::read(arg_value(argv, "--audio").expect("--audio")).expect("read it");
    let length = audio.len();
    let script = me.expect("its path").with_file_name("separate");
    let audio = std::fs::read(script).unwrap_or(audio);
    let out = Path::new(arg_value(argv, "--out").expect("--out"));
    let leave = |name: &str, sound: u8, len: usize| {
        std::fs::write(out.join(name), vec![sound; len]).expect("write the track");
    };
    let script = String::from_utf8(audio).expect("a script");
    for line in script.lines() {
        match line.split_once(' ').unwrap_or((line, "")) {
            ("tracks", _) => {
                leave("voice.pcm", b'~', length);
                leave("instrumental.pcm", b'~', length);
            }
            ("music", _) => {
                leave("voice.pcm", 0, length);
                leave("instrumental.pcm", b'~', length);
            }
            ("short", _) => {
                leave("voice.pcm", b'~', length);
                leave("instrumental.pcm", b'~', length - 1);
            }
            ("wait", file) => {
                while !Path::new(file).exists() {
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            ("argv", to) => append(to, &serde_json::to_string(argv).expect("argv")),
            ("pid", to) => note_pid(to),
            ("exit", code) => return code.parse().expect("an exit code"),
            ("hang", _) => sleep_forever(),
            // It is for FFmpeg.
            ("unsavable" | "cover" | "film" | "slowly", _) => {}
            _ => say(line),
        }
    }
    0
}

fn transcriber(argv: &[String]) -> i32 {
    let audio = arg_value(argv, "--audio").expect("--audio");
    let script = std::fs::read_to_string(audio).expect("read the audio");
    let auto = arg_value(argv, "--backend") == Some("auto");
    for line in script.lines() {
        let line = match line.strip_prefix("auto:") {
            Some(_) if !auto => continue,
            Some(line) => line,
            None => line,
        };
        match line.split_once(' ').unwrap_or((line, "")) {
            ("argv", to) => append(to, &serde_json::to_string(argv).expect("argv")),
            ("pid", to) => note_pid(to),
            ("exit", code) => return code.parse().expect("an exit code"),
            ("hang", _) => sleep_forever(),
            ("endless", _) => loop {
                if std::io::stdout().write_all(&[b' '; 4096]).is_err() {
                    return 1;
                }
            },
            _ => say(line),
        }
    }
    0
}

/// Shouts the sentences instead of translating them. Its models folder has a file `script` when a
/// test wants something else: lines like those of the transcriber, or `translate`.
fn translator(argv: &[String]) -> i32 {
    let models = Path::new(arg_value(argv, "--models").expect("--models"));
    let text = arg_value(argv, "--text").expect("--text");
    let text = std::fs::read_to_string(text).expect("read the sentences");
    append(
        &models.join("argv").to_string_lossy(),
        &serde_json::to_string(argv).expect("argv"),
    );
    append(&models.join("texts").to_string_lossy(), &text);
    let to = arg_value(argv, "--to").expect("--to");
    let from = arg_value(argv, "--from").unwrap_or("en");
    let route = if from == "en" || to == "en" {
        vec![format!("{from}-{to}")]
    } else {
        vec![format!("{from}-en"), format!("en-{to}")]
    };
    let there = |pair: &&String| models.join(pair).join("model.bin").is_file();
    let missing: Vec<_> = route.iter().filter(|p| !there(p)).collect();
    let error = |kind: &str| serde_json::json!({ "type": "error", "kind": kind, "detail": "why", "from": from, "pairs": missing });
    if from == to {
        say(&error("same").to_string());
        return 1;
    }
    if !missing.is_empty() {
        say(&error("missing").to_string());
        return 1;
    }
    let script = std::fs::read_to_string(models.join("script")).unwrap_or("translate".into());
    for line in script.lines() {
        match line.split_once(' ').unwrap_or((line, "")) {
            ("translate", _) => {
                let ready = serde_json::json!({ "type": "ready", "protocol": 1, "from": from, "route": route });
                say(&ready.to_string());
                let total = text.lines().count();
                for (done, line) in (1..).zip(text.lines()) {
                    let mut line: serde_json::Value = serde_json::from_str(line).expect("JSON");
                    let shout = line["text"].as_str().expect("a text").to_uppercase();
                    line["type"] = "sentence".into();
                    line["text"] = shout.into();
                    say(&line.to_string());
                    let progress =
                        serde_json::json!({ "type": "progress", "done": done, "total": total });
                    say(&progress.to_string());
                }
                say(r#"{"type":"done"}"#);
            }
            ("pid", to) => note_pid(to),
            ("exit", code) => return code.parse().expect("an exit code"),
            ("hang", _) => sleep_forever(),
            _ => say(line),
        }
    }
    0
}

/// Adds its pid to `to`, and holds `<to>.<pid>` for as long as it runs: once it is gone, Windows
/// soon gives the number to another program.
fn note_pid(to: &str) {
    let pid = std::process::id().to_string();
    let held = std::fs::File::create(format!("{to}.{pid}")).expect("create the file to hold");
    held.lock().expect("hold it");
    // Closed, it would no longer be held.
    std::mem::forget(held);
    append(to, &pid);
}

fn append(to: &str, line: &str) {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(to);
    writeln!(file.expect("open the file"), "{line}").expect("write the line");
}

/// Notes the argv next to the file behind a `fake://json/<path>` link.
fn note_argv(url: &str, argv: &[String]) {
    let Some(path) = url.strip_prefix("fake://json/") else {
        return;
    };
    let line = serde_json::to_string(argv).expect("argv is serialisable");
    append(&format!("{path}.argv"), &line);
}

/// `--load-info-json`: saves the caption track that was asked for.
fn save_captions(info: &str, argv: &[String]) -> i32 {
    let info = std::fs::read_to_string(info).expect("read the info JSON");
    let info: serde_json::Value = serde_json::from_str(&info).expect("info JSON");
    note_argv(info["webpage_url"].as_str().unwrap_or_default(), argv);
    let auto = argv.iter().any(|a| a == "--write-auto-subs");
    let list = if auto {
        "automatic_captions"
    } else {
        "subtitles"
    };
    let wanted = arg_value(argv, "--sub-langs").expect("--sub-langs");
    let wanted = regex::Regex::new(&format!("^(?:{wanted})$")).expect("a regular expression");
    let formats = arg_value(argv, "--sub-format").expect("--sub-format");
    let home = arg_value(argv, "-P").expect("-P");
    let home = Path::new(home.strip_prefix("home:").unwrap_or(home));
    for (key, entries) in info[list].as_object().into_iter().flatten() {
        if !wanted.is_match(key) {
            continue;
        }
        let has = |ext: &str| entries.as_array()?.iter().find(|e| e["ext"] == ext);
        let Some(entry) = formats.split('/').find_map(has) else {
            continue;
        };
        let ext = entry["ext"].as_str().unwrap_or_default();
        match entry["url"].as_str().unwrap_or_default().split_once(':') {
            Some(("copy", from)) => {
                let to = home.join(format!("captions.{key}.{ext}"));
                std::fs::copy(from, to).expect("save the captions");
            }
            Some((scenario, fixture)) => {
                return stderr_fixture(fixture, scenario == "error", false)
            }
            None if entry["url"] == "flood" => {
                flood(&home.join(format!("captions.{key}.{ext}.part")))
            }
            None => sleep_forever(),
        }
    }
    0
}

/// A download without end; it gives up at 400 MB so that a failed test does not fill the disk.
fn flood(to: &Path) {
    let mut file = std::fs::File::create(to).expect("create the captions");
    let piece = vec![b' '; 1024 * 1024];
    for _ in 0..400 {
        file.write_all(&piece).expect("write the captions");
        std::thread::sleep(Duration::from_millis(10));
    }
}

// ───────────────────────────── Script mode (H) ─────────────────────────────

/// Executes a script; returns the exit code.
fn run(script: &str, argv: &[String]) -> i32 {
    let stdout = std::io::stdout();
    let stderr = std::io::stderr();
    for raw in script.lines() {
        let line = raw.trim_end();
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
        let rest = expand(rest, argv);
        match cmd {
            "out" => {
                let mut o = stdout.lock();
                let _ = writeln!(o, "{rest}");
                let _ = o.flush();
            }
            "err" => {
                let mut e = stderr.lock();
                let _ = writeln!(e, "{rest}");
                let _ = e.flush();
            }
            "sleep" => std::thread::sleep(Duration::from_millis(rest.trim().parse().unwrap_or(0))),
            "hang" => sleep_forever(),
            "touch" => {
                let p = PathBuf::from(rest.trim());
                if let Some(dir) = p.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                std::fs::write(&p, b"fake media").unwrap_or_else(|e| panic!("touch {p:?}: {e}"));
            }
            "cat" => {
                let body = std::fs::read_to_string(rest.trim())
                    .unwrap_or_else(|e| panic!("cat {rest:?}: {e}"));
                let mut o = stdout.lock();
                let _ = o.write_all(body.as_bytes());
                let _ = o.flush();
            }
            "leave" => leave_behind(Path::new(rest.trim())),
            "exit" => return rest.trim().parse().unwrap_or(1),
            other => panic!("fake-ytdlp: unknown directive {other:?}"),
        }
    }
    0
}

/// Value following `flag` in argv (`-o x` or `-o=x`).
fn arg_value<'a>(argv: &'a [String], flag: &str) -> Option<&'a str> {
    let eq = format!("{flag}=");
    argv.iter().enumerate().find_map(|(i, a)| {
        if a == flag {
            argv.get(i + 1).map(String::as_str)
        } else {
            a.strip_prefix(&eq)
        }
    })
}

fn expand(s: &str, argv: &[String]) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let key = &rest[start + 1..start + end];
        let value = if let Some(flag) = key.strip_prefix("arg:") {
            // `-P` defaults to the working directory, like yt-dlp's own default.
            let fallback = if flag == "-P" { "." } else { "" };
            arg_value(argv, flag).unwrap_or(fallback).to_string()
        } else if let Some(name) = key.strip_prefix("env:") {
            std::env::var(name).unwrap_or_default()
        } else if key == "cwd" {
            std::env::current_dir()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        } else if key == "pid" {
            std::process::id().to_string()
        } else {
            format!("{{{key}}}")
        };
        out.push_str(&value);
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

// ───────────────────────────── Built-in scenarios (B) ─────────────────────────────

const PROBE_VIDEO: &str = include_str!("../fixtures/ytdlp/probe_video.json");
const PROBE_PLAYLIST: &str = include_str!("../fixtures/ytdlp/probe_playlist.json");

/// Same templates `ytdlp::args::download_args` passes (used when the argv has none).
const DEFAULT_PRINTS: &[(&str, &str)] = &[
    ("before_dl", "YMD_META|%(title)j"),
    (
        "before_dl",
        "YMD_ITEM|%(playlist_autonumber)s|%(n_entries)s",
    ),
    (
        "after_move",
        "YMD_FILE|%(.{filepath,id,title,webpage_url,thumbnail,extractor_key})j",
    ),
];
const DEFAULT_PROGRESS: &[(&str, &str)] = &[
    ("download", "YMD|%(progress)j"),
    (
        "postprocess",
        "YMD_PP|%(progress.status)s|%(progress.postprocessor)s",
    ),
];

/// Options that take a value (so their value is not mistaken for the URL).
const WITH_VALUE: &[&str] = &[
    "-P",
    "--paths",
    "-o",
    "--output",
    "--print",
    "-O",
    "--progress-template",
    "--audio-format",
    "--audio-quality",
    "--merge-output-format",
    "--playlist-items",
    "-I",
    "--color",
    "--encoding",
    "-N",
    "--concurrent-fragments",
    "-r",
    "--limit-rate",
    "--proxy",
    "--socket-timeout",
    "--retries",
    "--fragment-retries",
    "--download-sections",
    "--ffmpeg-location",
    "--js-runtimes",
    "--download-archive",
    "--downloader",
    "--external-downloader",
    "--downloader-args",
    "-f",
    "--format",
    "-S",
    "--format-sort",
    "--sub-langs",
    "--sponsorblock-remove",
    "--cookies-from-browser",
    "--cookies",
    "--video-password",
    "-2",
    "--twofactor",
    "--netrc-cmd",
    "-u",
    "--username",
    "-p",
    "--password",
];

#[derive(Default, Debug)]
struct Args {
    home: Option<PathBuf>,
    temp: Option<PathBuf>,
    output: Option<String>,
    prints: Vec<(String, String)>,
    progress: Vec<(String, String)>,
    json: bool,
    simulate: bool,
    no_warnings: bool,
    extract_audio: bool,
    audio_format: Option<String>,
    merge_format: Option<String>,
    playlist_items: Option<Vec<u32>>,
    archive: Option<PathBuf>,
    format: Option<String>,
    url: Option<String>,
}

fn parse_args(argv: &[String]) -> Args {
    let mut a = Args::default();
    let mut i = 0;
    while i < argv.len() {
        let arg = argv[i].as_str();
        if arg == "--" {
            a.url = argv.get(i + 1).cloned();
            break;
        }
        let value = || argv.get(i + 1).cloned().unwrap_or_default();
        match arg {
            "-J" | "--dump-single-json" => a.json = true,
            "--simulate" => a.simulate = true,
            "--no-warnings" => a.no_warnings = true,
            "-x" | "--extract-audio" => a.extract_audio = true,
            "-P" | "--paths" => {
                let v = value();
                if let Some(p) = v.strip_prefix("home:") {
                    a.home = Some(p.into());
                } else if let Some(p) = v.strip_prefix("temp:") {
                    a.temp = Some(p.into());
                } else {
                    a.home = Some(v.into());
                }
            }
            "-o" | "--output" => a.output = Some(value()),
            "--print" | "-O" => a.prints.push(split_when(&value(), "video")),
            "--progress-template" => a.progress.push(split_when(&value(), "download")),
            "-f" | "--format" => a.format = Some(value()),
            "--audio-format" => a.audio_format = Some(value()),
            "--merge-output-format" => a.merge_format = Some(value()),
            "--download-archive" => a.archive = Some(value().into()),
            "--playlist-items" | "-I" => {
                a.playlist_items = Some(value().split(',').filter_map(|s| s.parse().ok()).collect())
            }
            _ => {}
        }
        if WITH_VALUE.contains(&arg) {
            i += 2;
        } else {
            if !arg.starts_with('-') && a.url.is_none() {
                a.url = Some(arg.to_string());
            }
            i += 1;
        }
    }
    a
}

/// `when:template` → (when, template), when `when` is a known stage/type.
fn split_when(v: &str, default: &str) -> (String, String) {
    const KNOWN: &[&str] = &[
        "pre_process",
        "after_filter",
        "video",
        "before_dl",
        "post_process",
        "after_move",
        "after_video",
        "playlist",
        "download",
        "download-title",
        "postprocess",
        "postprocess-title",
    ];
    match v.split_once(':') {
        Some((w, t)) if KNOWN.contains(&w) => (w.to_string(), t.to_string()),
        _ => (default.to_string(), v.to_string()),
    }
}

/// JSON as Python writes it: what is not ASCII goes as `\uXXXX`.
fn python_json(value: serde_json::Value) -> String {
    let mut out = String::new();
    for c in value.to_string().chars() {
        if c.is_ascii() {
            out.push(c);
            continue;
        }
        for unit in c.encode_utf16(&mut [0; 2]) {
            out.push_str(&format!("\\u{unit:04x}"));
        }
    }
    out
}

/// Minimal output-template renderer: `%(a,b|default)s`, `%(x.y)s`, `%(x)j`, `%(n)03d` and
/// `%(.{a,b})j` (an object with those fields; one that is not known is left out).
fn render(tmpl: &str, fields: &HashMap<&str, String>) -> String {
    let mut out = String::new();
    let mut rest = tmpl;
    while let Some(start) = rest.find("%(") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(close) = after.find(')') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let key = &after[..close];
        let spec_and_more = &after[close + 1..];
        let conv_len = spec_and_more
            .find(|c: char| c.is_ascii_alphabetic())
            .map(|n| n + 1)
            .unwrap_or(0);
        let (names, default) = match key.split_once('|') {
            Some((n, d)) => (n, Some(d)),
            None => (key, None),
        };
        let json = spec_and_more.starts_with('j');
        if let Some(keys) = key.strip_prefix(".{").and_then(|k| k.strip_suffix('}')) {
            let object: serde_json::Map<String, serde_json::Value> = keys
                .split(',')
                .filter_map(|k| Some((k.to_string(), fields.get(k)?.as_str().into())))
                .collect();
            out.push_str(&python_json(object.into()));
            rest = &spec_and_more[conv_len..];
            continue;
        }
        let value = names
            .split(',')
            .map(str::trim)
            .find_map(|n| {
                let v = fields.get(n)?;
                // The progress dict is already JSON; any other field is a string.
                Some(if json && n != "progress" {
                    python_json(v.as_str().into())
                } else {
                    v.clone()
                })
            })
            .or_else(|| default.map(str::to_string))
            .unwrap_or_else(|| "NA".to_string());
        out.push_str(&value);
        rest = &spec_and_more[conv_len..];
    }
    out.push_str(rest);
    out
}

fn say(line: &str) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{line}");
    let _ = o.flush();
}

fn say_err(line: &str) {
    let mut e = std::io::stderr().lock();
    let _ = writeln!(e, "{line}");
    let _ = e.flush();
}

fn sleep_forever() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

struct Item {
    index: u32,
    autonumber: u32,
    count: u32,
    title: String,
    id: String,
}

fn owned(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(w, t)| (w.to_string(), t.to_string()))
        .collect()
}

/// Starts a grandchild, notes both pids in `<temp>/pids.txt` and never returns.
fn hang(temp: &Path) -> ! {
    // Deliberately never waited: it stands in for ffmpeg/aria2c and must be taken down by ymd's
    // process-tree kill, not by us.
    #[allow(clippy::zombie_processes)]
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .env("FAKE_YTDLP_SCENARIO", "sleep")
        .env_remove("FAKE_YTDLP_SCRIPT")
        .env_remove("FAKE_YTDLP_ARGV_FILE")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn grandchild");
    let _ = std::fs::write(
        temp.join("pids.txt"),
        format!("{} {}", std::process::id(), child.id()),
    );
    sleep_forever();
}

/// Starts one program after another, so that there is always one that is only starting.
fn breed() -> ! {
    for _ in 0..300 {
        // Whoever ends this one has to end them too.
        #[allow(clippy::zombie_processes)]
        let _child = std::process::Command::new(std::env::current_exe().unwrap())
            .env("FAKE_YTDLP_SCENARIO", "sleep/20000")
            .stdin(std::process::Stdio::null())
            .spawn()
            .expect("spawn grandchild");
        std::thread::sleep(Duration::from_millis(5));
    }
    sleep_forever();
}

/// Prints a recorded stderr; returns the exit code.
fn stderr_fixture(name: &str, fails: bool, quiet: bool) -> i32 {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/stderr")
        .join(format!("{name}.txt"));
    let text = std::fs::read_to_string(&fixture)
        .unwrap_or_else(|_| format!("ERROR: fake-ytdlp: unknown fixture {name}\n"));
    if fails && !quiet {
        say_err("WARNING: fake-ytdlp is about to fail");
    }
    for line in text.lines() {
        if !(quiet && line.starts_with("WARNING:")) {
            say_err(line);
        }
    }
    i32::from(fails)
}

/// Runs a built-in scenario; returns the exit code.
fn scenario(argv: &[String]) -> i32 {
    if let Some(info) = arg_value(argv, "--load-info-json") {
        return save_captions(info, argv);
    }
    let mut args = parse_args(argv);
    let url = args.url.clone().unwrap_or_default();
    let scenario = std::env::var("FAKE_YTDLP_SCENARIO")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let page = url.split('?').next().unwrap_or_default();
            let page = page.strip_prefix("https://fake.example/");
            page.or_else(|| url.strip_prefix("fake://"))
                .map(str::to_string)
        })
        .unwrap_or_else(|| "success".to_string());
    let (name, arg) = match scenario.split_once('/') {
        Some((n, a)) => (n.to_string(), a.to_string()),
        None => (scenario.clone(), String::new()),
    };
    let (name, arg) = match name.as_str() {
        "error-bot" => ("error".to_string(), "bot_check".to_string()),
        "error-private" => ("error".to_string(), "private".to_string()),
        "error-ffmpeg" => ("error".to_string(), "ffmpeg_missing".to_string()),
        _ => (name, arg),
    };

    match name.as_str() {
        "success" | "sized" | "titled" | "playlist" | "playlist-fail" | "playlist-hang"
        | "slow" | "hang" | "hang-once" | "orphan" => {}
        "sleep" => {
            let Ok(ms) = arg.parse() else { sleep_forever() };
            std::thread::sleep(Duration::from_millis(ms));
            return 0;
        }
        "breed" => breed(),
        "probe-video" => {
            say(PROBE_VIDEO.trim());
            return 0;
        }
        "probe-playlist" => {
            say(PROBE_PLAYLIST.trim());
            return 0;
        }
        "json" => {
            note_argv(&url, argv);
            say(&std::fs::read_to_string(&arg).expect("read the JSON of the link"));
            return 0;
        }
        "error" | "warned" => return stderr_fixture(&arg, name == "error", args.no_warnings),
        other => {
            say_err(&format!("fake-ytdlp: unknown scenario {other:?}"));
            return 2;
        }
    }
    if args.simulate {
        return 0;
    }

    if args.json {
        say(if name.starts_with("playlist") {
            PROBE_PLAYLIST.trim()
        } else {
            PROBE_VIDEO.trim()
        });
        return 0;
    }

    // No templates in argv: behave like yt-dlp would for ymd's defaults, and like non-quiet mode.
    let quiet = !args.prints.is_empty();
    if args.prints.is_empty() {
        args.prints = owned(DEFAULT_PRINTS);
    }
    if args.progress.is_empty() {
        args.progress = owned(DEFAULT_PROGRESS);
    }

    let delay = std::env::var("FAKE_YTDLP_DELAY_MS")
        .ok()
        .or_else(|| matches!(name.as_str(), "slow" | "playlist").then(|| arg.clone()))
        .and_then(|v| v.parse().ok())
        .unwrap_or(if name == "slow" { 100 } else { 5 });
    let steps = if name == "slow" { 20 } else { 5 };

    let items: Vec<Item> = if name.starts_with("playlist") {
        let indices = args
            .playlist_items
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| vec![1, 2, 3]);
        let count = indices.len() as u32;
        indices
            .into_iter()
            .enumerate()
            .map(|(i, index)| Item {
                index,
                autonumber: i as u32 + 1,
                count,
                title: format!("Fake Item {index}"),
                id: format!("fakeid{index:05}"),
            })
            .collect()
    } else {
        vec![Item {
            index: 0,
            autonumber: 0,
            count: 0,
            title: match name.as_str() {
                "titled" => "漢".repeat(arg.parse().expect("how long the title is")),
                _ => "Fake Video".into(),
            },
            id: match name.as_str() {
                "success" if !arg.is_empty() => arg.clone(),
                _ => "dQw4w9WgXcQ".into(),
            },
        }]
    };

    let home = args.home.clone().unwrap_or_else(|| PathBuf::from("."));
    let temp = args.temp.clone().unwrap_or_else(|| home.clone());
    let _ = std::fs::create_dir_all(&temp);
    let ext = if args.extract_audio {
        args.audio_format.clone().unwrap_or_else(|| "opus".into())
    } else {
        args.merge_format.clone().unwrap_or_else(|| "mp4".into())
    };
    let streams: &[&str] = if args.extract_audio {
        &["audio"]
    } else {
        &["video", "audio"]
    };
    let pps: &[&str] = if args.extract_audio {
        &["ExtractAudio", "MoveFiles"]
    } else {
        &["Merger", "MoveFiles"]
    };

    let first_run = !temp.join("pids.txt").exists();
    let archived = |line: &str| {
        let list = args.archive.as_ref().map(std::fs::read_to_string);
        list.is_some_and(|text| text.is_ok_and(|text| text.lines().any(|l| l == line)))
    };

    let mut code = 0;
    for item in &items {
        let archive_line = format!("youtube {}", item.id);
        if archived(&archive_line) {
            continue;
        }
        let hangs = match name.as_str() {
            "hang" => true,
            "hang-once" => first_run,
            "playlist-hang" => first_run && item.autonumber == 2,
            _ => false,
        };
        if name == "playlist-fail" && item.autonumber == 2 {
            say_err(&format!(
                "ERROR: [youtube] {}: Video unavailable. This video has been removed by the uploader",
                item.id
            ));
            code = 1;
            continue;
        }
        let mut fields: HashMap<&str, String> = HashMap::new();
        fields.insert(
            "webpage_url",
            format!("https://www.youtube.com/watch?v={}", item.id),
        );
        fields.insert(
            "thumbnail",
            format!("https://i.ytimg.com/vi/{}/default.jpg", item.id),
        );
        fields.insert("extractor_key", "Youtube".into());
        fields.insert("title", item.title.clone());
        fields.insert("id", item.id.clone());
        fields.insert("ext", ext.clone());
        if item.count > 0 {
            if !quiet {
                say(&format!(
                    "[download] Downloading item {} of {}",
                    item.autonumber, item.count
                ));
            }
            fields.insert("playlist", "Fake Playlist".into());
            fields.insert("playlist_title", "Fake Playlist".into());
            fields.insert("playlist_id", "PLfake".into());
            fields.insert("playlist_index", format!("{:02}", item.index));
            fields.insert("playlist_autonumber", item.autonumber.to_string());
            fields.insert("n_entries", item.count.to_string());
        }
        for (when, t) in &args.prints {
            if when == "before_dl" {
                say(&render(t, &fields));
            }
        }

        let total: u64 = 1_000_000;
        for (s_i, stream) in streams.iter().enumerate() {
            let part = temp.join(format!("{}.f{s_i}.{stream}.part", item.id));
            let _ = std::fs::write(&part, b"partial");
            for step in 1..=steps {
                let done = total * step / steps;
                let finished = step == steps;
                let status = if finished { "finished" } else { "downloading" };
                let speed = (!finished).then_some(250_000.0);
                let progress = serde_json::json!({
                    "status": status,
                    "downloaded_bytes": done,
                    "total_bytes": total,
                    "speed": speed,
                    "eta": (total - done) / 250_000,
                    "tmpfilename": part.to_string_lossy(),
                    "_percent_str": format!("{:5.1}%", done as f64 * 100.0 / total as f64),
                });
                let mut pf = fields.clone();
                pf.insert("progress", progress.to_string());
                for (when, t) in &args.progress {
                    if when == "download" {
                        say(&render(t, &pf));
                    }
                }
                if hangs && arg != "pp" && s_i == 0 && step == 1 {
                    hang(&temp);
                }
                std::thread::sleep(Duration::from_millis(delay));
            }
            let _ = std::fs::remove_file(&part);
        }

        for (i, pp) in pps.iter().enumerate() {
            for status in ["started", "finished"] {
                let mut pf = fields.clone();
                pf.insert("progress.status", status.into());
                pf.insert("progress.postprocessor", pp.to_string());
                for (when, t) in &args.progress {
                    if when == "postprocess" {
                        say_err(&render(t, &pf));
                    }
                }
                if hangs && arg == "pp" && i == 0 {
                    hang(&temp);
                }
            }
        }

        let template = args
            .output
            .clone()
            .unwrap_or_else(|| "%(title)s [%(id)s].%(ext)s".into());
        let rel = render(&template, &fields);
        let mut path = home.clone();
        for part in rel.split(['/', '\\']).filter(|p| !p.is_empty()) {
            path.push(part);
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if !path.exists() {
            std::fs::write(&path, format!("fake media for {}\n", item.id)).expect("write output");
            let small = ["480", "360", "240", "144"].iter().any(|h| {
                let format = args.format.as_deref().unwrap_or_default();
                format.contains(&format!("[height<={h}]"))
            });
            if name == "sized" && !small {
                let size = arg.parse().expect("how large the file is");
                let file = std::fs::File::options().write(true).open(&path);
                file.and_then(|f| f.set_len(size)).expect("swell it");
            }
        }
        fields.insert("filepath", path.to_string_lossy().into_owned());
        for (when, t) in &args.prints {
            if when == "after_move" {
                say(&render(t, &fields));
            }
        }
        if let Some(file) = &args.archive {
            let mut list = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(file)
                .expect("open archive");
            writeln!(list, "{archive_line}").expect("write archive");
        }
    }
    if name == "orphan" {
        leave_behind(&home.join("orphan.pid"));
    }
    code
}

/// Starts a process that inherits stdout and stderr and holds them for a minute, like an ffmpeg
/// that outlives yt-dlp, and writes its id to `pid`.
fn leave_behind(pid: &Path) {
    #[allow(clippy::zombie_processes)]
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .env("FAKE_YTDLP_SCENARIO", "sleep/60000")
        .env_remove("FAKE_YTDLP_SCRIPT")
        .env_remove("FAKE_YTDLP_ARGV_FILE")
        .stdin(std::process::Stdio::null())
        .spawn()
        .expect("spawn orphan");
    std::fs::write(pid, child.id().to_string()).expect("write pid");
}
