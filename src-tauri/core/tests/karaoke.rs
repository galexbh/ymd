//! `Karaoke` end to end against `fake-ytdlp`, which is also the FFmpeg, the separator, the
//! transcriber and the karaoke program (see `tests/support/fake_ytdlp.rs` and `karaoke.rs` there).
//! Nothing sounds. The song of each test is a text file that starts with its duration and goes on
//! with what the transcriber says of all of it; what it says of the voice alone is in the file
//! `voice` next to the programs.
#![cfg(feature = "test-support")]

use httpmock::prelude::*;
use pretty_assertions::assert_eq;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use ymd_core::addon::program::Limits;
use ymd_core::addon::Later;
use ymd_core::deps::karaoke::Karaoke as Program;
use ymd_core::deps::separator::{self, Separator};
use ymd_core::deps::transcriber::{self, Transcriber};
use ymd_core::deps::Tools;
use ymd_core::history::albums::AlbumName;
use ymd_core::history::songs::{Lyrics, Song};
use ymd_core::history::History;
use ymd_core::karaoke::{Karaoke, KaraokeEnv, Patience};
use ymd_core::model::{
    AlbumItemsChange, ErrorCode, HistoryQuery, Job, JobId, JobStage, KaraokeLyrics,
    KaraokeLyricsFrom as From, KaraokePrep, KaraokePrepRequest, KaraokeSong, KaraokeStage as Stage,
    LineVerdict, LyricLine, LyricLineEdit, LyricWord, LyricsMarks, LyricsSource, Settings,
    SingDifficulty, SingOrder, SingPause, SingPhase, SingRequest, SingScore, SingState, SingTurn,
    SingVerdict, SingVoice, SongKey, SongMark, SoundCheck, SoundCheckKind, SoundCheckPhase,
    SoundCheckRequest,
};
use ymd_core::paths::exe_name;
use ymd_core::ytdlp::progress::SavedFile;

#[path = "support/fake.rs"]
mod fake;
#[path = "support/folder.rs"]
mod folder;

#[path = "support/limits.rs"]
mod limits;
use limits::{limits_of, quits_with, CALM, TOO_LONG};

#[path = "support/own.rs"]
mod own;
use own::own;

#[path = "support/running.rs"]
mod running;
use running::is_running;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-ytdlp");

/// Folder with the programs that do what their files say, one for every test. It is in the folder
/// of the build: nothing runs after the last test that could delete it.
fn shared() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("karaoke");
        std::fs::create_dir_all(&dir).unwrap();
        let fake = std::fs::read(FAKE).unwrap();
        for name in ["ffprobe", "ffmpeg", "ymd-transcribe"] {
            let copy = dir.join(exe_name(name));
            if std::fs::read(&copy).ok().as_ref() != Some(&fake) {
                // The one of an earlier build, if there was any.
                let _ = std::fs::remove_file(&copy);
                fake::put(&copy);
            }
        }
        dir
    });
    dir.clone()
}

/// What the window was told, in order.
#[derive(Debug, Clone)]
enum Told {
    Prep(KaraokePrep),
    Songs,
    Sing(SingState),
    Voice(SingVoice),
    Check(SoundCheck),
}

struct FakeEnv {
    root: PathBuf,
    ffmpeg: PathBuf,
    settings: Arc<Settings>,
    karaoke: Mutex<Program>,
    separator: Mutex<Separator>,
    transcriber: Mutex<Transcriber>,
    history: History,
    /// Where LRCLIB is. Nobody answers there, but in the tests that need it.
    lrclib: String,
    told: Mutex<Vec<Told>>,
    /// More arguments for the program, when it is the real one.
    pretend: Mutex<Vec<OsString>>,
}

impl KaraokeEnv for FakeEnv {
    fn settings(&self) -> Arc<Settings> {
        Arc::clone(&self.settings)
    }
    fn tools(&self) -> Later<'_, Tools> {
        Box::pin(async {
            // One of its own, in the tests that look at what it is told.
            let own = self.root.join("bin").join(exe_name("yt-dlp"));
            Tools {
                ytdlp: Some(if own.exists() { own } else { FAKE.into() }),
                ffmpeg_dir: Some(self.ffmpeg.clone()),
                ..Tools::default()
            }
        })
    }
    fn karaoke(&self) -> Later<'_, Program> {
        Box::pin(async { self.karaoke.lock().unwrap().clone() })
    }
    fn separator(&self) -> Later<'_, Separator> {
        Box::pin(async { self.separator.lock().unwrap().clone() })
    }
    fn transcriber(&self) -> Later<'_, Transcriber> {
        Box::pin(async { self.transcriber.lock().unwrap().clone() })
    }
    fn auth_args(&self) -> Vec<String> {
        vec![]
    }
    fn tmp_dir(&self) -> PathBuf {
        self.root.join("tmp")
    }
    fn songs_dir(&self) -> PathBuf {
        self.root.join("karaoke")
    }
    fn history(&self) -> &History {
        &self.history
    }
    fn lrclib(&self) -> &str {
        &self.lrclib
    }
    fn prep(&self, prep: &KaraokePrep) {
        self.told.lock().unwrap().push(Told::Prep(prep.clone()));
    }
    fn songs_changed(&self) {
        self.told.lock().unwrap().push(Told::Songs);
    }
    fn sing(&self, state: &SingState) {
        self.told.lock().unwrap().push(Told::Sing(state.clone()));
    }
    fn voice(&self, voice: &SingVoice) {
        self.told.lock().unwrap().push(Told::Voice(*voice));
    }
    fn check(&self, check: &SoundCheck) {
        self.told.lock().unwrap().push(Told::Check(check.clone()));
    }
    fn pretend(&self) -> Vec<OsString> {
        self.pretend.lock().unwrap().clone()
    }
}

struct Harness {
    root: PathBuf,
    env: Arc<FakeEnv>,
    turn: Arc<Semaphore>,
    karaoke: Arc<Karaoke>,
}

/// What a test leaves under way has the database open too.
impl Drop for Harness {
    fn drop(&mut self) {
        let closed = async {
            self.karaoke.shutdown().await;
            while Arc::strong_count(&self.karaoke) > 1 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        let closed = tokio::time::timeout(TOO_LONG, closed);
        let ended =
            tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(closed));
        assert!(ended.is_ok() || std::thread::panicking(), "it does not end");
    }
}

const READY: &str = r#"{"type":"ready","protocol":1,"total":100}"#;
const DONE: &str = r#"{"type":"done"}"#;
const LYRICS: &str = "Ya no quiero volver\na la casa sin ti";
/// An LRCLIB where nobody answers.
const NOBODY: &str = "http://127.0.0.1:9";

/// What the transcriber says when it hears `words`, each one with its time.
fn says(words: &[(u64, u64, &str)]) -> String {
    let ready = r#"{"type":"ready","protocol":1,"device":"gpu","total_ms":100000}"#;
    let text: Vec<_> = words.iter().map(|word| word.2).collect();
    let segment = json!({
        "type": "segment", "t0": words[0].0, "t1": words[words.len() - 1].1,
        "text": text.join(" "), "words": words,
    });
    [ready, &segment.to_string(), DONE].join("\n")
}

const HEARD: [(u64, u64, &str); 9] = [
    (10_000, 10_300, "Ya"),
    (10_300, 10_500, "no"),
    (10_500, 11_000, "quiero"),
    (11_000, 11_900, "volver"),
    (13_000, 13_100, "a"),
    (13_100, 13_300, "la"),
    (13_300, 13_900, "casa"),
    (13_900, 14_200, "sin"),
    (14_200, 15_000, "ti"),
];

fn harness() -> Harness {
    harness_at(NOBODY.into())
}

/// With an LRCLIB of its own.
fn harness_at(lrclib: String) -> Harness {
    harness_with(shared(), patience(CALM), lrclib)
}

fn patience(limits: Limits) -> Patience {
    Patience {
        prepare: limits,
        sing: limits,
    }
}

fn harness_with(ffmpeg: PathBuf, patience: Patience, lrclib: String) -> Harness {
    let root = folder::new();
    for name in ["tmp", "Música", "bin", "site"] {
        std::fs::create_dir(root.join(name)).unwrap();
    }
    for name in ["ymd-separate", "ymd-karaoke"] {
        fake::put(&root.join("bin").join(exe_name(name)));
    }
    let env = Arc::new(FakeEnv {
        settings: Arc::new(ymd_core::settings::defaults(&root, &root)),
        karaoke: Mutex::new(Program::Ready(
            root.join("bin").join(exe_name("ymd-karaoke")),
        )),
        separator: Mutex::new(Separator::Ready(separator::Engine {
            exe: root.join("bin").join(exe_name("ymd-separate")),
            fast: "pequeño.onnx".into(),
            best: None,
        })),
        transcriber: Mutex::new(Transcriber::Ready(transcriber::Engine {
            exe: shared().join(exe_name("ymd-transcribe")),
            model: "Módulo de voz.gguf".into(),
        })),
        history: History::open(&root.join("history.sqlite3")).unwrap(),
        root: root.clone(),
        ffmpeg,
        lrclib,
        told: Mutex::default(),
        pretend: Mutex::default(),
    });
    let turn = Arc::new(Semaphore::new(1));
    let h = Harness {
        karaoke: Karaoke::with_patience(env.clone(), Arc::clone(&turn), patience),
        turn,
        root,
        env,
    };
    h.does("separate", &[READY, "tracks", DONE].join("\n"));
    h.does("voice", &format!("100 s\n{}", says(&HEARD)));
    h
}

impl Harness {
    /// How long it waits for the programs from now on.
    fn waits(&mut self, limits: Limits) {
        let turn = Arc::clone(&self.turn);
        self.karaoke = Karaoke::with_patience(self.env.clone(), turn, patience(limits));
    }

    /// What one of the programs does from now on.
    fn does(&self, name: &str, script: &str) {
        std::fs::write(self.root.join("bin").join(name), script).unwrap();
    }

    fn path(&self, name: &str) -> String {
        self.root.join(name).to_string_lossy().into_owned()
    }

    /// Lines a program left in a file of the test's folder.
    fn lines(&self, name: &str) -> Vec<String> {
        let text = std::fs::read_to_string(self.root.join(name)).unwrap_or_default();
        text.lines().map(String::from).collect()
    }

    /// The link of a song of 100 s that the site describes with `info`.
    fn publish(&self, name: &str, mut info: Value) -> String {
        let file = self.root.join("site").join(format!("{name}.json"));
        let url = format!("fake://json/{}", file.to_string_lossy());
        info["_type"] = "video".into();
        info["id"] = "vid".into();
        info["duration"] = 100.into();
        info["webpage_url"] = url.clone().into();
        std::fs::write(file, info.to_string()).unwrap();
        url
    }

    /// A track of the site: what each line says and when.
    fn track(&self, name: &str, events: &Value) -> Value {
        let file = self.root.join("site").join(name);
        std::fs::write(&file, json!({ "events": events }).to_string()).unwrap();
        json!([{ "ext": "json3", "url": format!("copy:{}", file.to_string_lossy()) }])
    }

    /// Puts a song of 100 s in the catalog, whose site has nothing.
    fn save(&self, name: &str) -> i64 {
        let url = self.publish(name, json!({}));
        self.save_from(name, &url, 100.02, Value::Null)
    }

    fn save_from(&self, name: &str, url: &str, seconds: f64, clip: Value) -> i64 {
        let path = self.root.join("Música").join(name);
        std::fs::write(&path, format!("{seconds} s\n{}", says(&HEARD))).unwrap();
        let job: Job = serde_json::from_value(json!({
            "id": JobId::new_v4(), "seq": 1, "url": url, "title": name, "thumbnail": null,
            "presetId": "mp3-320", "kind": "audio", "stage": JobStage::Done, "progress": 1.0,
            "downloadedBytes": null, "totalBytes": null, "speed": null, "eta": null,
            "outputDir": self.root, "filepath": path, "error": null, "playlistIndex": null,
            "playlistCount": null, "createdAt": "2026-12-29T10:00:00Z", "finishedAt": null,
            "clip": clip,
        }))
        .unwrap();
        let file = SavedFile {
            path: path.to_string_lossy().into_owned(),
            site: Some("Youtube".into()),
            video_id: Some("vid".into()),
            title: None,
            url: None,
            thumbnail: None,
        };
        let preset = &self.env.settings.presets[0];
        self.env.history.record(&job, preset, &file).unwrap();
        self.item(name)
    }

    fn item(&self, name: &str) -> i64 {
        let all = HistoryQuery {
            search: None,
            kind: None,
            album: None,
            limit: 100,
            offset: 0,
        };
        let items = self.env.history.query(&all).unwrap().items;
        let mut items = items.into_iter().filter(|item| item.title == name);
        items.next().expect("it is in the catalog").id
    }

    async fn prepare(&self, item_id: i64, lyrics: From) -> KaraokePrep {
        let request = KaraokePrepRequest { item_id, lyrics };
        self.karaoke.prepare(request).await.unwrap()
    }

    async fn pasted(&self, item_id: i64) -> KaraokePrep {
        self.prepare(item_id, paste(LYRICS)).await
    }

    /// Prepares a song with those lyrics, and waits for it.
    async fn ready(&self, name: &str) -> i64 {
        let item = self.save(name);
        let prep = self.pasted(item).await;
        self.until(&prep, Stage::Done).await;
        item
    }

    fn told(&self) -> Vec<Told> {
        self.env.told.lock().unwrap().clone()
    }

    fn told_of(&self, run: &KaraokePrep) -> Vec<KaraokePrep> {
        let told = self.told().into_iter().filter_map(|told| match told {
            Told::Prep(prep) => Some(prep),
            _ => None,
        });
        told.filter(|prep| prep.run_id == run.run_id).collect()
    }

    fn states(&self, song: &SingState) -> Vec<SingState> {
        let told = self.told().into_iter().filter_map(|told| match told {
            Told::Sing(state) => Some(state),
            _ => None,
        });
        told.filter(|state| state.run_id == song.run_id).collect()
    }

    /// Waits until the run gets to one of its ends, or to `stage`.
    async fn until(&self, run: &KaraokePrep, stage: Stage) -> KaraokePrep {
        let started = Instant::now();
        loop {
            let last = self.told_of(run).pop().expect("it is announced");
            if last.stage == stage {
                return last;
            }
            let ended = matches!(last.stage, Stage::Done | Stage::Error | Stage::Canceled);
            assert!(!ended, "it ended before {stage:?}: {last:?}");
            assert!(started.elapsed() < TOO_LONG, "{last:?}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    async fn error(&self, run: &KaraokePrep) -> (ErrorCode, String) {
        let error = self.until(run, Stage::Error).await.error.expect("why");
        (error.code, error.detail)
    }

    /// What was heard of who sings.
    fn voices(&self) -> Vec<SingVoice> {
        let told = self.told().into_iter().filter_map(|told| match told {
            Told::Voice(voice) => Some(voice),
            _ => None,
        });
        told.collect()
    }

    fn checks(&self, check: &SoundCheck) -> Vec<SoundCheck> {
        let told = self.told().into_iter().filter_map(|told| match told {
            Told::Check(state) => Some(state),
            _ => None,
        });
        told.filter(|state| state.run_id == check.run_id).collect()
    }

    async fn check(&self, kind: SoundCheckKind) -> SoundCheck {
        self.check_with(kind, true).await
    }

    async fn check_with(&self, kind: SoundCheckKind, clean: bool) -> SoundCheck {
        let request = SoundCheckRequest {
            kind,
            microphone: Some("usb".into()),
            clean,
        };
        self.karaoke.check(request).await.unwrap()
    }

    /// Waits for the microphone that is being tried to be in that state.
    async fn checked(&self, check: &SoundCheck, phase: SoundCheckPhase) -> SoundCheck {
        let started = Instant::now();
        loop {
            let last = self.checks(check).pop().expect("it is announced");
            if last.phase == phase {
                return last;
            }
            let ended = matches!(last.phase, SoundCheckPhase::Ended | SoundCheckPhase::Error);
            assert!(!ended, "it ended before {phase:?}: {last:?}");
            assert!(started.elapsed() < TOO_LONG, "{last:?}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Waits for the song to be in that state.
    async fn sings(&self, song: &SingState, phase: SingPhase) -> SingState {
        let started = Instant::now();
        loop {
            let last = self.states(song).pop().expect("it is announced");
            if last.phase == phase {
                return last;
            }
            let ended = matches!(last.phase, SingPhase::Ended | SingPhase::Error);
            assert!(!ended, "it ended before {phase:?}: {last:?}");
            assert!(started.elapsed() < TOO_LONG, "{last:?}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Waits for the song to be in pause at a place, for the time number `count`.
    async fn rests(&self, song: &SingState, ms: u64, count: usize) -> SingState {
        let started = Instant::now();
        loop {
            let mut states = self.states(song);
            states.retain(|state| (state.phase, state.ms) == (SingPhase::Paused, ms));
            if states.len() >= count {
                return states.swap_remove(count - 1);
            }
            let states = self.states(song);
            assert!(started.elapsed() < TOO_LONG, "{states:?}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    async fn sing(&self, item_id: i64) -> SingState {
        let song = self.karaoke.sing(request(item_id, 0.8, 0.0)).await.unwrap();
        assert_eq!(song.phase, SingPhase::Loading);
        song
    }

    /// Waits for the program to be free to change, now that nobody uses it.
    async fn is_free(&self) {
        let started = Instant::now();
        while self.karaoke.needs_karaoke() {
            assert!(started.elapsed() < TOO_LONG, "it is still in use");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Whether the song gets it.
    fn order(&self, song: &SingState, order: SingOrder) -> bool {
        self.karaoke.order(&song.run_id, order).unwrap()
    }

    /// Waits for the program to get that many orders.
    async fn orders(&self, count: usize) -> Vec<Value> {
        let started = Instant::now();
        loop {
            let orders = self.lines("bin/orders");
            if orders.len() >= count {
                let orders = orders.iter().map(|o| serde_json::from_str(o).unwrap());
                return orders.collect();
            }
            assert!(started.elapsed() < TOO_LONG, "{orders:?}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    async fn songs(&self) -> Vec<KaraokeSong> {
        self.karaoke.songs().await.unwrap()
    }

    /// The program notes what it is called with, and answers every order.
    fn notes_its_key(&self) {
        let argv = self.path("argv");
        self.does("sing", &format!("argv {argv}\n{OPENS}\norders"));
    }

    async fn set_key(&self, item_id: i64, semitones: i64) {
        let key = SongKey::try_from(semitones).unwrap();
        self.karaoke.set_key(item_id, key).await.unwrap();
    }

    /// The key that the last song was opened with, if it was given one.
    fn opened_in(&self) -> Option<String> {
        let argv = self.lines("argv").pop().expect("it was opened");
        let argv: Vec<String> = serde_json::from_str(&argv).unwrap();
        let given = argv.iter().any(|arg| arg == "--key");
        given.then(|| after(&argv, "--key").to_owned())
    }

    /// The keys that were ordered since the program was asked to note them.
    fn keys(&self) -> Vec<i64> {
        let orders = self.lines("bin/orders").into_iter();
        let orders = orders.map(|order| serde_json::from_str::<Value>(&order).unwrap());
        let keys = orders.filter(|order| order["do"] == "key");
        keys.map(|key| key["semitones"].as_i64().unwrap()).collect()
    }

    /// Waits until the song that is open sounds in that key.
    async fn sounds_in(&self, semitones: i64) {
        let started = Instant::now();
        loop {
            let is_open = !self.lines("argv").is_empty();
            let opened = || self.opened_in().map_or(0, |key| key.parse().unwrap());
            let now = is_open.then(|| self.keys().last().copied().unwrap_or_else(opened));
            if now == Some(semitones) {
                return;
            }
            assert!(started.elapsed() < TOO_LONG, "in {now:?}, not {semitones}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    fn folders(&self) -> Vec<String> {
        names(&self.root.join("karaoke"))
    }

    /// Nothing is left behind, and the next one can work.
    async fn is_idle(&self) {
        let turn = tokio::time::timeout(TOO_LONG, self.turn.acquire()).await;
        drop(turn.expect("somebody kept the turn").unwrap());
        assert_eq!(names(&self.root.join("tmp")), [""; 0]);
    }

    /// Waits for a program to note its pid, and returns where.
    async fn process(&self) -> PathBuf {
        let (file, started) = (self.root.join("pid"), Instant::now());
        while !std::fs::read_to_string(&file).is_ok_and(|pid| pid.ends_with('\n')) {
            assert!(started.elapsed() < TOO_LONG, "{:?}", self.told());
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        file
    }

    async fn stops(&self, process: &Path) {
        let started = Instant::now();
        while is_running(process) {
            assert!(started.elapsed() < TOO_LONG, "it still runs");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

/// Without a microphone.
const PLAY: SingOrder = SingOrder::Play { microphone: false };
const SING: SingOrder = SingOrder::Play { microphone: true };

fn request(item_id: i64, music: f64, voice: f64) -> SingRequest {
    SingRequest {
        item_id,
        music,
        voice,
        turn: None,
        after: None,
    }
}

/// Somebody sings with a microphone.
fn turn(item_id: i64, name: &str) -> SingRequest {
    let turn = SingTurn {
        name: name.into(),
        difficulty: SingDifficulty::Normal,
        microphone: Some("usb".into()),
        delay: 0,
        clean: true,
    };
    SingRequest {
        turn: Some(turn),
        ..request(item_id, 0.8, 0.0)
    }
}

const OPENS: &str = r#"{"type":"ready","protocol":1}"#;
const PLAYS: &str = r#"{"type":"playing","ms":0,"microphone":true}"#;
const RESTS: &str = r#"{"type":"paused","ms":20000,"why":"asked"}"#;
const ENDS: &str = r#"{"type":"done","ended":true}"#;
/// The two lines of [`LYRICS`], sung as they are.
const FIRST: &str = "voice 10000 11900 57.1 0.6";
const SECOND: &str = "voice 13000 15000 60 0.6";

/// The program sings those lines of its script once it is asked to play.
fn sings(lines: &[&str]) -> String {
    [&[OPENS, "until play", PLAYS], lines].concat().join("\n")
}

fn position(ms: u64) -> String {
    json!({ "type": "position", "ms": ms }).to_string()
}

fn paste(text: &str) -> From {
    From::Pasted { text: text.into() }
}

fn names(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).into_iter().flatten();
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn text(lyrics: &KaraokeLyrics) -> Vec<String> {
    let line = |line: &LyricLine| {
        let words = line.words.iter().map(|word| word.text.as_str());
        words.collect::<Vec<_>>().join(" ")
    };
    lyrics.lines.iter().map(line).collect()
}

fn as_they_are(lyrics: &KaraokeLyrics) -> Vec<LyricLineEdit> {
    let lines = text(lyrics).into_iter().zip(&lyrics.lines);
    lines
        .map(|(text, line)| LyricLineEdit {
            text,
            start: Some(line.start),
        })
        .collect()
}

/// What goes after `option` in an argv.
fn after<'a>(argv: &'a [String], option: &str) -> &'a str {
    let at = argv.iter().position(|arg| arg == option);
    &argv[at.unwrap_or_else(|| panic!("no {option} in {argv:?}")) + 1]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_song_is_prepared_once_and_does_not_need_its_file_any_more() {
    let h = harness();
    let argv = h.path("argv");
    h.does(
        "prepare",
        &format!("argv {argv}\n{READY}\n{{\"type\":\"progress\",\"done\":50,\"total\":100}}\nsong 100000\n{DONE}"),
    );
    let item = h.save("Canción – 1.mp3");
    let prep = h.pasted(item).await;
    assert_eq!(
        (prep.stage, prep.title.as_str()),
        (Stage::Queued, "Canción – 1.mp3")
    );
    h.until(&prep, Stage::Done).await;

    let mut stages: Vec<_> = h.told_of(&prep).iter().map(|prep| prep.stage).collect();
    stages.dedup();
    use Stage::{Audio, Done, Lyrics, Melody, Queued, Separating, Timing};
    let expected = [Queued, Lyrics, Audio, Separating, Melody, Timing, Done];
    assert_eq!(stages, expected);
    // The song is in the list by the time it says that it is done.
    let told = h.told();
    assert!(matches!(told[told.len() - 2], Told::Songs), "{told:?}");
    assert!(h.karaoke.preps().is_empty(), "it leaves the list");

    let argv: Vec<String> = serde_json::from_str(&h.lines("argv")[0]).unwrap();
    assert_eq!(argv[..3], ["prepare", "--protocol", "1"]);
    assert!(after(&argv, "--voice").ends_with("voice.pcm"));
    assert!(after(&argv, "--instrumental").ends_with("instrumental.pcm"));
    let folder = prep.run_id.to_string();
    assert_eq!(h.folders(), [folder.as_str()]);
    let files = ["heard.json", "instrumental.opus", "song.json", "voice.opus"];
    assert_eq!(names(&h.root.join("karaoke").join(folder)), files);
    h.is_idle().await;

    std::fs::remove_file(h.root.join("Música/Canción – 1.mp3")).unwrap();
    let song = &h.songs().await[0];
    assert_eq!((song.item_id, song.ms, song.missing), (item, 100_000, true));
    assert_eq!((song.marks, song.reviewed), (LyricsMarks::Words, false));
    let song = h.sing(item).await;
    h.sings(&song, SingPhase::Paused).await;

    let lyrics = h.karaoke.lyrics(item).await.unwrap();
    assert_eq!(text(&lyrics), ["Ya no quiero volver", "a la casa sin ti"]);
    for (word, (start, _, said)) in lyrics.lines.iter().flat_map(|l| &l.words).zip(HEARD) {
        assert_eq!(word.text, said);
        assert!(
            word.start.abs_diff(start) <= 100,
            "{word:?} is not at {start}"
        );
    }
}

/// F1: what a person wrote goes before what somebody pastes and what a program hears.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_lyrics_come_from_the_best_source() {
    let h = harness();
    let line = |at: u32, text: &str| json!({ "tStartMs": at, "dDurationMs": 2000, "segs": [{"utf8": text}] });
    let subtitles = json!([
        line(500, "[Música]"),
        line(9800, "♪ Ya no quiero volver ♪"),
        line(12_900, "a la casa sin ti")
    ]);
    let word = |text: &str, at: u32| json!({ "utf8": text, "tOffsetMs": at });
    let speech = json!([{
        "tStartMs": 10_000, "dDurationMs": 5000,
        "segs": [word("ya", 0), word(" no", 300), word(" quiero", 500), word(" volver", 1000)],
    }]);
    let heard = json!({ "es-orig": h.track("speech", &speech) });
    let both = h.publish(
        "both",
        json!({ "language": "es", "subtitles": { "es": h.track("written", &subtitles) }, "automatic_captions": heard }),
    );
    let recognized = h.publish(
        "heard",
        json!({ "language": "es", "automatic_captions": heard }),
    );
    let both = h.save_from("both", &both, 100.02, Value::Null);
    let recognized = h.save_from("heard", &recognized, 100.02, Value::Null);
    let nothing = h.save("nothing");

    let options = |item| {
        let karaoke = Arc::clone(&h.karaoke);
        async move {
            let options = karaoke.options(item).await.unwrap();
            assert!(!options.prepared);
            (options.written, options.draft)
        }
    };
    assert_eq!(options(both).await, (Some("es".into()), true));
    assert_eq!(options(recognized).await, (None, true));
    assert_eq!(options(nothing).await, (None, true));

    // What a person wrote.
    let prep = h.prepare(both, From::Written).await;
    h.until(&prep, Stage::Done).await;
    let lyrics = h.karaoke.lyrics(both).await.unwrap();
    assert_eq!(
        (lyrics.source, lyrics.marks),
        (LyricsSource::Written, LyricsMarks::Words)
    );
    assert_eq!(text(&lyrics), ["Ya no quiero volver", "a la casa sin ti"]);
    assert!(
        lyrics.lines[0].start.abs_diff(10_000) <= 100,
        "{:?}",
        lyrics.lines
    );
    assert!(h.karaoke.options(both).await.unwrap().prepared);
    // There is none where nobody wrote them, and what the site recognized is not that.
    let prep = h.prepare(recognized, From::Written).await;
    assert_eq!(h.error(&prep).await.0, ErrorCode::NoLyrics);

    // What a program hears, if there is one.
    let prep = h.prepare(nothing, From::Draft).await;
    h.until(&prep, Stage::Done).await;
    let lyrics = h.karaoke.lyrics(nothing).await.unwrap();
    assert_eq!(
        (lyrics.source, lyrics.marks),
        (LyricsSource::Draft, LyricsMarks::Words)
    );
    assert_eq!(text(&lyrics), ["Ya no quiero volver", "a la casa sin ti"]);

    // If not, what the site recognized: it also tells when what is pasted is sung.
    *h.env.transcriber.lock().unwrap() = Transcriber::Missing;
    assert_eq!(options(recognized).await, (None, true));
    let prep = h.prepare(recognized, From::Draft).await;
    h.until(&prep, Stage::Done).await;
    let lyrics = h.karaoke.lyrics(recognized).await.unwrap();
    assert_eq!(text(&lyrics), ["ya no quiero volver"]);
    let prep = h.pasted(recognized).await;
    h.until(&prep, Stage::Done).await;
    let lyrics = h.karaoke.lyrics(recognized).await.unwrap();
    assert_eq!(lyrics.source, LyricsSource::Pasted);
    assert!(
        lyrics.lines[0].start.abs_diff(10_000) <= 100,
        "{:?}",
        lyrics.lines
    );

    // And if nobody can tell, the transcriber is what is lacking.
    let item = h.save("nobody");
    assert_eq!(options(item).await, (None, false));
    let prep = h.pasted(item).await;
    let failed = h.until(&prep, Stage::Error).await;
    assert_eq!(failed.error.unwrap().code, ErrorCode::TranscriberMissing);
    assert!(failed.missing.unwrap() >= transcriber::model().bytes);
    assert_eq!(h.karaoke.missing_for(&prep.run_id), Some(true));
    // What a person wrote is enough by itself: it is marked by lines.
    let prep = h.prepare(both, From::Written).await;
    h.until(&prep, Stage::Done).await;
    let lyrics = h.karaoke.lyrics(both).await.unwrap();
    assert_eq!(
        (lyrics.marks, lyrics.lines[0].start),
        (LyricsMarks::Lines, 9800)
    );
    h.is_idle().await;
}

/// LRCLIB looks in the names of the albums too, and there a song that is not the one can last the
/// same.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_has_the_name_that_was_looked_for_goes_first() {
    let server = MockServer::start_async().await;
    let song = |id: u64, title: &str, artist: &str, seconds: f64| {
        let mut song = record(id, seconds, &format!("letra {id}"), None);
        song["trackName"] = title.into();
        song["artistName"] = artist.into();
        song
    };
    let all = json!([
        song(1, "Otra cosa", "Ana", 100.0),
        song(2, "La Canción (en vivo)", "Ana", 100.0),
        song(3, "La canción", "Luis", 100.0),
        song(4, "La canción", "Ana", 140.0),
        song(5, "LA CANCION", "Ána", 101.0),
    ]);
    server.mock(|when, then| {
        when.path("/api/search");
        then.status(200).json_body(all);
    });
    let h = harness_at(server.base_url());
    let item = h.save("a");
    let found = h.karaoke.find(item, "Ana: La canción").await.unwrap();
    let all: Vec<_> = found.iter().map(|f| (f.id, f.likely)).collect();
    assert_eq!(
        all,
        [(5, true), (4, false), (3, true), (2, false), (1, false)]
    );
}

/// The lyrics of the test, in LRC and sung `late` milliseconds after what they say.
fn synced(late: u64) -> String {
    let at = |ms: u64| {
        let ms = ms - late;
        format!(
            "[{:02}:{:02}.{:02}]",
            ms / 60_000,
            ms / 1000 % 60,
            ms / 10 % 100
        )
    };
    format!(
        "{} Ya no quiero volver\n{} a la casa sin ti",
        at(10_000),
        at(13_000)
    )
}

fn record(id: u64, seconds: f64, plain: &str, synced: Option<&str>) -> Value {
    json!({
        "id": id, "name": "x", "trackName": format!("Canción {id}"), "artistName": "Ana\u{202e}",
        "albumName": "y", "duration": seconds, "instrumental": false,
        "plainLyrics": plain, "syncedLyrics": synced,
    })
}

/// Only the words that somebody wrote go to LRCLIB, and what comes back is in order.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lyrics_are_looked_for_with_the_words_that_somebody_wrote() {
    let server = MockServer::start_async().await;
    let all = json!([
        record(1, 180.0, "otra versión", None),
        record(2, 101.0, "Ya no quiero volver\na la casa sin ti", None),
        // The same words, and it says when.
        record(3, 102.5, "", Some(&synced(2000))),
        record(4, 99.0, "", None),
        json!({ "id": 5, "trackName": "Instrumental", "duration": 100.0, "plainLyrics": null }),
        json!({ "id": "not a number" }),
        record(6, 100.0, "Otra letra\nde la misma duración\ny más", None),
        json!({ "id": 7, "plainLyrics": "sin nada más" }),
    ]);
    let search = server.mock(|when, then| {
        when.method(GET)
            .path("/api/search")
            .query_param("q", "ya no & quiero")
            .header(
                "user-agent",
                concat!(
                    "ymd v",
                    env!("CARGO_PKG_VERSION"),
                    " (https://github.com/Sakuori/ymd)"
                ),
            )
            .is_true(|request| {
                let names = request
                    .headers_vec()
                    .iter()
                    .map(|(name, _)| name.to_lowercase());
                let mut names: Vec<_> = names.collect();
                names.sort();
                names == ["accept", "host", "user-agent"] && request.query_params().len() == 1
            });
        then.status(200).json_body(all);
    });
    let anything = server.mock(|_, then| {
        then.status(500);
    });
    let h = harness_at(server.base_url());
    let item = h.save("a");

    // Neither the options nor preparing it ask for anything.
    h.karaoke.options(item).await.unwrap();
    let prep = h.pasted(item).await;
    h.until(&prep, Stage::Done).await;
    assert_eq!(h.karaoke.find(item, " \n\t").await.unwrap().len(), 0);
    assert_eq!((search.calls(), anything.calls()), (0, 0));

    let found = h
        .karaoke
        .find(item, "  ya no\n&\u{202e} quiero ")
        .await
        .unwrap();
    let all: Vec<_> = found.iter().map(|f| (f.id, f.longer)).collect();
    assert_eq!(all, [(3, 2480), (6, -20), (1, 79_980), (7, -100_020)]);
    assert_eq!(
        (
            found[0].title.as_str(),
            found[0].artist.as_str(),
            found[0].ms
        ),
        ("Canción 3", "Ana", 102_500)
    );
    assert_eq!(
        found[0].preview,
        ["Ya no quiero volver", "a la casa sin ti"]
    );
    assert_eq!((found[1].preview.len(), found[3].title.as_str()), (2, ""));
    assert_eq!((search.calls(), anything.calls()), (1, 0));
    h.is_idle().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_lyrics_that_somebody_chose_get_the_times_of_the_song() {
    let server = MockServer::start_async().await;
    let serve = |id: u64, record: Value| {
        server.mock(|when, then| {
            when.method(GET).path(format!("/api/get/{id}"));
            then.status(200).json_body(record);
        });
    };
    serve(1, record(1, 100.0, "no se usa", Some(&synced(0))));
    serve(2, record(2, 98.0, LYRICS, None));
    serve(3, record(3, 160.0, "", Some(&synced(4000))));
    serve(4, record(4, 100.0, "", None));
    let h = harness_at(server.base_url());
    let item = h.save("a");
    let made = async |id| {
        let prep = h.prepare(item, From::Found { id }).await;
        h.until(&prep, Stage::Done).await;
        let lyrics = h.karaoke.lyrics(item).await.unwrap();
        assert_eq!(
            (lyrics.source, lyrics.reviewed),
            (LyricsSource::Found, false)
        );
        assert_eq!(text(&lyrics), ["Ya no quiero volver", "a la casa sin ti"]);
        (lyrics.marks, lyrics.lines[0].start, lyrics.lines[1].start)
    };
    // With somebody who listens, what they say of the time is only a help.
    for id in [1, 2, 3] {
        let (marks, first, second) = made(id).await;
        assert_eq!(marks, LyricsMarks::Words, "{id}");
        assert!(first.abs_diff(10_000) <= 100, "{id}: {first}");
        assert!(second.abs_diff(13_000) <= 200, "{id}: {second}");
    }
    let prep = h.prepare(item, From::Found { id: 4 }).await;
    assert_eq!(h.error(&prep).await.0, ErrorCode::NoLyrics);

    // Without, they are enough if the song is the same one.
    *h.env.transcriber.lock().unwrap() = Transcriber::Missing;
    assert_eq!(made(1).await, (LyricsMarks::Lines, 10_000, 13_000));
    for id in [2, 3] {
        let prep = h.prepare(item, From::Found { id }).await;
        assert_eq!(
            h.error(&prep).await.0,
            ErrorCode::TranscriberMissing,
            "{id}"
        );
    }
    h.is_idle().await;
}

/// F19: there is nothing to hear in it, so the lines are sung when they say, and nobody has points.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_song_without_a_voice_is_sung_without_points() {
    let server = MockServer::start_async().await;
    // It is not even as long as this one, and it is all that there is.
    let timed = record(1, 160.0, "", Some(&synced(4000)));
    server.mock(|when, then| {
        when.path("/api/get/1");
        then.status(200).json_body(timed);
    });
    let h = harness_at(server.base_url());
    h.does("separate", &[READY, "music", DONE].join("\n"));
    let item = h.save("a.mp3");
    let prep = h.prepare(item, From::Found { id: 1 }).await;
    h.until(&prep, Stage::Done).await;
    assert!(!h.songs().await[0].has_voice);
    let lyrics = h.karaoke.lyrics(item).await.unwrap();
    assert_eq!(
        (lyrics.source, lyrics.marks),
        (LyricsSource::Found, LyricsMarks::Lines)
    );
    let lines = lyrics.lines.iter().map(|line| (line.start, line.sure));
    assert_eq!(lines.collect::<Vec<_>>(), [(6000, true), (9000, true)]);
    // What is left of the music in the other track is nobody's melody.
    assert_eq!(h.karaoke.notes(item).await.unwrap(), []);

    // Whoever asks for points and a microphone gets neither.
    let argv = h.path("argv");
    let sings = sings(&[FIRST, SECOND, ENDS]);
    h.does("sing", &format!("argv {argv}\n{sings}"));
    let song = h.karaoke.sing(turn(item, "Ana")).await.unwrap();
    assert_eq!(h.sings(&song, SingPhase::Paused).await.score, None);
    h.order(&song, SING);
    assert_eq!(h.sings(&song, SingPhase::Ended).await.score, None);
    assert_eq!(
        h.orders(1).await[0],
        json!({ "do": "play", "microphone": false })
    );
    assert!(!h.lines("argv")[0].contains("usb"), "{:?}", h.lines("argv"));
    assert_eq!((h.voices().len(), h.songs().await[0].best.len()), (0, 0));

    // A line that is corrected stays where it was.
    let mut lines = as_they_are(&lyrics);
    lines[1].text = "a mi casa sin ti".into();
    let saved = h.karaoke.save_lyrics(item, lines).await.unwrap();
    assert_eq!((saved.lines[0].start, saved.lines[1].start), (6000, 9000));
    // The same words are found in those that there were, and there is nowhere to look for others.
    let pasted = h.karaoke.paste_lyrics(item, format!("{LYRICS}, amor"));
    let pasted = pasted.await.unwrap();
    assert_eq!(pasted.marks, LyricsMarks::Lines);
    assert!(
        pasted.lines[1].start.abs_diff(9000) <= 100,
        "{:?}",
        pasted.lines
    );
    for other in [
        "Otra letra\nque no es esta",
        &format!("{LYRICS}\nY un estribillo nuevo"),
    ] {
        let other = h.karaoke.paste_lyrics(item, other.into()).await;
        assert_eq!(other.unwrap_err().code, ErrorCode::NoVoice);
    }
    assert_eq!(h.karaoke.lyrics(item).await.unwrap(), pasted);
    h.is_idle().await;
}

/// F19: without a voice, nobody can tell when words without times are sung.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_a_voice_the_lyrics_have_to_say_when() {
    let server = MockServer::start_async().await;
    server.mock(|when, then| {
        when.path("/api/get/1");
        then.status(200).json_body(record(1, 100.0, LYRICS, None));
    });
    let h = harness_at(server.base_url());
    let item = h.ready("a.mp3").await;
    let before = h.folders();
    h.does("separate", &[READY, "music", DONE].join("\n"));
    for lyrics in [paste(LYRICS), From::Draft, From::Found { id: 1 }] {
        let prep = h.prepare(item, lyrics).await;
        assert_eq!(h.error(&prep).await.0, ErrorCode::NoVoice);
        let worked = |prep: &KaraokePrep| matches!(prep.stage, Stage::Melody | Stage::Timing);
        assert!(
            !h.told_of(&prep).iter().any(worked),
            "it goes on for nothing"
        );
    }
    assert_eq!(h.folders(), before);
    assert!(h.songs().await[0].has_voice, "it is the one there was");

    // The captions do.
    let events = json!([
        { "tStartMs": 9800, "dDurationMs": 2000, "segs": [{ "utf8": "Ya no quiero volver" }] },
        { "tStartMs": 12_900, "dDurationMs": 2000, "segs": [{ "utf8": "a la casa sin ti" }] },
    ]);
    let written = json!({ "language": "es", "subtitles": { "es": h.track("written", &events) } });
    let url = h.publish("b.mp3", written);
    let item = h.save_from("b.mp3", &url, 100.02, Value::Null);
    let prep = h.prepare(item, From::Written).await;
    h.until(&prep, Stage::Done).await;
    let lyrics = h.karaoke.lyrics(item).await.unwrap();
    let lines: Vec<_> = lyrics.lines.iter().map(|line| line.start).collect();
    assert_eq!(
        (lines, lyrics.marks),
        (vec![9800, 12_900], LyricsMarks::Lines)
    );
    h.is_idle().await;
}

/// S6: what LRCLIB answers is from strangers.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_lrclib_that_misbehaves_only_says_so() {
    let server = MockServer::start_async().await;
    let other = MockServer::start_async().await;
    let elsewhere = other.mock(|_, then| {
        then.status(200)
            .json_body(json!([record(1, 100.0, LYRICS, None)]));
    });
    let answers = |words: &str, answer: &dyn Fn(httpmock::Then) -> httpmock::Then| {
        server.mock(|when, then| {
            when.path("/api/search").query_param("q", words);
            answer(then);
        });
    };
    answers("title-busy", &|then| {
        then.status(429).header("Retry-After", "60")
    });
    answers("title-down", &|then| {
        then.status(500).body("<h1>secret</h1>")
    });
    answers("title-moved", &|then| {
        then.status(302).header("Location", other.url("/"))
    });
    answers("title-odd", &|then| then.status(200).body("<html>"));
    answers("title-huge", &|then| {
        then.status(200).body(" ".repeat(4 * 1024 * 1024 + 1))
    });
    let h = harness_at(server.base_url());
    let item = h.save("a");
    for (words, code) in [
        ("title-busy", ErrorCode::RateLimited),
        ("title-down", ErrorCode::KaraokeFailed),
        ("title-moved", ErrorCode::KaraokeFailed),
        ("title-odd", ErrorCode::KaraokeFailed),
        ("title-huge", ErrorCode::KaraokeFailed),
    ] {
        let Err(e) = h.karaoke.find(item, words).await else {
            panic!("{words}: it is taken");
        };
        assert_eq!(e.code, code, "{words}: {}", e.detail);
        assert!(
            !e.detail.contains(words) && !e.detail.contains("secret"),
            "{}",
            e.detail
        );
    }
    assert_eq!(elsewhere.calls(), 0);
    // Those that are gone, and nobody there.
    let prep = h.prepare(item, From::Found { id: 9 }).await;
    assert_eq!(h.error(&prep).await.0, ErrorCode::NoLyrics);
    let alone = harness();
    let item = alone.save("a");
    let Err(e) = alone.karaoke.find(item, "secreto").await else {
        panic!("nobody answers");
    };
    assert_eq!(e.code, ErrorCode::Network);
    assert!(!e.detail.contains("secreto"), "{}", e.detail);
    h.is_idle().await;
}

/// The real one still answers as this expects, with a song that is in the public domain.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "asks lrclib.net"]
async fn real_lrclib_smoke() {
    let h = harness_at(ymd_core::karaoke::lrclib::LRCLIB.into());
    let item = h.save("a");
    let found = h.karaoke.find(item, "Cielito Lindo").await.unwrap();
    for one in &found {
        println!("{} · {} · {} ms", one.title, one.artist, one.ms);
    }
    assert!((1..=5).contains(&found.len()));
    let prep = h.prepare(item, From::Found { id: found[0].id }).await;
    h.until(&prep, Stage::Done).await;
    let lyrics = h.karaoke.lyrics(item).await.unwrap();
    assert_eq!(lyrics.source, LyricsSource::Found);
    assert!(lyrics.lines.len() > 2);
}

/// Canceled, it does not wait for LRCLIB.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_song_is_canceled_while_its_lyrics_come() {
    let server = MockServer::start_async().await;
    server.mock(|when, then| {
        when.path("/api/get/1");
        then.status(200)
            .delay(Duration::from_secs(120))
            .json_body(record(1, 100.0, LYRICS, None));
    });
    let h = harness_at(server.base_url());
    let item = h.save("a");
    let prep = h.prepare(item, From::Found { id: 1 }).await;
    h.until(&prep, Stage::Lyrics).await;
    let started = Instant::now();
    h.karaoke.cancel(&prep.run_id);
    h.until(&prep, Stage::Canceled).await;
    h.is_idle().await;
    assert!(started.elapsed() < TOO_LONG, "{:?}", started.elapsed());
}

/// What the site has is for the whole song.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_section_does_not_take_what_the_site_has() {
    let h = harness();
    let subtitles = json!([{ "tStartMs": 0, "dDurationMs": 2000, "segs": [{ "utf8": "Ya no" }] }]);
    let info = json!({ "language": "es", "subtitles": { "es": h.track("written", &subtitles) } });
    let url = h.publish("part", info);
    let item = h.save_from("part", &url, 100.02, json!({ "start": 10.0, "end": 110.0 }));
    let options = h.karaoke.options(item).await.unwrap();
    assert_eq!((options.site, options.written), (false, None));
    let prep = h.prepare(item, From::Written).await;
    assert_eq!(h.error(&prep).await.0, ErrorCode::NoLyrics);
    assert!(
        !h.root.join("site/part.json.argv").exists(),
        "the site was asked"
    );
    let prep = h.pasted(item).await;
    h.until(&prep, Stage::Done).await;
}

/// F2: correcting a line touches no other one, and does not listen to the song again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn corrected_lyrics_keep_the_time() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    // Nothing runs from here on.
    *h.env.transcriber.lock().unwrap() = Transcriber::Missing;
    let before = h.karaoke.lyrics(item).await.unwrap();
    let mut lines = as_they_are(&before);
    lines[1].text = "a mi casa sin ti".into();
    let saved = h.karaoke.save_lyrics(item, lines).await.unwrap();
    assert!(saved.reviewed && !before.reviewed);
    assert_eq!(saved.lines[0], before.lines[0]);
    assert_eq!(saved.lines[1].start, before.lines[1].start);
    assert_eq!(text(&saved)[1], "a mi casa sin ti");
    // The words that were already there are where they were heard.
    assert!(
        saved.lines[1].words[4].start.abs_diff(HEARD[8].0) <= 100,
        "{:?}",
        saved.lines[1]
    );
    assert_eq!(h.karaoke.lyrics(item).await.unwrap(), saved);
    assert!(h.songs().await[0].reviewed);
    assert!(matches!(h.told().last(), Some(Told::Songs)));

    // A line in another place begins there, and the rest stays.
    let mut lines = as_they_are(&saved);
    lines[1].start = Some(20_000);
    let moved = h.karaoke.save_lyrics(item, lines).await.unwrap();
    assert_eq!(
        (moved.lines[0].clone(), moved.lines[1].start),
        (saved.lines[0].clone(), 20_000)
    );

    // With other lyrics, the song is found again and nobody has looked at them.
    let pasted = h
        .karaoke
        .paste_lyrics(item, "¡Ya no quiero!\nVolver".into())
        .await
        .unwrap();
    assert_eq!(text(&pasted), ["¡Ya no quiero!", "Volver"]);
    assert_eq!(
        (pasted.source, pasted.reviewed),
        (LyricsSource::Pasted, false)
    );
    assert!(
        pasted.lines[1].start.abs_diff(HEARD[3].0) <= 100,
        "{:?}",
        pasted.lines
    );

    let code =
        |lyrics: Result<KaraokeLyrics, ymd_core::model::CommandError>| lyrics.unwrap_err().code;
    assert_eq!(
        code(h.karaoke.save_lyrics(item, vec![]).await),
        ErrorCode::NoLyrics
    );
    assert_eq!(
        code(h.karaoke.paste_lyrics(item, "a".repeat(20_001)).await),
        ErrorCode::LyricsTooLong
    );
    assert_eq!(h.karaoke.lyrics(item).await.unwrap(), pasted);
    assert_eq!(
        code(h.karaoke.lyrics(item + 1).await),
        ErrorCode::SongDamaged
    );
}

/// S5: they reach no program, and what comes back is only text.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pasted_lyrics_are_only_text() {
    let h = harness();
    let argv = h.path("argv");
    h.does(
        "prepare",
        &format!("argv {argv}\n{READY}\nsong 100000\n{DONE}"),
    );
    h.does(
        "sing",
        &format!("argv {argv}\n{{\"type\":\"ready\",\"protocol\":1}}\norders"),
    );
    let item = h.save("a.mp3");
    let lyrics =
        "--exec calc.exe\n$(rm) && <img src=x onerror=alert(1)>\n\u{202e}oculto\u{200b}\n../../x";
    let prep = h.prepare(item, paste(lyrics)).await;
    h.until(&prep, Stage::Done).await;
    let song = h.sing(item).await;
    h.sings(&song, SingPhase::Paused).await;
    let expected = [
        "--exec calc.exe",
        "$(rm) && <img src=x onerror=alert(1)>",
        "oculto",
        "../../x",
    ];
    assert_eq!(text(&h.karaoke.lyrics(item).await.unwrap()), expected);
    let argv = h.lines("argv").join("\n");
    assert_eq!(argv.lines().count(), 2);
    for word in ["calc", "alert", "oculto", "../"] {
        assert!(!argv.contains(word), "{argv}");
    }

    let refused = |text: String| {
        let request = KaraokePrepRequest {
            item_id: item,
            lyrics: From::Pasted { text },
        };
        let karaoke = Arc::clone(&h.karaoke);
        async move { karaoke.prepare(request).await.unwrap_err().code }
    };
    assert_eq!(refused("a".repeat(20_001)).await, ErrorCode::LyricsTooLong);
    assert_eq!(refused("[Coro]\n".into()).await, ErrorCode::NoLyrics);
    assert!(h.karaoke.preps().is_empty(), "there is no run");
}

/// F11: nothing is left of a song that is no longer in the catalog.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_leaves_the_catalog_leaves_karaoke() {
    let h = harness();
    let (gone, stays) = (h.ready("a.mp3").await, h.ready("b.mp3").await);
    let song = h.sing(gone).await;
    h.sings(&song, SingPhase::Paused).await;
    assert_eq!(h.folders().len(), 2);

    h.env.history.delete(gone).unwrap();
    h.karaoke.forget_gone();
    let last = h.states(&song).pop().unwrap();
    assert_eq!((last.phase, last.why), (SingPhase::Ended, None));
    assert!(matches!(h.told().last(), Some(Told::Songs)));
    let songs = h.songs().await;
    assert_eq!(songs.iter().map(|s| s.item_id).collect::<Vec<_>>(), [stays]);
    // Its folder goes when the program closes what it had open.
    let started = Instant::now();
    while h.folders().len() > 1 {
        assert!(started.elapsed() < TOO_LONG, "{:?}", h.folders());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // One that is being prepared stops.
    h.does("prepare", &format!("pid {}\nhang", h.path("pid")));
    let item = h.save("c.mp3");
    let prep = h.pasted(item).await;
    let process = h.process().await;
    h.env.history.delete(item).unwrap();
    h.karaoke.forget_gone();
    h.until(&prep, Stage::Canceled).await;
    h.is_idle().await;
    assert!(!is_running(&process));
    assert_eq!(h.folders().len(), 1);

    // And taking one out of Karaoke leaves its file and its entry.
    h.karaoke.remove(stays).await.unwrap();
    assert!(h.folders().is_empty() && h.songs().await.is_empty());
    assert_eq!(h.item("b.mp3"), stays);
    assert!(h.root.join("Música/b.mp3").exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_song_that_is_prepared_again_takes_the_place_of_the_other_one() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let before = h.folders();
    let song = h.sing(item).await;
    h.sings(&song, SingPhase::Paused).await;

    // If it fails, there is still the one there was.
    h.does("prepare", "exit 1");
    let prep = h.pasted(item).await;
    h.until(&prep, Stage::Error).await;
    assert_eq!((h.folders(), h.songs().await.len()), (before.clone(), 1));

    std::fs::remove_file(h.root.join("bin/prepare")).unwrap();
    let prep = h.prepare(item, paste("Otra letra")).await;
    h.until(&prep, Stage::Done).await;
    h.is_idle().await;
    assert_eq!(text(&h.karaoke.lyrics(item).await.unwrap()), ["Otra letra"]);
    // The one that is being sung stays until it is closed.
    assert_eq!(h.folders().len(), 2);
    h.order(&song, SingOrder::Stop);
    let started = Instant::now();
    while h.folders() != [prep.run_id.to_string()] {
        assert!(started.elapsed() < TOO_LONG, "{:?}", h.folders());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_ne!(h.folders(), before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_is_not_installed_is_said_all_together() {
    let h = harness();
    let item = h.save("a.mp3");
    *h.env.separator.lock().unwrap() = Separator::Missing;
    let prep = h.pasted(item).await;
    let failed = h.until(&prep, Stage::Error).await;
    assert_eq!(failed.error.unwrap().code, ErrorCode::SeparatorMissing);
    let separator = failed.missing.unwrap();
    assert!(separator > separator::fast_model().bytes);
    assert_eq!(h.karaoke.missing_for(&prep.run_id), Some(false));

    *h.env.karaoke.lock().unwrap() = Program::Missing;
    let again = h.pasted(item).await;
    assert_ne!(again.run_id, prep.run_id);
    let failed = h.until(&again, Stage::Error).await;
    assert_eq!(failed.error.unwrap().code, ErrorCode::KaraokeMissing);
    assert!(failed.missing.unwrap() >= separator);
    let sing = h.karaoke.sing(request(item, 1.0, 0.0)).await.unwrap_err();
    assert_eq!(sing.code, ErrorCode::KaraokeMissing);
    h.is_idle().await;
    h.karaoke.cancel(&again.run_id);
    assert_eq!(h.karaoke.missing_for(&again.run_id), None);
}

/// S6: whatever the program says or leaves, it neither hangs ymd nor gets a song in the list.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_program_that_misbehaves_does_not_prepare_a_song() {
    use ErrorCode::{DiskFull, KaraokeFailed, SongDamaged};
    let mut h = harness();
    let item = h.save("a.mp3");
    let error = |kind: &str| {
        format!("{READY}\n{{\"type\":\"error\",\"kind\":\"{kind}\",\"detail\":\"x\"}}\nexit 1")
    };
    let cases = [
        (error("audio"), KaraokeFailed),
        (error("disk"), DiskFull),
        ("exit 1".into(), KaraokeFailed),
        ("not JSON".into(), KaraokeFailed),
        ("hang".into(), KaraokeFailed),
        (format!("{READY}\nhang"), KaraokeFailed),
        (READY.replace(":1", ":2"), KaraokeFailed),
        (
            format!("{READY}\nsong 100000\n{DONE}\nexit 1"),
            KaraokeFailed,
        ),
        // It says that it is done and it is not.
        (format!("{READY}\n{DONE}"), SongDamaged),
        (format!("{READY}\nsong 0\n{DONE}"), SongDamaged),
        (
            format!("{READY}\nsong 18446744073709551615\n{DONE}"),
            SongDamaged,
        ),
    ];
    for (script, code) in cases {
        h.waits(match script.as_str() {
            // The separator has to start before it.
            "hang" => Limits {
                ready: Duration::from_secs(8),
                ..CALM
            },
            script => limits_of(script),
        });
        h.does("prepare", &script);
        let prep = h.pasted(item).await;
        let (got, detail) = h.error(&prep).await;
        assert_eq!(got, code, "{script}: {detail}");
        h.is_idle().await;
    }
    assert!(h.songs().await.is_empty() && h.folders().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn canceling_stops_the_program_that_is_at_work() {
    let h = harness();
    let hang = format!("pid {}\n{READY}\nhang", h.path("pid"));
    let item = h.save("a.mp3");
    for name in ["prepare", "separate"] {
        h.does(name, &hang);
        let prep = h.pasted(item).await;
        // Asking again is the same run.
        assert_eq!(h.pasted(item).await.run_id, prep.run_id);
        let process = h.process().await;
        assert!(h.karaoke.needs_karaoke() && h.karaoke.needs_transcriber());
        assert_eq!(h.karaoke.needs_separator(), name == "separate");
        h.karaoke.cancel(&prep.run_id);
        h.until(&prep, Stage::Canceled).await;
        h.is_idle().await;
        assert!(!is_running(&process), "{name}");
        std::fs::remove_file(process).unwrap();
    }
    assert!(!h.karaoke.needs_karaoke());
}

/// Two times are better than one, but the second one is not worth the song.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hearing_the_whole_song_may_fail() {
    let h = harness();
    let item = h.save("a.mp3");
    std::fs::write(h.root.join("Música/a.mp3"), "100.02 s\nexit 1").unwrap();
    let prep = h.pasted(item).await;
    h.until(&prep, Stage::Done).await;
    let lyrics = h.karaoke.lyrics(item).await.unwrap();
    assert!(
        lyrics.lines[0].start.abs_diff(10_000) <= 100,
        "{:?}",
        lyrics.lines
    );

    // Without the voice there is nothing to tell the times with.
    h.does("voice", "100 s\nexit 1");
    let prep = h.pasted(item).await;
    h.until(&prep, Stage::Error).await;
    h.is_idle().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_song_that_is_too_long_is_refused_before_any_work() {
    let h = harness();
    let url = h.publish("long", json!({}));
    let item = h.save_from("long", &url, 1201.0, Value::Null);
    let prep = h.pasted(item).await;
    assert_eq!(h.error(&prep).await.0, ErrorCode::SongTooLong);
    let stages: Vec<_> = h.told_of(&prep).iter().map(|prep| prep.stage).collect();
    assert_eq!(stages, [Stage::Queued, Stage::Lyrics, Stage::Error]);
}

/// F8. Whoever chooses it knows before looking for its lyrics.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_long_song_is_told_before_anything() {
    let h = harness();
    let url = h.publish("long", json!({}));
    let item = h.save_from("long", &url, 1201.0, Value::Null);
    let error = h.karaoke.options(item).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::SongTooLong);
    assert!(
        !h.root.join("site/long.json.argv").exists(),
        "the site was asked"
    );
    // One that nobody can measure is still offered: preparing it says why it can't be.
    let item = h.save("gone");
    std::fs::remove_file(h.root.join("Música/gone")).unwrap();
    let options = h.karaoke.options(item).await.unwrap();
    assert!(options.site && options.draft);
}

/// S6 and F8. What is left is a program that listens, LRCLIB and pasting them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_own_file_asks_no_site() {
    let h = harness();
    let item = h.save("mine");
    assert!(h.karaoke.options(item).await.unwrap().site);
    own(&h.root.join("history.sqlite3"), item);
    fake::put(&h.root.join("bin").join(exe_name("yt-dlp")));
    // What it is told, a line each time.
    std::fs::write(h.root.join("bin/yt-dlp.argv"), "").unwrap();

    let options = h.karaoke.options(item).await.unwrap();
    assert_eq!((options.site, options.written), (false, None));
    assert!(options.draft);
    let prep = h.prepare(item, From::Written).await;
    assert_eq!(h.error(&prep).await.0, ErrorCode::NoLyrics);
    let prep = h.prepare(item, From::Draft).await;
    h.until(&prep, Stage::Done).await;

    // Without that program, the site is not the one to ask.
    *h.env.transcriber.lock().unwrap() = Transcriber::Missing;
    assert!(!h.karaoke.options(item).await.unwrap().draft);
    let prep = h.pasted(item).await;
    assert_eq!(h.error(&prep).await.0, ErrorCode::TranscriberMissing);
    assert_eq!(h.lines("bin/yt-dlp.argv"), [""; 0]);
    h.is_idle().await;
}

/// The song stops by itself when the window is not there, so nobody else may say that it is.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_window_gives_the_orders_and_only_it_says_that_it_is_there() {
    let h = harness();
    let argv = h.path("argv");
    h.does(
        "sing",
        &format!("argv {argv}\n{{\"type\":\"ready\",\"protocol\":1}}\norders"),
    );
    let item = h.ready("a.mp3").await;
    let song = h.karaoke.sing(request(item, 7.0, f64::NAN)).await.unwrap();
    let paused = h.sings(&song, SingPhase::Paused).await;
    assert_eq!((paused.ms, paused.why), (0, Some(SingPause::Asked)));
    let argv: Vec<String> = serde_json::from_str(&h.lines("argv")[0]).unwrap();
    assert_eq!(
        (after(&argv, "--music"), after(&argv, "--voice")),
        ("1", "0")
    );
    assert!(!argv.iter().any(|arg| arg == "--microphone"), "{argv:?}");

    h.order(&song, SingOrder::Seek { ms: u64::MAX });
    h.order(&song, PLAY);
    let playing = h.sings(&song, SingPhase::Playing).await;
    assert_eq!((playing.ms, playing.why), (100_000, None));
    // It already plays: there is no answer to wait for.
    h.order(&song, PLAY);
    h.order(
        &song,
        SingOrder::Volume {
            music: 2.0,
            voice: -1.0,
        },
    );
    h.order(&song, SingOrder::Alive);
    let orders = h.orders(5).await;
    let expected = [
        json!({ "do": "seek", "ms": 100_000 }),
        json!({ "do": "play", "microphone": false }),
        json!({ "do": "play", "microphone": false }),
        json!({ "do": "volume", "music": 1.0, "voice": 0.0 }),
        json!({ "do": "alive" }),
    ];
    assert_eq!(orders, expected);
    h.order(&song, SingOrder::Pause);
    h.sings(&song, SingPhase::Paused).await;
    // In pause nobody says anything for longer than the program may be quiet, and nothing goes to it.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(h.states(&song).pop().unwrap().phase, SingPhase::Paused);
    assert_eq!(h.orders(6).await.len(), 6);

    // An order for another song is no error, and does nothing to this one.
    h.karaoke.order(&JobId::new_v4(), SingOrder::Stop).unwrap();
    assert!(h.karaoke.needs_karaoke());
    h.order(&song, SingOrder::Stop);
    let ended = h.states(&song).pop().unwrap();
    assert_eq!(
        (ended.phase, ended.why, ended.ms),
        (SingPhase::Ended, None, 100_000)
    );
    h.order(&song, PLAY);
    h.is_free().await;
}

/// The page in a hidden window may not know that it is, and go on saying that the song is in view.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hidden_window_does_not_keep_the_song_going() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let song = h.sing(item).await;
    h.sings(&song, SingPhase::Paused).await;
    h.order(&song, PLAY);
    h.sings(&song, SingPhase::Playing).await;
    // Seen again and again, nothing changes.
    h.karaoke.in_view(true);
    h.karaoke.in_view(true);
    assert_eq!(h.orders(1).await.len(), 1);

    h.karaoke.in_view(false);
    h.karaoke.in_view(false);
    let paused = h.sings(&song, SingPhase::Paused).await;
    assert_eq!(paused.why, Some(SingPause::Asked));
    // Only what does not make it go on gets through, and the window learns it.
    let orders = [SingOrder::Alive, PLAY, SingOrder::Seek { ms: 5 }];
    assert_eq!(
        orders.map(|order| h.order(&song, order)),
        [false, false, true]
    );
    let orders = h.orders(3).await;
    assert_eq!(
        (&orders[1]["do"], &orders[2]["do"]),
        (&json!("pause"), &json!("seek"))
    );
    assert_eq!(h.states(&song).last().unwrap().phase, SingPhase::Paused);

    // Back in view it does not go on by itself, but it can.
    h.karaoke.in_view(true);
    h.order(&song, SingOrder::Alive);
    assert_eq!(h.orders(4).await[3]["do"], json!("alive"));
    assert_eq!(h.states(&song).last().unwrap().phase, SingPhase::Paused);
    h.order(&song, PLAY);
    h.sings(&song, SingPhase::Playing).await;
}

/// The add-on can be changed as soon as nobody sings: when they leave, and when the program ends
/// by itself because the window is somewhere else.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_song_that_is_over_does_not_hold_the_program() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let pid = h.root.join("pid");
    h.does(
        "sing",
        &format!(
            "pid {}\n{{\"type\":\"ready\",\"protocol\":1}}\norders",
            pid.display()
        ),
    );
    let song = h.sing(item).await;
    h.sings(&song, SingPhase::Paused).await;
    assert!(h.karaoke.needs_karaoke());
    h.order(&song, SingOrder::Stop);
    h.is_free().await;
    assert!(!is_running(&pid), "its file cannot be deleted yet");

    let silence = r#"{"type":"error","kind":"silence"}"#;
    h.does(
        "sing",
        &format!("{{\"type\":\"ready\",\"protocol\":1}}\n{silence}"),
    );
    let song = h.sing(item).await;
    let ended = h.sings(&song, SingPhase::Ended).await;
    assert_eq!(ended.why, Some(SingPause::Silence));
    h.is_free().await;
}

/// Without the add-on nothing is sung, and with it again everything is as it was.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_songs_wait_for_the_program_to_come_back() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let (lyrics, folders) = (h.karaoke.lyrics(item).await.unwrap(), h.folders());
    let program = std::mem::replace(&mut *h.env.karaoke.lock().unwrap(), Program::Missing);
    let missing = h.karaoke.sing(request(item, 1.0, 0.0)).await.unwrap_err();
    assert_eq!(missing.code, ErrorCode::KaraokeMissing);
    h.karaoke.forget_gone();
    assert_eq!(h.karaoke.sweep(), 0);
    assert_eq!((h.songs().await.len(), h.folders()), (1, folders));

    *h.env.karaoke.lock().unwrap() = program;
    assert_eq!(h.karaoke.lyrics(item).await.unwrap(), lyrics);
    let song = h.sing(item).await;
    h.sings(&song, SingPhase::Paused).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_window_hears_how_the_song_goes() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let lines = [
        r#"{"type":"ready","protocol":1,"ms":100000}"#,
        "until play",
        r#"{"type":"playing","ms":0,"microphone":false}"#,
        r#"{"type":"position","ms":10}"#,
        r#"{"type":"something new"}"#,
        r#"{"type":"paused","ms":2100,"why":"silence"}"#,
        "until play",
        r#"{"type":"paused","ms":2100,"why":"output"}"#,
        "until play",
        r#"{"type":"playing","ms":2100}"#,
    ];
    let script = lines.join("\n");
    h.does(
        "sing",
        &format!("{script}\n{{\"type\":\"done\",\"ended\":true}}"),
    );
    let song = h.sing(item).await;
    for count in 1..=3 {
        let started = Instant::now();
        while h
            .states(&song)
            .iter()
            .filter(|s| s.phase == SingPhase::Paused)
            .count()
            < count
        {
            assert!(started.elapsed() < TOO_LONG, "{:?}", h.states(&song));
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        h.order(&song, PLAY);
    }
    h.sings(&song, SingPhase::Ended).await;
    use SingPhase::{Ended, Loading, Paused, Playing};
    let states = h.states(&song);
    let told: Vec<_> = states.iter().map(|s| (s.phase, s.ms, s.why)).collect();
    let expected = [
        (Loading, 0, None),
        (Paused, 0, Some(SingPause::Asked)),
        // Two places so close are told once.
        (Playing, 0, None),
        (Paused, 2100, Some(SingPause::Silence)),
        (Paused, 2100, Some(SingPause::Output)),
        (Playing, 2100, None),
        (Ended, 100_000, None),
    ];
    assert_eq!(told, expected);
    assert!(states.windows(2).all(|two| two[0].at <= two[1].at));

    // In a pause that is too long it closes, and says where it was.
    h.does(
        "sing",
        &format!("{script}\n{{\"type\":\"error\",\"kind\":\"silence\"}}")
            .replace("until play\n", ""),
    );
    let song = h.sing(item).await;
    let ended = h.sings(&song, SingPhase::Ended).await;
    assert_eq!((ended.ms, ended.why), (2100, Some(SingPause::Silence)));
}

/// S1: what listens is closed with the song, whatever ends it, and nothing says that it is open when
/// it is not.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_microphone_closes_with_the_song() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let (pid, argv) = (h.root.join("pid"), h.path("argv"));
    h.does(
        "sing",
        &format!("argv {argv}\npid {}\n{OPENS}\norders", pid.display()),
    );
    for way in ["stop", "another", "gone", "closed"] {
        let mut ask = turn(item, "Ana");
        ask.turn.as_mut().unwrap().delay = 5000;
        let song = h.karaoke.sing(ask).await.unwrap();
        h.sings(&song, SingPhase::Paused).await;
        h.order(&song, SING);
        assert!(h.sings(&song, SingPhase::Playing).await.microphone);
        assert!(is_running(&pid));

        // Nobody sees the window: it pauses, which is what closes the microphone.
        h.karaoke.in_view(false);
        assert!(!h.sings(&song, SingPhase::Paused).await.microphone);
        assert!(!h.order(&song, SING));
        h.karaoke.in_view(true);
        h.order(&song, SING);
        h.sings(&song, SingPhase::Playing).await;

        match way {
            "stop" => assert!(h.order(&song, SingOrder::Stop)),
            "another" => {
                let other = h.sing(item).await;
                h.order(&other, SingOrder::Stop);
            }
            "gone" => h.karaoke.remove(item).await.unwrap(),
            _ => h.karaoke.shutdown().await,
        }
        let ended = h.states(&song).pop().unwrap();
        assert_eq!(
            (ended.phase, ended.microphone),
            (SingPhase::Ended, false),
            "{way}"
        );
        h.stops(&pid).await;
        h.is_free().await;
        std::fs::remove_file(&pid).unwrap();
        if way == "gone" {
            let prep = h.pasted(item).await;
            h.until(&prep, Stage::Done).await;
        }
    }
    let argv: Vec<String> = serde_json::from_str(&h.lines("argv")[0]).unwrap();
    assert_eq!(
        (after(&argv, "--microphone"), after(&argv, "--delay")),
        ("usb", "1000")
    );
}

/// S1: one that does not notice that nobody can give it orders any more is closed, with whatever it
/// had open.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_program_that_does_not_let_go_is_closed() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let pid = h.root.join("pid");
    let stuck = |lines: &str| format!("pid {}\n{OPENS}\n{lines}hang", pid.display());
    h.does("sing", &stuck(&format!("until play\n{PLAYS}\n")));
    h.does("listen", &stuck(""));
    let closes = async |what: &str, since: Instant| {
        h.stops(&pid).await;
        let took = since.elapsed();
        println!("{what}: {took:?}");
        // One second, and what it takes to a busy computer.
        assert!(took < Duration::from_secs(3), "{what}: {took:?}");
        h.is_free().await;
        std::fs::remove_file(&pid).unwrap();
    };
    let song = h.karaoke.sing(turn(item, "Ana")).await.unwrap();
    h.sings(&song, SingPhase::Paused).await;
    h.order(&song, SING);
    h.sings(&song, SingPhase::Playing).await;
    let since = Instant::now();
    h.order(&song, SingOrder::Stop);
    closes("a song", since).await;

    let check = h.check(SoundCheckKind::Level).await;
    h.checked(&check, SoundCheckPhase::Running).await;
    let since = Instant::now();
    h.karaoke.in_view(false);
    closes("a microphone", since).await;
}

/// S6: an order that was given behind another one has its answer too, and one that never comes ends
/// the song.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_answer_to_one_order_is_not_that_of_the_next_one() {
    let mut h = harness();
    let item = h.ready("a.mp3").await;
    // What is seen before it hangs does not have to be in a hurry.
    h.waits(Limits {
        quiet: Duration::from_secs(5),
        ..CALM
    });
    let lines = [PLAYS, "until pause", "until play", RESTS, "hang"];
    h.does(
        "sing",
        &[&[OPENS, "until play"], &lines[..]].concat().join("\n"),
    );
    let song = h.karaoke.sing(turn(item, "Ana")).await.unwrap();
    h.sings(&song, SingPhase::Paused).await;
    h.order(&song, SING);
    h.sings(&song, SingPhase::Playing).await;
    h.order(&song, SingOrder::Pause);
    h.order(&song, SING);
    let failed = h.sings(&song, SingPhase::Error).await.error.unwrap();
    assert_eq!(failed.code, ErrorCode::KaraokeFailed);
    assert!(failed.detail.contains("stopped answering"), "{failed:?}");
}

/// F1, F2 and F4 of the key: a song is opened in the one it has, and it changes while it goes on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_song_sounds_in_its_key() {
    let mut h = harness();
    let (item, other) = (h.ready("a.mp3").await, h.ready("b.mp3").await);
    h.notes_its_key();
    let song = h.sing(item).await;
    h.sings(&song, SingPhase::Paused).await;
    // As it was recorded, the program is told nothing.
    assert_eq!(h.opened_in(), None);
    h.order(&song, SingOrder::Stop);
    h.is_free().await;

    h.set_key(item, -2).await;
    let keys = h.songs().await.into_iter().map(|song| song.key.semitones());
    assert_eq!(keys.collect::<Vec<_>>(), [0, -2]);
    let song = h.karaoke.sing(turn(item, "Ana")).await.unwrap();
    h.sings(&song, SingPhase::Paused).await;
    assert_eq!(h.opened_in().as_deref(), Some("-2"));
    h.order(&song, SingOrder::Seek { ms: 5000 });
    h.order(&song, SING);
    h.sings(&song, SingPhase::Playing).await;

    // It goes on in the same place, with the microphone open, and it is no jump.
    let before = h.states(&song).len();
    h.set_key(item, 6).await;
    h.sounds_in(6).await;
    let started = Instant::now();
    while h.states(&song).len() == before {
        assert!(
            started.elapsed() < TOO_LONG,
            "it does not say that it plays"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let states = h.states(&song);
    let after: Vec<_> = states[before..]
        .iter()
        .map(|state| (state.phase, state.ms, state.microphone))
        .collect();
    assert_eq!(after, [(SingPhase::Playing, 5000, true)]);
    // That of another song is saved, and this one does not hear of it. The same one is not said.
    h.set_key(other, 1).await;
    h.set_key(item, 6).await;
    h.set_key(item, 5).await;
    h.sounds_in(5).await;
    assert_eq!(h.keys(), [6, 5]);
    h.order(&song, SingOrder::Stop);
    h.is_free().await;

    // In pause it says nothing, and nobody waits for it: that is longer than it may be quiet.
    h.waits(Limits {
        quiet: Duration::from_secs(1),
        ..CALM
    });
    let song = h.sing(other).await;
    h.sings(&song, SingPhase::Paused).await;
    assert_eq!(h.opened_in().as_deref(), Some("1"));
    let told = h.states(&song).len();
    h.set_key(other, 0).await;
    h.sounds_in(0).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let states = h.states(&song);
    assert_eq!(
        (states.len(), states[told - 1].phase),
        (told, SingPhase::Paused)
    );
    h.order(&song, SingOrder::Stop);
    h.is_free().await;

    // What is not in Karaoke has none.
    h.karaoke.remove(item).await.unwrap();
    let key = SongKey::try_from(1).unwrap();
    let e = h.karaoke.set_key(item, key).await.unwrap_err();
    assert_eq!(e.code, ErrorCode::SongDamaged);
}

/// F4 of the key: what is done with a song leaves it as it was.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_song_that_is_prepared_or_corrected_keeps_its_key() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    h.notes_its_key();
    h.set_key(item, -5).await;
    let lyrics = h.karaoke.lyrics(item).await.unwrap();
    let mut lines = as_they_are(&lyrics);
    lines[0].text = "Otra cosa".into();
    h.karaoke.save_lyrics(item, lines).await.unwrap();
    assert_eq!(h.songs().await[0].key.semitones(), -5);
    h.karaoke
        .paste_lyrics(item, "Otra letra".into())
        .await
        .unwrap();
    let prep = h.pasted(item).await;
    h.until(&prep, Stage::Done).await;
    let song = h.sing(item).await;
    h.sings(&song, SingPhase::Paused).await;
    assert_eq!(h.opened_in().as_deref(), Some("-5"));
}

/// Whatever comes first, a song ends up in the last key that it was given.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_last_key_is_the_one_that_sounds() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    h.notes_its_key();
    // It can change while the song is being opened, and before the program is there to hear it.
    for n in 0..20 {
        let last = i64::from(n) % 13 - 6;
        let key = SongKey::try_from(last).unwrap();
        let karaoke = Arc::clone(&h.karaoke);
        let song = tokio::spawn(async move { karaoke.sing(turn(item, "Ana")).await });
        // A little later each time, so that it falls in every moment of that.
        let since = Instant::now();
        while since.elapsed() < Duration::from_micros(250) * n {
            std::hint::spin_loop();
        }
        h.karaoke.set_key(item, key).await.unwrap();
        h.sounds_in(last).await;
        h.order(&song.await.unwrap().unwrap(), SingOrder::Stop);
        h.is_free().await;
        for notes in ["argv", "bin/orders"] {
            std::fs::write(h.root.join(notes), "").unwrap();
        }
    }

    // Many in a row while it plays: the program can get only some of them, and always the last one.
    let song = h.sing(item).await;
    h.sings(&song, SingPhase::Paused).await;
    h.order(&song, PLAY);
    h.sings(&song, SingPhase::Playing).await;
    for semitones in [-6, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4] {
        h.set_key(item, semitones).await;
    }
    h.sounds_in(4).await;
    let keys = h.keys();
    assert!(keys.is_sorted(), "{keys:?}");
    assert_eq!(h.songs().await[0].key.semitones(), 4);
    // It still answers.
    h.order(&song, SingOrder::Pause);
    h.sings(&song, SingPhase::Paused).await;
}

/// S2: of a voice there are some numbers, and nothing of it stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_numbers_come_out() {
    fn files(dir: &Path, found: &mut Vec<(PathBuf, u64)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                files(&entry.path(), found);
            } else if entry.file_name() != "orders" {
                found.push((entry.path(), entry.metadata().unwrap().len()));
            }
        }
    }
    let all = |h: &Harness| {
        let mut found = Vec::new();
        files(&h.root, &mut found);
        found.sort();
        found
    };
    let h = harness();
    let item = h.ready("a.mp3").await;
    h.does("sing", &sings(&[FIRST, SECOND, RESTS, "orders"]));
    let before = all(&h);
    let song = h.karaoke.sing(turn(item, "Ana")).await.unwrap();
    h.sings(&song, SingPhase::Paused).await;
    h.order(&song, SING);
    let started = Instant::now();
    while h.states(&song).last().unwrap().ms < 20_000 {
        assert!(started.elapsed() < TOO_LONG);
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    h.order(&song, SingOrder::Stop);
    h.is_free().await;
    assert_eq!(all(&h), before);
    let voices = h.voices();
    assert_eq!(voices.len(), 58 + 61);
    for voice in voices {
        let told = serde_json::to_value(voice).unwrap();
        let told = told.as_object().unwrap();
        assert_eq!(told.len(), 5, "{told:?}");
        assert_eq!(told["runId"], json!(song.run_id));
        assert!(told["heard"].is_boolean(), "{told:?}");
        for number in ["ms", "note", "level"] {
            assert!(told[number].is_number(), "{told:?}");
        }
    }
}

/// F3 and F6: the points come from what is heard, line by line, and each line is told once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_line_is_told_when_it_is_over() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let between = position(12_500);
    let lines = [FIRST, &between, "voice 13000 15000 63 0.6", RESTS, "orders"];
    h.does("sing", &sings(&lines));
    let song = h.karaoke.sing(turn(item, "Ana")).await.unwrap();
    let zero = SingScore {
        points: 0,
        hits: 0,
        last: None,
        best: None,
        record: false,
    };
    assert_eq!(song.score, Some(zero));
    h.sings(&song, SingPhase::Paused).await;
    h.order(&song, SING);
    let started = Instant::now();
    let last = loop {
        let last = h.states(&song).pop().unwrap();
        if last.ms == 20_000 {
            break last.score.unwrap();
        }
        assert!(started.elapsed() < TOO_LONG, "{last:?}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    // One was sung well, and the other three semitones away.
    assert!((4000..6000).contains(&last.points), "{last:?}");
    assert_eq!(last.best, Some(0));
    let mut told: Vec<_> = h.states(&song);
    told.dedup_by_key(|state| state.score.as_ref().and_then(|score| score.last));
    let told: Vec<_> = told.iter().filter_map(|s| s.score.as_ref()?.last).collect();
    let line = |line, verdict| LineVerdict { line, verdict };
    let expected = [line(0, SingVerdict::Perfect), line(1, SingVerdict::Missed)];
    assert_eq!(told, expected);

    // Sent somewhere else, the points start again: those of before are not of this place.
    h.order(&song, SingOrder::Seek { ms: 0 });
    let started = Instant::now();
    while h.states(&song).last().unwrap().ms != 0 {
        assert!(started.elapsed() < TOO_LONG);
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let again = h.states(&song).pop().unwrap().score.unwrap();
    assert_eq!((again.points, again.last), (0, None));

    // The delay changes while it plays, and never gets out of what the program takes.
    h.order(&song, SingOrder::Delay { ms: -9000 });
    let orders = h.orders(3).await;
    assert_eq!(orders[2], json!({ "do": "delay", "ms": -500 }));
}

/// A jump that is asked for right after playing has one answer, and what was being said before is
/// not of the new place.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_was_heard_before_a_jump_does_not_count() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let far = r#"{"type":"playing","ms":60000,"microphone":true}"#;
    let (there, end) = (position(60_100), position(20_000));
    let lines = [
        OPENS,
        "until play",
        "until seek",
        far,
        &there,
        FIRST,
        PLAYS,
        FIRST,
        SECOND,
        &end,
        ENDS,
    ];
    h.does("sing", &lines.join("\n"));
    let song = h.karaoke.sing(turn(item, "Ana")).await.unwrap();
    h.sings(&song, SingPhase::Paused).await;
    h.order(&song, SING);
    h.order(&song, SingOrder::Seek { ms: 0 });
    let ended = h.sings(&song, SingPhase::Ended).await;
    let score = ended.score.unwrap();
    assert_eq!((score.points, score.record), (10_000, true));
    assert_eq!(h.voices().len(), 58 + 61);
}

/// F9: without a microphone it is as it was, and leaving it in the middle leaves the points too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_a_microphone_there_are_no_points() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let song = h.sing(item).await;
    h.sings(&song, SingPhase::Paused).await;
    // Nobody said who sings, so the microphone has nothing to do.
    h.order(&song, SING);
    let playing = h.sings(&song, SingPhase::Playing).await;
    assert_eq!((playing.microphone, playing.score), (false, None));
    assert_eq!(
        h.orders(1).await[0],
        json!({ "do": "play", "microphone": false })
    );
    h.order(&song, SingOrder::Stop);
    h.is_free().await;

    let song = h.karaoke.sing(turn(item, "Ana")).await.unwrap();
    assert!(h.sings(&song, SingPhase::Paused).await.score.is_some());
    h.order(&song, SING);
    assert!(h.sings(&song, SingPhase::Playing).await.score.is_some());
    h.order(&song, SingOrder::Pause);
    assert!(h.sings(&song, SingPhase::Paused).await.score.is_some());
    h.order(&song, PLAY);
    assert_eq!(h.sings(&song, SingPhase::Playing).await.score, None);
    h.order(&song, SingOrder::Pause);
    h.sings(&song, SingPhase::Paused).await;
    h.order(&song, SING);
    let playing = h.sings(&song, SingPhase::Playing).await;
    assert_eq!((playing.microphone, playing.score), (false, None));
    h.order(&song, SingOrder::Stop);
    h.is_free().await;

    // Nor is there a mark, nor anything of a voice that nobody asked for.
    h.does("sing", &sings(&[FIRST, SECOND, ENDS]));
    let song = h.sing(item).await;
    h.sings(&song, SingPhase::Paused).await;
    h.order(&song, PLAY);
    assert_eq!(h.sings(&song, SingPhase::Ended).await.score, None);
    assert_eq!((h.voices().len(), h.songs().await[0].best.len()), (0, 0));
}

/// F8: a song that closed in a long pause goes on from its place, with its points.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_long_pause_keeps_the_points() {
    let h = harness();
    let (item, other) = (h.ready("a.mp3").await, h.ready("b.mp3").await);
    let halfway = position(12_500);
    let left = [
        FIRST,
        &halfway,
        r#"{"type":"paused","ms":12500,"why":"silence"}"#,
        r#"{"type":"error","kind":"silence"}"#,
    ];
    let left = sings(&left);
    let leave = async |ask: SingRequest| {
        h.does("sing", &left);
        let song = h.karaoke.sing(ask).await.unwrap();
        h.sings(&song, SingPhase::Paused).await;
        h.order(&song, SING);
        let ended = h.sings(&song, SingPhase::Ended).await;
        assert_eq!((ended.ms, ended.why), (12_500, Some(SingPause::Silence)));
        h.is_free().await;
        ended
    };
    let back = |item: i64, name: &str, run: JobId| SingRequest {
        after: Some(run),
        ..turn(item, name)
    };
    let before = leave(turn(item, "Ana")).await;
    let points = before.score.unwrap().points;
    assert!((4000..6000).contains(&points), "{points}");

    // The key can change meanwhile, and it goes on in the new one with the same points.
    h.set_key(item, -4).await;
    let there = r#"{"type":"paused","ms":12500,"why":"asked"}"#;
    let plays = r#"{"type":"playing","ms":12500,"microphone":true}"#;
    let argv = format!("argv {}", h.path("argv"));
    let goes_on = [
        &argv,
        OPENS,
        "until seek",
        there,
        "until play",
        plays,
        SECOND,
        ENDS,
    ];
    h.does("sing", &goes_on.join("\n"));
    let song = back(item, "Ana", before.run_id);
    let song = h.karaoke.sing(song).await.unwrap();
    assert_eq!(
        (song.ms, song.score.as_ref().unwrap().points),
        (12_500, points)
    );
    let paused = h.sings(&song, SingPhase::Paused).await;
    assert_eq!((paused.ms, paused.score.unwrap().points), (12_500, points));
    // It was not in pause anywhere else.
    assert_eq!(h.states(&song).len(), 2);
    assert_eq!(h.opened_in().as_deref(), Some("-4"));
    h.order(&song, SING);
    let ended = h.sings(&song, SingPhase::Ended).await.score.unwrap();
    assert_eq!((ended.points, ended.record), (10_000, true));

    // It is remembered once, and only for whoever sang it.
    let again = async |ask: SingRequest| {
        std::fs::remove_file(h.root.join("bin/sing")).unwrap();
        h.is_free().await;
        let song = h.karaoke.sing(ask).await.unwrap();
        h.order(&song, SingOrder::Stop);
        h.is_free().await;
        (song.ms, song.score.map(|score| score.points))
    };
    assert_eq!(again(back(item, "Ana", before.run_id)).await, (0, Some(0)));
    let run = leave(turn(item, "Ana")).await.run_id;
    assert_eq!(again(back(item, "Beto", run)).await, (0, Some(0)));
    let run = leave(turn(item, "Ana")).await.run_id;
    assert_eq!(again(back(other, "Ana", run)).await, (0, Some(0)));
    leave(turn(item, "Ana")).await;
    assert_eq!(again(turn(item, "Ana")).await, (0, Some(0)));
    // Without points it has its place, and nothing else.
    let run = leave(turn(item, "Ana")).await.run_id;
    let without = SingRequest {
        turn: None,
        ..back(item, "", run)
    };
    assert_eq!(again(without).await, (12_500, None));
}

/// Whoever sings or tries their microphone says whether the noise is taken out of it, and ymd always
/// passes it on. A delay is measured with the sound as it comes, whatever they say.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_noise_is_taken_out_if_it_is_asked_for() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let argv = h.path("argv");
    for does in ["sing", "listen"] {
        h.does(does, &format!("argv {argv}\n{OPENS}\norders"));
    }
    h.does("delay", &format!("argv {argv}\n{OPENS}\norders"));
    for clean in [true, false] {
        let mut ask = turn(item, "Ana");
        ask.turn.as_mut().unwrap().clean = clean;
        let song = h.karaoke.sing(ask).await.unwrap();
        h.sings(&song, SingPhase::Paused).await;
        for kind in [SoundCheckKind::Level, SoundCheckKind::Delay] {
            let check = h.check_with(kind, clean).await;
            h.checked(&check, SoundCheckPhase::Running).await;
        }
    }
    // Without a microphone there is nothing to take it out of.
    let song = h.sing(item).await;
    h.sings(&song, SingPhase::Paused).await;
    let told = h.lines("argv").into_iter().map(|argv| {
        let argv: Vec<String> = serde_json::from_str(&argv).unwrap();
        let given = argv.iter().any(|arg| arg == "--clean");
        let clean = given.then(|| after(&argv, "--clean").to_owned());
        (argv[0].clone(), clean)
    });
    let told: Vec<_> = told.collect();
    let told: Vec<_> = told
        .iter()
        .map(|(does, clean)| (does.as_str(), clean.as_deref()))
        .collect();
    let expected = [
        ("sing", Some("1")),
        ("listen", Some("1")),
        ("delay", None),
        ("sing", Some("0")),
        ("listen", Some("0")),
        ("delay", None),
        ("sing", Some("0")),
    ];
    assert_eq!(told, expected);
}

/// A song in pause goes on as it began, also once its program was closed: the points are of a voice
/// that was heard in one way. What was chosen meanwhile is for the next one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_long_pause_keeps_the_noise_as_it_was() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let argv = format!("argv {}", h.path("argv"));
    let halfway = position(12_500);
    let left = [
        FIRST,
        &halfway,
        r#"{"type":"paused","ms":12500,"why":"silence"}"#,
        r#"{"type":"error","kind":"silence"}"#,
    ];
    let left = format!("{argv}\n{}", sings(&left));
    let sing = async |clean: bool, after: Option<JobId>| {
        let mut ask = turn(item, "Ana");
        ask.turn.as_mut().unwrap().clean = clean;
        ask.after = after;
        h.karaoke.sing(ask).await.unwrap()
    };
    for began in [true, false] {
        h.does("sing", &left);
        let song = sing(began, None).await;
        h.sings(&song, SingPhase::Paused).await;
        h.order(&song, SING);
        let ended = h.sings(&song, SingPhase::Ended).await;
        h.is_free().await;
        let points = |state: &SingState| state.score.as_ref().unwrap().points;
        assert!(points(&ended) > 4000, "{ended:?}");

        h.does("sing", &format!("{argv}\n{OPENS}\norders"));
        let song = sing(!began, Some(ended.run_id)).await;
        assert_eq!((song.ms, points(&song)), (12_500, points(&ended)));
        h.sings(&song, SingPhase::Paused).await;
        let song = sing(!began, None).await;
        h.sings(&song, SingPhase::Paused).await;
        let told = h.lines("argv").split_off(h.lines("argv").len() - 3);
        let clean = told.iter().map(|argv| {
            let argv: Vec<String> = serde_json::from_str(argv).unwrap();
            after(&argv, "--clean") == "1"
        });
        assert_eq!(clean.collect::<Vec<_>>(), [began, began, !began]);
        h.order(&song, SingOrder::Stop);
        h.is_free().await;
    }
}

/// F7: the best mark of a song is kept once it is sung whole, and goes with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_best_mark_stays_with_its_song() {
    let h = harness();
    let (item, other) = (h.ready("a.mp3").await, h.ready("b.mp3").await);
    let sing = async |name: &str, difficulty: SingDifficulty, lines: &[&str]| {
        h.does("sing", &sings(lines));
        let mut ask = turn(item, name);
        ask.turn.as_mut().unwrap().difficulty = difficulty;
        let song = h.karaoke.sing(ask).await.unwrap();
        h.sings(&song, SingPhase::Paused).await;
        h.order(&song, SING);
        let score = h.sings(&song, SingPhase::Ended).await.score.unwrap();
        h.is_free().await;
        // The last line is told before the end, that says it all.
        let states = h.states(&song);
        let last: Vec<_> = states
            .iter()
            .map(|s| s.score.as_ref().unwrap().last)
            .collect();
        assert!(last.iter().flatten().any(|last| last.line == 1), "{last:?}");
        assert!(states
            .iter()
            .rev()
            .skip(1)
            .all(|s| !s.score.as_ref().unwrap().record));
        (score.points, score.record)
    };
    use SingDifficulty::{Easy, Hard, Normal};
    let marks = async |item: i64| {
        let songs = h.songs().await.into_iter();
        let mut songs = songs.filter(|song| song.item_id == item);
        let best = songs.next().unwrap().best.into_iter();
        best.map(|m| (m.difficulty, m.points, m.name))
            .collect::<Vec<_>>()
    };
    let (half, record) = sing("  Ana\u{202e}\n María ", Hard, &[FIRST, ENDS]).await;
    assert!(record && (4000..6000).contains(&half), "{half}");
    assert!(matches!(h.told().last(), Some(Told::Songs)));
    let ana = (Hard, half, "Ana María".to_owned());
    assert_eq!(marks(item).await, std::slice::from_ref(&ana));
    // The same is not better, and nothing is no mark.
    assert_eq!(sing("Beto", Hard, &[FIRST, ENDS]).await, (half, false));
    assert_eq!(sing("Beto", Easy, &[ENDS]).await, (0, false));
    // Each difficulty has its own.
    let long = "ñ".repeat(100);
    let all = [FIRST, SECOND, ENDS];
    assert_eq!(sing(&long, Easy, &all).await, (10_000, true));
    let easy = (Easy, 10_000, "ñ".repeat(40));
    assert_eq!(marks(item).await, [easy.clone(), ana]);
    assert_eq!(sing("Beto", Hard, &all).await, (10_000, true));
    let hard = (Hard, 10_000, "Beto".to_owned());
    assert_eq!(marks(item).await, [easy, hard]);
    assert_eq!(marks(other).await, []);
    // What goes in brackets is not sung, and it is part of a name.
    let name = "[Ana]\u{200b}\t (2) ";
    assert_eq!(sing(name, Normal, &all).await, (10_000, true));
    let normal = (Normal, 10_000, "[Ana] (2)".to_owned());
    assert_eq!(marks(item).await[1], normal);

    // Whoever starts in the middle has not sung it whole.
    let there = r#"{"type":"paused","ms":9000,"why":"asked"}"#;
    let plays = r#"{"type":"playing","ms":9000,"microphone":true}"#;
    let lines = [
        OPENS,
        "until seek",
        there,
        "until play",
        plays,
        FIRST,
        SECOND,
        ENDS,
    ];
    h.does("sing", &lines.join("\n"));
    let song = h.karaoke.sing(turn(other, "Ana")).await.unwrap();
    h.sings(&song, SingPhase::Paused).await;
    h.order(&song, SingOrder::Seek { ms: 9000 });
    h.order(&song, SING);
    let score = h.sings(&song, SingPhase::Ended).await.score.unwrap();
    assert_eq!((score.points, score.record), (10_000, false));
    assert_eq!(marks(other).await, []);
}

/// F7: a mark is of the lyrics and the notes that were sung.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn other_lyrics_start_the_marks_again() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let folder = h.folders()[0].parse().unwrap();
    let mark = SongMark {
        difficulty: SingDifficulty::Normal,
        points: 7000,
        name: "Ana".into(),
    };
    let sung = || h.env.history.song(item).unwrap().unwrap().lyrics.lines;
    let set = |folder: &JobId| {
        let history = &h.env.history;
        assert!(history
            .save_mark(item, folder, &sung(), mark.clone())
            .unwrap());
    };
    set(&folder);
    // Looking at them changes nothing.
    let lines = as_they_are(&h.karaoke.lyrics(item).await.unwrap());
    h.karaoke.save_lyrics(item, lines.clone()).await.unwrap();
    let song = h.songs().await.remove(0);
    assert_eq!((song.reviewed, song.best), (true, vec![mark.clone()]));
    let mut other = lines;
    other[1].start = Some(13_200);
    h.karaoke.save_lyrics(item, other).await.unwrap();
    assert_eq!(h.songs().await[0].best, []);

    set(&folder);
    let pasted = h.karaoke.paste_lyrics(item, "Ya no quiero volver".into());
    pasted.await.unwrap();
    assert_eq!(h.songs().await[0].best, []);

    set(&folder);
    let prep = h.pasted(item).await;
    h.until(&prep, Stage::Done).await;
    assert_eq!(h.songs().await[0].best, []);
    // Whoever was singing the one before is late.
    let late = h.env.history.save_mark(item, &folder, &sung(), mark);
    assert!(!late.unwrap());
}

/// F7: whoever sings while the lyrics change has the points of the ones they sang, which are not a
/// mark of the new ones. Nor do they go on with them after a long pause.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_points_are_of_the_lyrics_that_were_sung() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let change = async |text: &str| {
        let changed = h.karaoke.paste_lyrics(item, text.into()).await;
        changed.unwrap()
    };
    h.does("sing", &sings(&[FIRST, SECOND, "until volume", ENDS]));
    let song = h.karaoke.sing(turn(item, "Ana")).await.unwrap();
    h.sings(&song, SingPhase::Paused).await;
    h.order(&song, SING);
    h.sings(&song, SingPhase::Playing).await;
    change("Ya no quiero volver").await;
    let (music, voice) = (0.5, 0.0);
    h.order(&song, SingOrder::Volume { music, voice });
    let score = h.sings(&song, SingPhase::Ended).await.score.unwrap();
    assert_eq!((score.points, score.record), (10_000, false));
    assert_eq!(h.songs().await[0].best, []);
    h.is_free().await;

    let left = [
        FIRST,
        &position(12_500),
        r#"{"type":"paused","ms":12500,"why":"silence"}"#,
        r#"{"type":"error","kind":"silence"}"#,
    ];
    let left = sings(&left);
    let leave = async || {
        h.does("sing", &left);
        let song = h.karaoke.sing(turn(item, "Ana")).await.unwrap();
        h.sings(&song, SingPhase::Paused).await;
        h.order(&song, SING);
        let ended = h.sings(&song, SingPhase::Ended).await;
        h.is_free().await;
        (ended.run_id, ended.score.unwrap().points)
    };
    // Where it goes on from, and with which points.
    let back = async |run: JobId, ask: SingRequest| {
        std::fs::remove_file(h.root.join("bin/sing")).unwrap();
        let ask = SingRequest {
            after: Some(run),
            ..ask
        };
        let song = h.karaoke.sing(ask).await.unwrap();
        h.order(&song, SingOrder::Stop);
        h.is_free().await;
        (song.ms, song.score.map(|score| score.points))
    };
    let (run, points) = leave().await;
    assert!(points > 0);
    // Looking at them changes nothing.
    let lines = as_they_are(&h.karaoke.lyrics(item).await.unwrap());
    h.karaoke.save_lyrics(item, lines).await.unwrap();
    assert_eq!(back(run, turn(item, "Ana")).await, (12_500, Some(points)));
    let (run, _) = leave().await;
    change(LYRICS).await;
    assert_eq!(back(run, turn(item, "Ana")).await, (0, Some(0)));
    // Without points there is only the place, and that is of the music.
    let (run, _) = leave().await;
    change("Ya no quiero volver").await;
    assert_eq!(back(run, request(item, 0.8, 0.0)).await, (12_500, None));
}

/// F18: if the microphone fails in the middle, or the system takes it away, the song is in pause
/// with the points there were. It goes on with them, or without a microphone and without points.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_microphone_that_fails_puts_the_song_in_pause() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let mut records = Vec::new();
    for (why, told) in [
        ("microphone", SingPause::Microphone),
        ("permission", SingPause::Permission),
    ] {
        for microphone in [false, true] {
            let what = format!("{why}, and then {microphone}");
            let fails = json!({ "type": "paused", "ms": 12_500, "why": why }).to_string();
            let plays = json!({ "type": "playing", "ms": 12_500, "microphone": microphone });
            let plays = plays.to_string();
            let lines = [
                FIRST,
                &fails,
                "until play",
                &fails,
                "until play",
                &plays,
                SECOND,
                ENDS,
            ];
            h.does("sing", &sings(&lines));
            let song = h.karaoke.sing(turn(item, "Ana")).await.unwrap();
            h.sings(&song, SingPhase::Paused).await;
            h.order(&song, SING);
            // It fails while it sings, and again when it is asked to go on.
            for count in 1..=2 {
                let paused = h.rests(&song, 12_500, count).await;
                assert_eq!((paused.why, paused.microphone), (Some(told), false));
                let points = paused.score.unwrap().points;
                assert!((4000..6000).contains(&points), "{what}: {points}");
                let microphone = count == 1 || microphone;
                h.order(&song, SingOrder::Play { microphone });
            }
            let ended = h.sings(&song, SingPhase::Ended).await;
            assert_eq!(ended.error, None, "{what}");
            let points = ended.score.as_ref().map(|score| score.points);
            assert_eq!(points, microphone.then_some(10_000), "{what}");
            records.extend(ended.score.map(|score| score.record));
            h.is_free().await;
        }
    }
    // It was sung whole, so it is a mark. The second one is not better.
    assert_eq!(records, [true, false]);
}

/// Everything that any crate logs, at any level.
#[derive(Clone, Default)]
struct Logged(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Logged {
    fn write(&mut self, text: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(text);
        Ok(text.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl MakeWriter<'_> for Logged {
    type Writer = Self;
    fn make_writer(&self) -> Self {
        self.clone()
    }
}

/// S2: whatever happens, the logs have nothing of a voice, of who sings nor of their microphones. S4
/// of the albums: nor of the name of one, which its programs are not told either.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_of_who_sings_is_logged() {
    let logged = Logged::default();
    let layer = tracing_subscriber::fmt::layer()
        .json()
        .without_time()
        .with_writer(logged.clone());
    tracing::subscriber::set_global_default(tracing_subscriber::registry().with(layer)).unwrap();
    tracing_log::LogTracer::init().unwrap();

    let h = harness();
    let argv = h.path("argv");
    let ready = [&*format!("argv {argv}"), READY, "song 100000", DONE];
    h.does("prepare", &ready.join("\n"));
    let item = h.save("a.mp3");
    let secret = AlbumName::new("Terapia de Zoraida").unwrap();
    let album = h.env.history.create_album(&secret).unwrap().id;
    let change = AlbumItemsChange {
        item_ids: vec![item],
        add: vec![album],
        remove: vec![],
    };
    h.env.history.change_album_items(&change).unwrap();
    let run = h.pasted(item).await;
    h.until(&run, Stage::Done).await;
    assert_eq!(h.songs().await[0].albums, [album]);
    let device = json!({ "id": "usb-zoraida", "name": "El de Zoraida", "default": true });
    let found = json!({ "type": "devices", "protocol": 1, "microphones": [device], "outputs": [] });
    let found = found.to_string();
    h.does("devices", &format!("{found}\n{DONE}"));
    let found = h.karaoke.devices().await.unwrap();
    assert_eq!(found.microphones[0].name, "El de Zoraida");
    h.does(
        "devices",
        r#"{"type":"devices","protocol":"El de Zoraida"}"#,
    );
    assert!(h.karaoke.devices().await.is_err());

    // It ends well, it fails and says why with names, and it hears what cannot be.
    let voice = |ms: u64, level: f64| {
        json!({ "type": "voice", "ms": ms, "note": 57.0918, "level": level }).to_string()
    };
    let fails = json!({ "type": "error", "kind": "microphone", "detail": "El de Zoraida" });
    let (fails, strange) = (fails.to_string(), voice(10_033, 7.0918));
    let voice = voice(10_000, 0.60918);
    let microphone = Some("usb-zoraida".to_owned());
    for end in [ENDS, &fails, &strange] {
        h.does("listen", &[OPENS, &voice, end].join("\n"));
        let request = SoundCheckRequest {
            kind: SoundCheckKind::Level,
            microphone: microphone.clone(),
            clean: true,
        };
        let check = h.karaoke.check(request).await.unwrap();
        let phase = match end {
            ENDS => SoundCheckPhase::Ended,
            _ => SoundCheckPhase::Error,
        };
        h.checked(&check, phase).await;
        h.is_free().await;

        let song = sings(&[&voice, FIRST, SECOND, end]);
        h.does("sing", &format!("argv {argv}\n{song}"));
        let mut ask = turn(item, "Zoraida");
        ask.turn.as_mut().unwrap().microphone = microphone.clone();
        let song = h.karaoke.sing(ask).await.unwrap();
        h.sings(&song, SingPhase::Paused).await;
        h.order(&song, SING);
        let phase = match end {
            ENDS => SingPhase::Ended,
            _ => SingPhase::Error,
        };
        h.sings(&song, phase).await;
        h.is_free().await;
    }
    assert_eq!(h.songs().await[0].best[0].name, "Zoraida");
    let argv = h.lines("argv");
    assert_eq!(argv.len(), 4, "to prepare it and to sing it three times");
    assert!(argv.iter().all(|argv| !argv.contains("erapia")), "{argv:?}");

    let logged = String::from_utf8(logged.0.lock().unwrap().clone()).unwrap();
    for written in ["song finished", "microphone tried", "\"error\""] {
        assert!(logged.contains(written), "{written} is not in the log");
    }
    for private in ["oraida", "erapia", "7.0918", "0.60918"] {
        let line = logged.lines().find(|line| line.contains(private));
        assert_eq!(line, None, "{private}");
    }
}

/// S1: a microphone can be tried before singing, and it is closed with its trial.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_microphone_is_tried_before_singing() {
    let mut h = harness();
    let argv = h.path("argv");
    let voice = r#"{"type":"voice","note":57.12,"level":0.61}"#;
    h.does("listen", &format!("argv {argv}\n{OPENS}\n{voice}\norders"));
    let check = h.check(SoundCheckKind::Level).await;
    assert_eq!(
        (check.phase, check.level, check.delay),
        (SoundCheckPhase::Opening, 0.0, None)
    );
    assert!(h.karaoke.needs_karaoke());
    let started = Instant::now();
    while h.checks(&check).last().unwrap().level != 0.61 {
        assert!(started.elapsed() < TOO_LONG);
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let argv: Vec<String> = serde_json::from_str(&h.lines("argv")[0]).unwrap();
    let expected = [
        "listen",
        "--protocol",
        "1",
        "--microphone",
        "usb",
        "--clean",
        "1",
    ];
    assert_eq!(argv, expected);
    // It only knows how to go on and how to end.
    let order = |order| h.karaoke.order(&check.run_id, order).unwrap();
    let others = [SING, SingOrder::Pause, SingOrder::Delay { ms: 0 }];
    assert_eq!(others.map(order), [false; 3]);
    assert!(order(SingOrder::Alive));
    assert_eq!(h.orders(1).await, [json!({ "do": "alive" })]);
    assert!(order(SingOrder::Stop));
    let ended = h.checks(&check).pop().unwrap();
    assert_eq!(
        (ended.phase, ended.level, ended.error),
        (SoundCheckPhase::Ended, 0.0, None)
    );
    h.is_free().await;
    // Of what is heard there, the song knows nothing.
    assert!(h.voices().is_empty());

    // If nobody is there it ends, and everything else has its reason.
    use ErrorCode::{KaraokeFailed, MicrophoneBlocked, MicrophoneFailed, SpeakersFailed};
    let error = |kind: &str| json!({ "type": "error", "kind": kind }).to_string();
    h.does("listen", &format!("{OPENS}\n{}", error("silence")));
    let check = h.check(SoundCheckKind::Level).await;
    h.checked(&check, SoundCheckPhase::Ended).await;
    for (script, code) in [
        (error("microphone"), MicrophoneFailed),
        (error("permission"), MicrophoneBlocked),
        (error("output"), SpeakersFailed),
        (error("memory"), KaraokeFailed),
        (voice.to_owned(), KaraokeFailed),
        (format!("{OPENS}\nhang"), KaraokeFailed),
        (
            format!("{OPENS}\n{{\"type\":\"voice\",\"note\":900,\"level\":0.5}}"),
            KaraokeFailed,
        ),
        (
            format!("{OPENS}\n{{\"type\":\"voice\",\"note\":60,\"level\":7}}"),
            KaraokeFailed,
        ),
    ] {
        h.waits(limits_of(&script));
        h.does("listen", &script);
        let check = h.check(SoundCheckKind::Level).await;
        let failed = h.checked(&check, SoundCheckPhase::Error).await;
        assert_eq!(failed.error.unwrap().code, code, "{script}");
    }
    h.is_free().await;

    let odd = SoundCheckRequest {
        kind: SoundCheckKind::Level,
        microphone: Some("a\nb".into()),
        clean: true,
    };
    let odd = h.karaoke.check(odd).await.unwrap_err();
    assert_eq!(odd.code, MicrophoneFailed);
    *h.env.karaoke.lock().unwrap() = Program::Missing;
    let missing = SoundCheckRequest {
        kind: SoundCheckKind::Level,
        microphone: None,
        clean: true,
    };
    let missing = h.karaoke.check(missing).await.unwrap_err();
    assert_eq!(missing.code, ErrorCode::KaraokeMissing);
}

/// F3: who sings quietly, or far from the microphone, has points once they tried it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn who_sings_quietly_has_points_too() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let quiet = [FIRST, SECOND].map(|line| line.replace("0.6", "0.3"));
    h.does("sing", &sings(&[&quiet[0], &quiet[1], ENDS]));
    h.does(
        "listen",
        &format!("{OPENS}\n{}\norders", [quiet[1].as_str(); 2].join("\n")),
    );
    // The points, and whether any of the voices of that song was worth something.
    let sing = async |clean: bool| {
        let mut ask = turn(item, "Ana");
        ask.turn.as_mut().unwrap().clean = clean;
        let song = h.karaoke.sing(ask).await.unwrap();
        h.sings(&song, SingPhase::Paused).await;
        h.order(&song, SING);
        let points = h.sings(&song, SingPhase::Ended).await.score.unwrap().points;
        let voices = h.voices().into_iter();
        let mut its = voices.filter(|voice| voice.run_id == song.run_id);
        (points, its.any(|voice| voice.heard))
    };
    assert_eq!(sing(true).await, (0, false));
    let check = h.check(SoundCheckKind::Level).await;
    let started = Instant::now();
    while h.checks(&check).len() < 100 {
        assert!(started.elapsed() < TOO_LONG);
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let heard: Vec<_> = h.checks(&check).iter().map(|told| told.heard).collect();
    assert_eq!((heard.first(), heard.last()), (Some(&false), Some(&true)));
    assert_eq!(sing(true).await, (10_000, true));
    // They are another one with the noise, and nobody knows yet how loud.
    assert_eq!(sing(false).await, (0, false));
    assert_eq!(sing(true).await, (10_000, true));
}

/// S1: whatever is opened, what there was is closed first, and none is open where nobody sees it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn there_is_one_microphone_at_a_time() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let pid = h.root.join("pid");
    for does in ["sing", "listen"] {
        h.does(does, &format!("pid {}\n{OPENS}\norders", pid.display()));
    }
    // Only the last one that noted its pid runs.
    let only = async |count: usize| {
        let started = Instant::now();
        while h.lines("pid").len() < count {
            assert!(started.elapsed() < TOO_LONG);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        for before in h.lines("pid").iter().take(count - 1) {
            let held = std::fs::File::open(format!("{}.{before}", pid.display())).unwrap();
            held.try_lock().expect("the one before is closed");
        }
        assert!(is_running(&pid));
    };
    let song = h.karaoke.sing(turn(item, "Ana")).await.unwrap();
    h.sings(&song, SingPhase::Paused).await;
    h.order(&song, SING);
    h.sings(&song, SingPhase::Playing).await;
    only(1).await;

    let check = h.check(SoundCheckKind::Level).await;
    assert_eq!(h.states(&song).pop().unwrap().phase, SingPhase::Ended);
    h.checked(&check, SoundCheckPhase::Running).await;
    only(2).await;
    let again = h.check(SoundCheckKind::Level).await;
    let ended = h.checks(&check).pop().unwrap();
    assert_eq!(ended.phase, SoundCheckPhase::Ended);
    h.checked(&again, SoundCheckPhase::Running).await;
    only(3).await;
    let song = h.karaoke.sing(turn(item, "Ana")).await.unwrap();
    let ended = h.checks(&again).pop().unwrap();
    assert_eq!(ended.phase, SoundCheckPhase::Ended);
    h.sings(&song, SingPhase::Paused).await;
    only(4).await;

    // With the window hidden a microphone is not in pause: it is closed, and there is no other.
    let check = h.check(SoundCheckKind::Level).await;
    h.checked(&check, SoundCheckPhase::Running).await;
    h.karaoke.in_view(false);
    let ended = h.checks(&check).pop().unwrap();
    assert_eq!((ended.phase, ended.error), (SoundCheckPhase::Ended, None));
    h.stops(&pid).await;
    h.is_free().await;
    let hidden = h.check(SoundCheckKind::Delay).await;
    assert_eq!(hidden.phase, SoundCheckPhase::Ended);
    assert!(!h.karaoke.needs_karaoke());
    assert_eq!(h.lines("pid").len(), 5);

    h.karaoke.in_view(true);
    let check = h.check(SoundCheckKind::Level).await;
    h.checked(&check, SoundCheckPhase::Running).await;
    quits_with(&pid, h.karaoke.shutdown()).await;
    let request = SoundCheckRequest {
        kind: SoundCheckKind::Level,
        microphone: None,
        clean: true,
    };
    assert!(h.karaoke.check(request).await.is_err());
}

/// F10: how late a voice comes is measured, and what makes no sense is no measure.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_delay_is_measured() {
    let h = harness();
    let check = h.check(SoundCheckKind::Delay).await;
    let ended = h.checked(&check, SoundCheckPhase::Ended).await;
    assert_eq!((ended.delay, ended.progress), (Some(120), 1.0));
    let told = h.checks(&check);
    let progress: Vec<_> = told.iter().map(|check| check.progress).collect();
    assert_eq!(progress, [0.0, 0.0, 0.5, 1.0, 1.0]);
    assert!(told.iter().rev().skip(1).all(|check| check.delay.is_none()));

    use ErrorCode::{DelayUnheard, KaraokeFailed};
    let delay = |ms: i64| format!("{OPENS}\n{{\"type\":\"delay\",\"ms\":{ms}}}\n{ENDS}");
    for (script, code) in [
        (
            format!("{OPENS}\n{{\"type\":\"error\",\"kind\":\"unheard\"}}"),
            DelayUnheard,
        ),
        (delay(1001), KaraokeFailed),
        (delay(-501), KaraokeFailed),
        (delay(99_999_999_999), KaraokeFailed),
        (format!("{OPENS}\n{ENDS}"), KaraokeFailed),
    ] {
        h.does("delay", &script);
        let check = h.check(SoundCheckKind::Delay).await;
        let failed = h.checked(&check, SoundCheckPhase::Error).await;
        assert_eq!(failed.delay, None);
        assert_eq!(failed.error.unwrap().code, code, "{script}");
    }
    h.is_free().await;
}

/// S2 and S6: what the program says of the devices has a limit, and no error has their names.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_devices_are_found_without_opening_them() {
    let mut h = harness();
    let found = h.karaoke.devices().await.unwrap();
    let (microphone, output) = (&found.microphones[0], &found.outputs[0]);
    assert_eq!(
        (
            microphone.id.as_str(),
            microphone.name.as_str(),
            microphone.default
        ),
        ("usb", "Micrófono (USB)", true)
    );
    assert_eq!((output.id.as_str(), output.default), ("hdmi", false));
    let one = json!({ "id": "a", "name": "El de Ana", "default": false });
    let list = |protocol: u32, how_many: usize| {
        let many = vec![one.clone(); how_many];
        json!({ "type": "devices", "protocol": protocol, "microphones": many, "outputs": [] })
            .to_string()
    };
    h.does("devices", &format!("{}\n{DONE}", list(1, 200)));
    assert_eq!(h.karaoke.devices().await.unwrap().microphones.len(), 64);
    for script in [
        format!("{}\n{DONE}", list(2, 1)),
        list(1, 1).replace("false", "\"El de Ana\""),
        format!("{}\nexit 3", list(1, 1)),
        "hang".into(),
        list(1, 1000),
        DONE.into(),
    ] {
        h.waits(limits_of(&script));
        h.does("devices", &script);
        let started = Instant::now();
        let error = h.karaoke.devices().await.err().expect("it misbehaves");
        assert_eq!(error.code, ErrorCode::KaraokeFailed);
        assert!(!error.detail.contains("Ana"), "{}", error.detail);
        assert!(started.elapsed() < TOO_LONG);
    }
    assert!(!h.karaoke.needs_karaoke());
    *h.env.karaoke.lock().unwrap() = Program::Missing;
    let missing = h.karaoke.devices().await.err().expect("it is missing");
    assert_eq!(missing.code, ErrorCode::KaraokeMissing);
}

/// What is drawn is what is asked for.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_notes_of_a_song_are_drawn() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let notes = h.karaoke.notes(item).await.unwrap();
    let notes: Vec<_> = notes
        .iter()
        .map(|n| (n.start, n.end, n.pitch.map(|pitch| (pitch * 10.0).round())))
        .collect();
    assert_eq!(
        notes,
        [(10_000, 11_900, Some(571.0)), (13_000, 15_000, Some(600.0))]
    );
    assert!(h.karaoke.notes(item + 1).await.is_err());
    let sheet = h.root.join("karaoke").join(&h.folders()[0]);
    let sheet = sheet.join("song.json");
    let whole = std::fs::read_to_string(&sheet).unwrap();
    std::fs::write(&sheet, whole.replace("[10000,", "[-5,")).unwrap();
    let damaged = h.karaoke.notes(item).await.unwrap_err();
    assert_eq!(damaged.code, ErrorCode::SongDamaged);
    let damaged = h.karaoke.sing(turn(item, "Ana")).await.unwrap_err();
    assert_eq!(damaged.code, ErrorCode::SongDamaged);
}

/// A stage that cannot move is no reason to stop singing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_pulse_of_a_song_is_only_for_the_stage() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let pulse = h.karaoke.pulse(item).await.unwrap();
    assert_eq!((pulse.beats, pulse.loudness), (None, vec![0.0, 0.31]));
    assert!(h.karaoke.pulse(item + 1).await.is_err());
    let sheet = h.root.join("karaoke").join(&h.folders()[0]);
    let sheet = sheet.join("song.json");
    let whole = std::fs::read_to_string(&sheet).unwrap();
    let broken = whole.replace(r#""beats":null"#, r#""beats":[9,1]"#);
    assert_ne!(broken, whole);
    std::fs::write(&sheet, broken).unwrap();
    let damaged = h.karaoke.pulse(item).await.unwrap_err();
    assert_eq!(damaged.code, ErrorCode::SongDamaged);
    h.karaoke.sing(turn(item, "Ana")).await.unwrap();
}

/// S6: a program that says anything else, or nothing, ends the song with a reason.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_program_that_misbehaves_ends_the_song() {
    use ErrorCode::{KaraokeFailed, SongDamaged};
    let mut h = harness();
    let item = h.ready("a.mp3").await;
    let ready = r#"{"type":"ready","protocol":1}"#;
    let playing = r#"{"type":"playing","ms":0}"#;
    let heard = |voice: &str| {
        let voice = format!("{{\"type\":\"voice\",{voice}}}");
        [ready, "until play", PLAYS, &voice].join("\n")
    };
    let cases = [
        ("hang".into(), KaraokeFailed),
        ("exit 3".into(), KaraokeFailed),
        ("not JSON".into(), KaraokeFailed),
        (r#"{"type":"ready","protocol":2}"#.into(), KaraokeFailed),
        (playing.into(), KaraokeFailed),
        (format!("{ready}\n{ready}"), KaraokeFailed),
        (
            r#"{"type":"error","kind":"song","detail":"x"}"#.into(),
            SongDamaged,
        ),
        (r#"{"type":"error","kind":"silence"}"#.into(), KaraokeFailed),
        (
            format!("{ready}\n{{\"type\":\"error\",\"kind\":\"memory\"}}"),
            KaraokeFailed,
        ),
        // What it hears is of no voice, or of no place of the song.
        (heard(r#""ms":0,"note":900,"level":0.5"#), KaraokeFailed),
        (heard(r#""ms":0,"note":-1,"level":0.5"#), KaraokeFailed),
        (heard(r#""ms":0,"note":60,"level":2"#), KaraokeFailed),
        (heard(r#""ms":0,"note":60,"level":1e999"#), KaraokeFailed),
        (heard(r#""ms":0,"note":60"#), KaraokeFailed),
        (heard(r#""ms":900000,"note":60,"level":0.5"#), KaraokeFailed),
        (
            r#"{"type":"error","kind":"microphone"}"#.into(),
            ErrorCode::MicrophoneFailed,
        ),
        // It neither plays when it is asked nor goes on once it does.
        (format!("{ready}\nhang"), KaraokeFailed),
        (
            format!("{ready}\nuntil play\n{playing}\nhang"),
            KaraokeFailed,
        ),
        (
            format!(
                "{ready}\n{{\"type\":\"playing\",\"ms\":\"{}\"}}",
                "a".repeat(100_000)
            ),
            KaraokeFailed,
        ),
        // It leaves, and nobody asked it to.
        (
            sings(&[FIRST, SECOND, r#"{"type":"done","ended":false}"#]),
            KaraokeFailed,
        ),
        (sings(&[FIRST, SECOND, DONE]), KaraokeFailed),
    ];
    for (script, code) in cases {
        let pid = h.root.join("pid");
        h.waits(limits_of(&script));
        h.does("sing", &format!("pid {}\n{script}", pid.display()));
        let song = h.karaoke.sing(turn(item, "Ana")).await.unwrap();
        // It waits for the song to be open, or is lost with it.
        h.order(&song, SING);
        let failed = h.sings(&song, SingPhase::Error).await;
        let error = failed.error.expect("why");
        let shown: String = script.chars().take(80).collect();
        assert_eq!(error.code, code, "{shown}: {}", error.detail);
        assert!(error.detail.len() < 1000, "{shown}");
        h.stops(&pid).await;
        std::fs::remove_file(pid).unwrap();
    }
    assert_eq!(h.folders().len(), 1);
    assert_eq!(h.songs().await[0].best, [], "no song was sung whole");
    h.is_free().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn there_is_one_song_at_a_time() {
    let h = harness();
    let (one, other) = (h.ready("a.mp3").await, h.ready("b.mp3").await);
    let pid = h.root.join("pid");
    let ready = r#"{"type":"ready","protocol":1}"#;
    h.does("sing", &format!("pid {}\n{ready}\norders", pid.display()));
    let first = h.sing(one).await;
    h.sings(&first, SingPhase::Paused).await;
    let first_pid = h.process().await;
    let second = h.sing(other).await;
    assert_eq!(h.states(&first).pop().unwrap().phase, SingPhase::Ended);
    // Its program does not begin before the other one is closed.
    h.sings(&second, SingPhase::Paused).await;
    let pids = h.lines("pid");
    assert_eq!(pids.len(), 2);
    let held = std::fs::File::open(format!("{}.{}", first_pid.display(), pids[0])).unwrap();
    held.try_lock().expect("the first one is closed");
    drop(held);

    quits_with(&pid, h.karaoke.shutdown()).await;
    assert_eq!(h.states(&second).pop().unwrap().phase, SingPhase::Ended);
    assert!(h.karaoke.sing(request(one, 1.0, 0.0)).await.is_err());
    let request = KaraokePrepRequest {
        item_id: one,
        lyrics: From::Draft,
    };
    assert!(h.karaoke.prepare(request).await.is_err());
}

/// What was prepared and is not whole any more can only be prepared again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_damaged_song_is_not_sung() {
    let h = harness();
    let item = h.ready("a.mp3").await;
    let folder = h.root.join("karaoke").join(&h.folders()[0]);
    let sheet = std::fs::read_to_string(folder.join("song.json")).unwrap();
    let damage: [(&str, &str); 4] = [
        ("song.json", "{"),
        (
            "song.json",
            &sheet.replace("\"version\":1", "\"version\":2"),
        ),
        ("song.json", &sheet),
        ("voice.opus", ""),
    ];
    for (n, (file, text)) in damage.iter().enumerate() {
        std::fs::write(folder.join(file), text).unwrap();
        let sing = h.karaoke.sing(request(item, 1.0, 0.0)).await;
        if n == 2 {
            h.order(&sing.unwrap(), SingOrder::Stop);
        } else {
            assert_eq!(
                sing.unwrap_err().code,
                ErrorCode::SongDamaged,
                "{file}: {text}"
            );
        }
    }
    std::fs::write(folder.join("heard.json"), "[]").unwrap();
    let lines = as_they_are(&h.karaoke.lyrics(item).await.unwrap());
    let saved = h.karaoke.save_lyrics(item, lines).await.unwrap_err();
    assert_eq!(saved.code, ErrorCode::SongDamaged);
}

/// The whole path with the real programs: a song is prepared with lyrics that somebody pastes, and
/// sung for some seconds. Without network, and nothing is heard: both volumes are zero. Run with
/// `YMD_TEST_KARAOKE`, `YMD_TEST_SEPARATOR` and `YMD_TEST_TRANSCRIBER` (the programs),
/// `YMD_TEST_FAST` and `YMD_TEST_MODEL` (the models of the last two), `YMD_TEST_FFMPEG` (the
/// folder it is in), `YMD_TEST_MEDIA` (a song) and `YMD_TEST_LYRICS` (a file with its lyrics).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs YMD_TEST_KARAOKE and the programs of the other add-ons"]
async fn the_real_programs_prepare_and_sing() {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let (Some(program), Some(ffmpeg), Some(media), Some(lyrics)) = (
        var("YMD_TEST_KARAOKE"),
        var("YMD_TEST_FFMPEG"),
        var("YMD_TEST_MEDIA"),
        var("YMD_TEST_LYRICS"),
    ) else {
        return;
    };
    let h = harness_with(ffmpeg, Patience::default(), NOBODY.into());
    *h.env.karaoke.lock().unwrap() = Program::Ready(program);
    *h.env.separator.lock().unwrap() = Separator::Ready(separator::Engine {
        exe: var("YMD_TEST_SEPARATOR").expect("the separator"),
        fast: var("YMD_TEST_FAST").expect("its model"),
        best: None,
    });
    *h.env.transcriber.lock().unwrap() = Transcriber::Ready(transcriber::Engine {
        exe: var("YMD_TEST_TRANSCRIBER").expect("the transcriber"),
        model: var("YMD_TEST_MODEL").expect("its model"),
    });
    let name = format!("Canción.{}", media.extension().unwrap().to_string_lossy());
    let item = h.save(&name);
    std::fs::copy(&media, h.root.join("Música").join(&name)).unwrap();

    let started = Instant::now();
    let text = std::fs::read_to_string(lyrics).unwrap();
    let prep = h.prepare(item, paste(&text)).await;
    let mut stage = None;
    let ended = loop {
        let last = h.told_of(&prep).pop().unwrap();
        if stage != Some(last.stage) {
            println!(
                "{:>6.1} s {:?}",
                started.elapsed().as_secs_f64(),
                last.stage
            );
            stage = Some(last.stage);
        }
        if matches!(last.stage, Stage::Done | Stage::Error) {
            break last;
        }
        assert!(started.elapsed() < Duration::from_secs(600), "{last:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(ended.stage, Stage::Done, "{:?}", ended.error);
    let folder = h.root.join("karaoke").join(&h.folders()[0]);
    for file in names(&folder) {
        let bytes = std::fs::metadata(folder.join(&file)).unwrap().len();
        println!("{bytes:>9} {file}");
    }
    let lyrics = h.karaoke.lyrics(item).await.unwrap();
    println!("{:?}", lyrics.marks);
    for line in &lyrics.lines {
        let sure = if line.sure { ' ' } else { '?' };
        let words: Vec<_> = line.words.iter().map(|w| w.text.as_str()).collect();
        println!("{:>7} {sure} {}", line.start, words.join(" "));
    }

    let song = h.karaoke.sing(request(item, 0.0, 0.0)).await.unwrap();
    h.sings(&song, SingPhase::Paused).await;
    h.order(&song, SingOrder::Seek { ms: 30_000 });
    h.order(&song, PLAY);
    for _ in 0..5 {
        tokio::time::sleep(Duration::from_millis(800)).await;
        h.order(&song, SingOrder::Alive);
    }
    let heard = h.sings(&song, SingPhase::Playing).await.ms;
    assert!((33_000..35_000).contains(&heard), "{heard}");
    h.order(&song, SingOrder::Pause);
    h.sings(&song, SingPhase::Paused).await;
    h.order(&song, SingOrder::Stop);
    h.is_free().await;
    h.is_idle().await;
}

/// The real program sings with a file in the place of the microphone, and nothing sounds. Run with
/// `YMD_TEST_KARAOKE` (the program), `YMD_TEST_SONG` (the folder of a song that it prepared) and
/// `YMD_TEST_VOICE` (the voice of that song, as it takes them to prepare it), and with
/// `YMD_TEST_LYRICS_JSON` (its lines, as in the fixture of the points).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs YMD_TEST_KARAOKE and a song that it prepared"]
async fn the_real_program_listens_and_gives_points() {
    let Some(voice) = path_of("YMD_TEST_VOICE") else {
        return;
    };
    let Some((h, item)) = real_song(voice) else {
        return;
    };
    let (score, ..) = real_turn(&h, item, None).await;
    assert!(score.points >= 9500 && score.record, "{score:?}");
    assert_eq!(h.songs().await[0].best[0].points, score.points);
}

/// Who sings in the key that sounds has the points, and who goes on in the one before does not. Run
/// with the same as the test before, and with `YMD_TEST_VOICE_HIGHER`: that voice, three semitones
/// higher.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs YMD_TEST_KARAOKE and a song that it prepared"]
async fn the_real_program_sings_in_another_key() {
    let voices = (path_of("YMD_TEST_VOICE"), path_of("YMD_TEST_VOICE_HIGHER"));
    let (Some(usual), Some(higher)) = voices else {
        return;
    };
    let songs = [higher, usual.clone(), usual].map(real_song);
    let [Some((with, a)), Some((without, b)), Some((half, c))] = songs else {
        return;
    };
    let key = SongKey::try_from(3).unwrap();
    for (h, item) in [(&with, a), (&without, b)] {
        h.karaoke.set_key(item, key).await.unwrap();
    }
    let ((with, _), (without, _), (half, places)) = tokio::join!(
        real_turn(&with, a, None),
        real_turn(&without, b, None),
        real_turn(&half, c, Some((9500, key))),
    );
    assert!(with.points >= 9500, "{with:?}");
    assert!(without.points < 500, "{without:?}");
    assert!((4000..6000).contains(&half.points), "{half:?}");
    // It went on where it was.
    let steps = places.windows(2).map(|two| two[1] - two[0]);
    assert!(
        steps.clone().all(|step| (-100..1000).contains(&step)),
        "{places:?}"
    );
}

fn path_of(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

/// The song that the real program prepared, with a file in the place of the microphone and no sound.
fn real_song(voice: PathBuf) -> Option<(Harness, i64)> {
    let program = path_of("YMD_TEST_KARAOKE")?;
    let (song, lines) = (path_of("YMD_TEST_SONG")?, path_of("YMD_TEST_LYRICS_JSON")?);
    let h = harness_with(shared(), Patience::default(), NOBODY.into());
    *h.env.karaoke.lock().unwrap() = Program::Ready(program);
    let mut pretend = [
        OsString::from("--output"),
        "silent".into(),
        "--microphone-file".into(),
    ]
    .to_vec();
    pretend.push(voice.into());
    *h.env.pretend.lock().unwrap() = pretend;

    let item = h.save("Martinillo.mp3");
    let folder = JobId::new_v4();
    let place = h.root.join("karaoke").join(folder.to_string());
    std::fs::create_dir_all(&place).unwrap();
    for file in ["song.json", "voice.opus", "instrumental.opus"] {
        std::fs::copy(song.join(file), place.join(file)).unwrap();
    }
    let sheet = std::fs::read_to_string(place.join("song.json")).unwrap();
    let ms = serde_json::from_str::<Value>(&sheet).unwrap()["ms"]
        .as_u64()
        .unwrap();
    let lines: Value = serde_json::from_str(&std::fs::read_to_string(lines).unwrap()).unwrap();
    let lines: Vec<Vec<(u64, u64, String)>> =
        serde_json::from_value(lines["lines"].clone()).unwrap();
    let lines = lines.iter().map(|words| LyricLine {
        start: words[0].0,
        end: words[words.len() - 1].1,
        words: words
            .iter()
            .map(|(start, end, text)| LyricWord {
                text: text.clone(),
                start: *start,
                end: *end,
            })
            .collect(),
        sure: true,
    });
    let song = Song {
        folder,
        ms,
        has_voice: true,
        lyrics: Lyrics {
            source: LyricsSource::Pasted,
            marks: LyricsMarks::Words,
            reviewed: true,
            lines: lines.collect(),
        },
    };
    assert!(h.env.history.save_song(item, &song).unwrap());
    Some((h, item))
}

/// Sings it to the end, in another key from a place on if it is asked. What it says is the points and
/// every place that the song said.
async fn real_turn(
    h: &Harness,
    item: i64,
    mut change: Option<(i64, SongKey)>,
) -> (SingScore, Vec<i64>) {
    let mut ask = turn(item, "Ana");
    // With a file, no microphone is opened, and it cannot be told which.
    ask.turn.as_mut().unwrap().microphone = None;
    let song = h.karaoke.sing(ask).await.unwrap();
    h.sings(&song, SingPhase::Paused).await;
    let started = Instant::now();
    h.order(&song, SING);
    let ended = loop {
        let last = h.states(&song).pop().unwrap();
        if matches!(last.phase, SingPhase::Ended | SingPhase::Error) {
            break last;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "{last:?}");
        if let Some((_, key)) = change.take_if(|(ms, _)| i64::try_from(last.ms).unwrap() >= *ms) {
            h.karaoke.set_key(item, key).await.unwrap();
        }
        h.order(&song, SingOrder::Alive);
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    let told: Vec<_> = h.states(&song);
    let lines: Vec<_> = told.iter().filter_map(|s| s.score.as_ref()?.last).collect();
    let score = ended.score.expect("the points");
    println!(
        "{:.1} s, {} voices, {score:?}",
        started.elapsed().as_secs_f64(),
        h.voices().len()
    );
    println!(
        "{:?}",
        lines
            .iter()
            .map(|l| (l.line, l.verdict))
            .collect::<std::collections::BTreeMap<_, _>>()
    );
    assert_eq!((ended.phase, ended.error), (SingPhase::Ended, None));
    h.is_free().await;
    let playing = told.iter().filter(|s| s.phase == SingPhase::Playing);
    let places = playing.map(|s| i64::try_from(s.ms).unwrap()).collect();
    (score, places)
}
