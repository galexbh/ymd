//! `Separations` end to end against a fake `ffprobe`, `ffmpeg` and separator (all of them
//! `fake-ytdlp`, see `tests/support/fake_ytdlp.rs`). The song of each test is a text file that
//! starts with its duration and goes on with what the separator will do with it.
#![cfg(feature = "test-support")]

use pretty_assertions::assert_eq;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use ymd_core::addon::program::Limits;
use ymd_core::deps::separator::{self, Engine, Separator};
use ymd_core::deps::Tools;
use ymd_core::history::History;
use ymd_core::model::{
    BestQuality, ErrorCode, HistoryQuery, Job, JobStage, MediaKind, SeparateRequest, SeparationJob,
    SeparationOutput as Output, SeparationQuality as Quality, SeparationStage as Stage,
};
use ymd_core::paths::exe_name;
use ymd_core::separate::{file_of, media, SeparateEnv, Separations};
use ymd_core::ytdlp::progress::SavedFile;
use Output::{Instrumental, Karaoke, Vocals};

#[path = "support/fake.rs"]
mod fake;

#[path = "support/limits.rs"]
mod limits;
use limits::{limits_of, quits_with, CALM, TOO_LONG};

#[path = "support/closed.rs"]
mod closed;
use closed::Closed;

#[path = "support/running.rs"]
mod running;
use running::is_running;

struct FakeEnv {
    root: PathBuf,
    separator: Mutex<Separator>,
    history: History,
    events: Mutex<Vec<SeparationJob>>,
    /// Entries leave the catalog as soon as they are queued.
    leaving: AtomicBool,
}

impl SeparateEnv for FakeEnv {
    fn tools(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Tools> + Send + '_>> {
        Box::pin(async {
            Tools {
                ffmpeg_dir: Some(self.root.join("bin")),
                ..Tools::default()
            }
        })
    }
    fn separator(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Separator> + Send + '_>> {
        Box::pin(async { self.separator.lock().unwrap().clone() })
    }
    fn english(&self) -> bool {
        false
    }
    fn tmp_dir(&self) -> PathBuf {
        self.root.join("tmp")
    }
    fn history(&self) -> &History {
        &self.history
    }
    fn emit(&self, job: &SeparationJob) {
        if job.stage == Stage::Queued && self.leaving.load(Ordering::SeqCst) {
            self.history.delete(job.item_id).unwrap();
        }
        self.events.lock().unwrap().push(job.clone());
    }
}

struct Harness {
    root: PathBuf,
    env: Arc<FakeEnv>,
    turn: Arc<Semaphore>,
    separations: Arc<Separations>,
    /// The last one: while the database is open, Windows does not delete it.
    _dir: tempfile::TempDir,
}

const READY: &str = r#"{"type":"ready","protocol":1,"total":100}"#;

/// What the separator does when all goes well.
fn well() -> String {
    let half = r#"{"type":"progress","done":50,"total":100}"#;
    let all = r#"{"type":"progress","done":100,"total":100}"#;
    [READY, half, all, "tracks", r#"{"type":"done"}"#].join("\n")
}

fn harness() -> Harness {
    harness_with(CALM)
}

fn harness_with(limits: Limits) -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    for name in ["tmp", "Música", "bin"] {
        std::fs::create_dir(root.join(name)).unwrap();
    }
    for name in ["ffprobe", "ffmpeg", "ymd-separate"] {
        fake::put(&root.join("bin").join(exe_name(name)));
    }
    let env = Arc::new(FakeEnv {
        separator: Mutex::new(Separator::Ready(Engine {
            exe: root.join("bin").join(exe_name("ymd-separate")),
            fast: "pequeño.onnx".into(),
            best: None,
        })),
        history: History::open(&root.join("history.sqlite3")).unwrap(),
        root: root.clone(),
        events: Mutex::default(),
        leaving: AtomicBool::default(),
    });
    let turn = Arc::new(Semaphore::new(1));
    Harness {
        _dir: dir,
        root,
        separations: Separations::with_limits(env.clone(), Arc::clone(&turn), limits),
        turn,
        env,
    }
}

impl Harness {
    fn song(&self, name: &str) -> PathBuf {
        self.root.join("Música").join(name)
    }

    /// Puts a file of 100 s in the catalog; `script` is what the separator does with it.
    fn save(&self, name: &str, script: &str) -> i64 {
        let path = self.song(name);
        std::fs::write(&path, format!("100.02 s\n{script}")).unwrap();
        let kind = if name.ends_with(".mp4") || name.ends_with(".mkv") {
            MediaKind::Video
        } else {
            MediaKind::Audio
        };
        let job: Job = serde_json::from_value(json!({
            "id": uuid::Uuid::new_v4(), "seq": 1, "url": "https://example.com/a", "title": "Una",
            "thumbnail": null, "presetId": "mp4-1080", "kind": kind, "stage": JobStage::Done,
            "progress": 1.0, "downloadedBytes": null, "totalBytes": null, "speed": null,
            "eta": null, "outputDir": self.root, "filepath": path, "error": null,
            "playlistIndex": null, "playlistCount": null, "createdAt": "2026-12-27T10:00:00Z",
            "finishedAt": null,
        }))
        .unwrap();
        let file = SavedFile {
            path: path.to_string_lossy().into_owned(),
            site: None,
            video_id: Some(name.into()),
            title: None,
            url: None,
            thumbnail: None,
        };
        let settings = ymd_core::settings::defaults(&self.root, &self.root);
        let preset = &settings.presets[0];
        self.env.history.record(&job, preset, &file).unwrap();
        let all = HistoryQuery {
            search: None,
            kind: None,
            album: None,
            limit: 100,
            offset: 0,
        };
        let mut items = self.env.history.query(&all).unwrap().items.into_iter();
        let item = items.find(|i| i.filepath == file.path);
        item.expect("just recorded").id
    }

    async fn start(&self, item_id: i64, outputs: &[Output]) -> SeparationJob {
        self.start_with(item_id, outputs, Quality::Fast).await
    }

    async fn start_with(
        &self,
        item_id: i64,
        outputs: &[Output],
        quality: Quality,
    ) -> SeparationJob {
        let req = SeparateRequest {
            item_id,
            outputs: outputs.to_vec(),
            quality,
        };
        self.separations.start(req).await.unwrap()
    }

    /// Others with a graphics card that never answers, and that would wait a minute for it.
    fn stuck(&self) -> Arc<Separations> {
        if let Separator::Ready(engine) = &mut *self.env.separator.lock().unwrap() {
            engine.best = Some("grande.gguf".into());
        }
        let script = format!("pid {}\nhang", self.root.join("pid").display());
        std::fs::write(self.root.join("bin/probe"), script).unwrap();
        Separations::with_limits(self.env.clone(), Arc::clone(&self.turn), CALM)
    }

    fn events_of(&self, job: &SeparationJob) -> Vec<SeparationJob> {
        let events = self.env.events.lock().unwrap();
        let mine = events.iter().filter(|e| e.run_id == job.run_id);
        mine.cloned().collect()
    }

    /// Waits until the run gets to one of its ends, or to `stage`.
    async fn until(&self, job: &SeparationJob, stage: Stage) -> SeparationJob {
        let started = Instant::now();
        loop {
            let last = self.events_of(job).pop().expect("start announces the run");
            let ended = matches!(
                last.stage,
                Stage::Done | Stage::Error | Stage::Canceled | Stage::Conflict
            );
            if last.stage == stage {
                return last;
            }
            assert!(!ended, "it ended before {stage:?}: {last:?}");
            assert!(started.elapsed() < TOO_LONG, "{last:?}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    async fn error(&self, job: &SeparationJob) -> (ErrorCode, String) {
        let failed = self.until(job, Stage::Error).await;
        let error = failed.error.expect("a reason");
        (error.code, error.detail)
    }

    fn names(&self) -> Vec<String> {
        names(&self.root.join("Música"))
    }

    /// The argv a file was made with.
    fn made_with(&self, name: &str) -> Vec<String> {
        serde_json::from_str(&std::fs::read_to_string(self.song(name)).unwrap()).unwrap()
    }

    /// Nothing is left behind, and the next one can work.
    async fn is_idle(&self) {
        let turn = tokio::time::timeout(TOO_LONG, self.turn.acquire()).await;
        drop(turn.expect("somebody kept the turn").unwrap());
        assert_eq!(names(&self.root.join("tmp")), [""; 0]);
    }

    /// Where the separator notes its pid, once it has.
    async fn process(&self) -> PathBuf {
        let (file, started) = (self.root.join("pid"), Instant::now());
        while !std::fs::read_to_string(&file).is_ok_and(|pid| pid.ends_with('\n')) {
            let events = self.env.events.lock().unwrap().clone();
            assert!(started.elapsed() < TOO_LONG, "{events:?}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        file
    }
}

fn names(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).unwrap();
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// What goes after `option` in an argv.
fn after<'a>(argv: &'a [String], option: &str) -> Vec<&'a str> {
    let pairs = argv.windows(2).filter(|pair| pair[0] == option);
    pairs.map(|pair| pair[1].as_str()).collect()
}

#[tokio::test]
async fn a_song_gets_its_two_tracks_next_to_it() {
    let h = harness();
    let item = h.save(
        "Canción – 1.mp3",
        &format!("argv {}\n{}", h.root.join("argv").display(), well()),
    );
    let original = || {
        let song = h.song("Canción – 1.mp3");
        let modified = std::fs::metadata(&song).unwrap().modified().unwrap();
        (std::fs::read(song).unwrap(), modified)
    };
    let before = original();
    let job = h.start(item, &[Vocals, Instrumental, Vocals]).await;
    assert_eq!(job.outputs, [Instrumental, Vocals]);
    h.until(&job, Stage::Done).await;
    assert_eq!(original(), before);

    let events = h.events_of(&job);
    let mut stages: Vec<_> = events.iter().map(|e| e.stage).collect();
    stages.dedup();
    assert_eq!(
        stages,
        [
            Stage::Queued,
            Stage::Audio,
            Stage::Separating,
            Stage::Saving,
            Stage::Done
        ]
    );
    let progress: Vec<_> = events.iter().filter_map(|e| e.progress).collect();
    assert_eq!(progress, [0.0, 0.5, 1.0]);
    assert!(h.separations.list().is_empty(), "it leaves the list");

    let (music, voice) = ("Canción – 1 (instrumental).mp3", "Canción – 1 (voz).mp3");
    assert_eq!(h.names(), [music, voice, "Canción – 1.mp3"]);
    let argv = h.made_with(voice);
    assert!(after(&argv, "-i")[0].ends_with("voice.pcm"));
    assert!(h
        .made_with(music)
        .iter()
        .any(|a| a.ends_with("instrumental.pcm")));
    // The cover and the tags are those of the song.
    assert_eq!(after(&argv, "-map"), ["0:a:0", "1:1"]);
    assert_eq!(after(&argv, "-map_metadata"), ["1"]);
    assert_eq!(after(&argv, "-metadata"), ["title=Una canción (voz)"]);
    assert_eq!(after(&argv, "-f"), ["s16le", "mp3"]);

    let said = std::fs::read_to_string(h.root.join("argv")).unwrap();
    let argv: Vec<String> = serde_json::from_str(&said).unwrap();
    assert_eq!(argv[..4], ["--protocol", "1", "--backend", "auto"]);
    assert_eq!(after(&argv, "--model"), ["pequeño.onnx"]);
    h.is_idle().await;

    // And the catalog finds them.
    let options = h.separations.options(item).await.unwrap();
    assert_eq!(options.made, [Instrumental, Vocals]);
    let file = file_of(&h.env.history, item, Vocals).unwrap();
    assert_eq!(file, Some(h.song(voice)));
    assert_eq!(file_of(&h.env.history, item, Karaoke).unwrap(), None);
}

#[tokio::test]
async fn a_video_keeps_its_image_in_the_karaoke() {
    let h = harness();
    let item = h.save("Vídeo.mp4", &well());
    let job = h.start(item, &[Vocals, Karaoke]).await;
    h.until(&job, Stage::Done).await;
    let (karaoke, voice) = ("Vídeo (karaoke).mp4", "Vídeo (voz).m4a");
    assert_eq!(h.names(), [karaoke, voice, "Vídeo.mp4"]);
    let argv = h.made_with(karaoke);
    assert!(after(&argv, "-i")[0].ends_with("Vídeo.mp4"));
    assert!(after(&argv, "-i")[1].ends_with("instrumental.pcm"));
    assert_eq!(after(&argv, "-map"), ["0:v", "1:a:0", "0:s?", "0:t?"]);
    assert_eq!(after(&argv, "-c"), ["copy"]);
    h.is_idle().await;

    // A song has no image.
    let song = h.save("Tema.mp3", &well());
    let req = SeparateRequest {
        item_id: song,
        outputs: vec![Karaoke],
        quality: Quality::Fast,
    };
    assert!(h.separations.start(req).await.is_err());
}

/// The question comes before the minutes of work, and only once.
#[tokio::test]
async fn files_in_the_way_are_asked_about_first() {
    let h = harness();
    let item = h.save("a.mp3", &well());
    let mine = h.song("a (voz).mp3");
    std::fs::write(&mine, "mío").unwrap();
    let held = h.turn.acquire().await.unwrap();

    let job = h.start(item, &[Instrumental, Vocals]).await;
    let asked = h.until(&job, Stage::Conflict).await;
    assert_eq!(asked.conflicts, ["a (voz).mp3"]);
    h.separations.resolve(&job.run_id, false).await.unwrap();
    h.until(&job, Stage::Canceled).await;
    assert_eq!(h.names(), ["a (voz).mp3", "a.mp3"]);
    assert_eq!(std::fs::read_to_string(&mine).unwrap(), "mío");

    let job = h.start(item, &[Instrumental, Vocals]).await;
    h.until(&job, Stage::Conflict).await;
    // Asking again is the same run.
    assert_eq!(h.start(item, &[Vocals]).await.run_id, job.run_id);
    h.separations.resolve(&job.run_id, true).await.unwrap();
    assert_eq!(h.until(&job, Stage::Queued).await.conflicts, [""; 0]);
    drop(held);
    h.until(&job, Stage::Done).await;
    assert_eq!(h.names(), ["a (instrumental).mp3", "a (voz).mp3", "a.mp3"]);
    assert_ne!(std::fs::read_to_string(&mine).unwrap(), "mío");
    assert!(h.separations.resolve(&job.run_id, true).await.is_err());
    h.is_idle().await;
}

/// The yes was for one file: another one that comes later has its own question.
#[tokio::test]
async fn a_yes_is_only_for_the_files_it_named() {
    let h = harness();
    let go = h.root.join("go");
    let item = h.save("a.mp3", &format!("wait {}\n{}", go.display(), well()));
    let voice = h.song("a (voz).mp3");
    std::fs::write(&voice, "mío").unwrap();
    let job = h.start(item, &[Instrumental, Vocals]).await;
    let asked = h.until(&job, Stage::Conflict).await;
    assert_eq!(asked.conflicts, ["a (voz).mp3"]);
    h.separations.resolve(&job.run_id, true).await.unwrap();

    h.until(&job, Stage::Separating).await;
    let music = h.song("a (instrumental).mp3");
    std::fs::write(&music, "también mío").unwrap();
    std::fs::write(go, "").unwrap();
    let asked = h.until(&job, Stage::Conflict).await;
    assert_eq!(asked.conflicts, ["a (instrumental).mp3", "a (voz).mp3"]);
    assert_eq!(std::fs::read_to_string(&music).unwrap(), "también mío");
    assert_eq!(std::fs::read_to_string(&voice).unwrap(), "mío");

    h.separations.resolve(&job.run_id, true).await.unwrap();
    h.until(&job, Stage::Done).await;
    assert_ne!(std::fs::read_to_string(&music).unwrap(), "también mío");
    assert_ne!(std::fs::read_to_string(&voice).unwrap(), "mío");
    assert_eq!(h.names(), ["a (instrumental).mp3", "a (voz).mp3", "a.mp3"]);
    h.is_idle().await;
}

/// What took minutes to make waits for the answer.
#[tokio::test]
async fn a_file_that_appears_meanwhile_is_asked_about_at_the_end() {
    for replace in [true, false] {
        let h = harness();
        let go = h.root.join("go");
        let item = h.save("a.mp3", &format!("wait {}\n{}", go.display(), well()));
        let job = h.start(item, &[Vocals]).await;
        h.until(&job, Stage::Separating).await;
        let mine = h.song("a (voz).mp3");
        std::fs::write(&mine, "mío").unwrap();
        std::fs::write(go, "").unwrap();
        let asked = h.until(&job, Stage::Conflict).await;
        assert_eq!(asked.conflicts, ["a (voz).mp3"]);
        // It doesn't keep the turn, and the sweep of `tmp/` has to leave its folder alone.
        drop(h.turn.acquire().await.unwrap());
        let folder = job.run_id.to_string();
        assert_eq!(names(&h.root.join("tmp")), [folder]);
        assert!(h.separations.ids().contains(&job.run_id));

        h.separations.resolve(&job.run_id, replace).await.unwrap();
        let end = if replace {
            Stage::Done
        } else {
            Stage::Canceled
        };
        h.until(&job, end).await;
        let now = std::fs::read_to_string(&mine).unwrap();
        assert_eq!(now == "mío", !replace);
        assert_eq!(h.names(), ["a (voz).mp3", "a.mp3"]);
        h.is_idle().await;
    }
}

/// F10. Before asking for the Separator too: it is large, and of no use there.
#[tokio::test]
async fn a_folder_that_takes_no_files_is_told_first() {
    let h = harness();
    let item = h.save("a.mp3", &well());
    let ready = h.env.separator.lock().unwrap().clone();
    *h.env.separator.lock().unwrap() = Separator::Missing;
    let held = h.turn.acquire().await.unwrap();
    let closed = Closed::new(&h.root.join("Música"));
    let job = h.start(item, &[Vocals]).await;
    let (code, why) = h.error(&job).await;
    assert_eq!(code, ErrorCode::FolderNotWritable);
    assert!(why.starts_with("Música: "), "{why}");
    let stages: Vec<_> = h.events_of(&job).iter().map(|job| job.stage).collect();
    assert_eq!(stages, [Stage::Queued, Stage::Error]);
    assert_eq!(h.names(), ["a.mp3"]);
    drop(held);

    drop(closed);
    *h.env.separator.lock().unwrap() = ready;
    h.until(&h.start(item, &[Vocals]).await, Stage::Done).await;
    assert_eq!(h.names(), ["a (voz).mp3", "a.mp3"]);
    h.is_idle().await;
}

/// F11. There is no question: a yes would leave the entry with another file.
#[tokio::test]
async fn a_result_never_takes_the_place_of_an_entry() {
    let h = harness();
    let go = h.root.join("go");
    let item = h.save("a.mp3", &format!("wait {}\n{}", go.display(), well()));
    let voice = "a (voz).mp3";
    let theirs = h.save(voice, "");
    let body = std::fs::read_to_string(h.song(voice)).unwrap();
    let refused = async |job: &SeparationJob| {
        let failed = h.until(job, Stage::Error).await;
        assert_eq!(failed.error.unwrap().code, ErrorCode::InCatalog);
        assert_eq!(failed.conflicts, [voice]);
        assert_eq!(h.names(), [voice, "a.mp3"]);
        assert_eq!(std::fs::read_to_string(h.song(voice)).unwrap(), body);
    };
    let job = h.start(item, &[Instrumental, Vocals]).await;
    refused(&job).await;
    let stages: Vec<_> = h.events_of(&job).iter().map(|job| job.stage).collect();
    assert_eq!(stages, [Stage::Queued, Stage::Error], "before working");

    // It gets in the catalog later than the yes.
    h.env.history.delete(theirs).unwrap();
    let job = h.start(item, &[Instrumental, Vocals]).await;
    h.until(&job, Stage::Conflict).await;
    h.separations.resolve(&job.run_id, true).await.unwrap();
    h.until(&job, Stage::Separating).await;
    h.save(voice, "");
    std::fs::write(go, "").unwrap();
    refused(&job).await;
    h.is_idle().await;
}

#[tokio::test]
async fn what_is_missing_is_told_before_working() {
    let h = harness();
    let item = h.save("a.mp3", &well());
    let held = h.turn.acquire().await.unwrap();
    let best = separator::best_model().bytes;

    let job = h.start_with(item, &[Vocals], Quality::Best).await;
    assert_eq!(h.error(&job).await.0, ErrorCode::SeparatorMissing);
    let failed = h.events_of(&job).pop().unwrap();
    assert_eq!(failed.missing, Some(best));
    assert_eq!(h.separations.missing_for(&job.run_id), Some(Quality::Best));
    assert!(
        !h.separations.needs_separator(),
        "or it could not be installed"
    );
    let options = h.separations.options(item).await.unwrap();
    assert_eq!(
        (options.best, options.best_size),
        (BestQuality::Missing, best)
    );

    *h.env.separator.lock().unwrap() = Separator::Missing;
    let job = h.start(item, &[Vocals]).await;
    assert_eq!(h.error(&job).await.0, ErrorCode::SeparatorMissing);
    let failed = h.events_of(&job).pop().unwrap();
    assert!(failed.missing > Some(separator::fast_model().bytes));
    assert_eq!(h.separations.missing_for(&job.run_id), Some(Quality::Fast));

    *h.env.separator.lock().unwrap() = Separator::Unavailable;
    let job = h.start(item, &[Vocals]).await;
    assert_eq!(h.error(&job).await.0, ErrorCode::SeparateFailed);
    assert_eq!(h.separations.missing_for(&job.run_id), None);
    // Dismissed, nobody remembers it.
    h.separations.cancel(&job.run_id);
    assert!(h.separations.list().is_empty());
    drop(held);
    h.is_idle().await;
}

#[tokio::test]
async fn the_best_quality_needs_a_graphics_card() {
    let h = harness();
    if let Separator::Ready(engine) = &mut *h.env.separator.lock().unwrap() {
        engine.best = Some("grande.gguf".into());
    }
    let argv = h.root.join("argv");
    let item = h.save("a.mp3", &format!("argv {}\n{}", argv.display(), well()));
    for answer in [
        r#"{"type":"probe","protocol":1,"gpu":false}"#,
        r#"{"type":"probe","protocol":2,"gpu":true}"#,
        r#"{"type":"done"}"#,
        "nonsense",
    ] {
        std::fs::write(h.root.join("bin/probe"), answer).unwrap();
        let options = h.separations.options(item).await.unwrap();
        assert_eq!(options.best, BestQuality::Unsupported, "{answer}");
        let job = h.start_with(item, &[Vocals], Quality::Best).await;
        assert_eq!(h.error(&job).await.0, ErrorCode::SeparateFailed, "{answer}");
    }
    assert!(!argv.exists(), "it would take half an hour");

    std::fs::remove_file(h.root.join("bin/probe")).unwrap();
    let options = h.separations.options(item).await.unwrap();
    assert_eq!(options.best, BestQuality::Ready);
    let job = h.start_with(item, &[Vocals], Quality::Best).await;
    h.until(&job, Stage::Done).await;
    let argv: Vec<String> = serde_json::from_str(&std::fs::read_to_string(argv).unwrap()).unwrap();
    assert_eq!(after(&argv, "--model"), ["grande.gguf"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_separator_that_misbehaves_leaves_nothing() {
    let done = r#"{"type":"done"}"#;
    let error = |kind: &str| format!(r#"{{"type":"error","kind":"{kind}","detail":"why"}}"#);
    let after_ready = |rest: &str| format!("{READY}\n{rest}");
    let cases = [
        (
            "exit 3".into(),
            ErrorCode::SeparateFailed,
            "died with exit code: 3",
        ),
        (
            after_ready("exit 3"),
            ErrorCode::SeparateFailed,
            "died with exit code: 3",
        ),
        (
            format!("tracks\n{}\nexit 3", after_ready(done)),
            ErrorCode::SeparateFailed,
            "exit code: 3",
        ),
        (
            format!("tracks\n{done}"),
            ErrorCode::SeparateFailed,
            "did not say that it started",
        ),
        (
            after_ready(READY),
            ErrorCode::SeparateFailed,
            "started twice",
        ),
        (
            READY.replace("1,", "2,"),
            ErrorCode::SeparateFailed,
            "speaks protocol 2",
        ),
        (
            after_ready("<html>"),
            ErrorCode::SeparateFailed,
            "sent something else",
        ),
        (
            after_ready(done),
            ErrorCode::SeparateFailed,
            "as long as the song",
        ),
        (
            after_ready(&format!("short\n{done}")),
            ErrorCode::SeparateFailed,
            "as long as the song",
        ),
        (
            after_ready("hang"),
            ErrorCode::SeparateFailed,
            "stopped answering",
        ),
        (
            after_ready(&error("gpu")),
            ErrorCode::SeparateFailed,
            "gpu: why",
        ),
        (error("disk"), ErrorCode::DiskFull, "disk: why"),
    ];
    let runs = cases.map(|(script, code, why)| async move {
        let h = harness_with(limits_of(&script));
        let item = h.save("a.mp3", &script);
        let job = h.start(item, &[Vocals]).await;
        let (got, detail) = h.error(&job).await;
        assert_eq!(got, code, "{script}: {detail}");
        let detail = detail.replace("exit status", "exit code");
        assert!(detail.contains(why), "{script}: {detail}");
        assert_eq!(h.names(), ["a.mp3"], "{script}");
        h.is_idle().await;
    });
    futures_util::future::join_all(runs).await;
}

#[tokio::test]
async fn what_ffmpeg_cannot_do_is_told_apart() {
    let h = harness();
    let item = h.save("mudo.mp4", "mute");
    let job = h.start(item, &[Karaoke]).await;
    assert_eq!(h.error(&job).await, (ErrorCode::NoAudio, String::new()));

    for (why, code) in [
        ("a.mp3: No space left on device", ErrorCode::DiskFull),
        ("Unknown encoder 'libmp3lame'", ErrorCode::SeparateFailed),
    ] {
        let item = h.save("a.mp3", &format!("{}\nunsavable {why}", well()));
        let job = h.start(item, &[Instrumental, Vocals]).await;
        let (got, detail) = h.error(&job).await;
        assert_eq!((got, detail), (code, format!("FFmpeg: {why}")));
        assert_eq!(h.names(), ["a.mp3", "mudo.mp4"]);
        h.is_idle().await;
    }

    // No disk has room for a year of music.
    let item = h.save("largo.mp3", &well());
    std::fs::write(h.song("largo.mp3"), format!("31536000 s\n{}", well())).unwrap();
    let job = h.start(item, &[Vocals]).await;
    let (code, detail) = h.error(&job).await;
    assert_eq!(code, ErrorCode::DiskFull, "{detail}");
    h.is_idle().await;
}

#[tokio::test]
async fn canceling_closes_the_separator_and_leaves_nothing() {
    let h = harness();
    let script = format!("pid {}\n{READY}\nhang", h.root.join("pid").display());
    let item = h.save("a.mp3", &script);
    let next = h.save("b.mp3", &well());
    let job = h.start(item, &[Instrumental]).await;
    let second = h.start(next, &[Instrumental]).await;
    h.until(&job, Stage::Separating).await;
    let pid = h.process().await;
    assert!(is_running(&pid) && h.separations.needs_separator());
    let started = Instant::now();
    h.separations.cancel(&job.run_id);
    h.until(&job, Stage::Canceled).await;
    // It gets its turn once the other one has closed. How long it takes itself is not the point.
    while h.events_of(&second).pop().unwrap().stage == Stage::Queued {
        assert!(started.elapsed() < TOO_LONG);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(!is_running(&pid));
    h.until(&second, Stage::Done).await;
    assert_eq!(h.names(), ["a.mp3", "b (instrumental).mp3", "b.mp3"]);
    h.is_idle().await;
}

#[tokio::test]
async fn it_waits_for_the_other_add_ons() {
    let h = harness();
    let item = h.save("a.mp3", &well());
    let held = h.turn.acquire().await.unwrap();
    let job = h.start(item, &[Vocals]).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(h.events_of(&job).pop().unwrap().stage, Stage::Queued);
    // Out of the queue without ever having its turn.
    h.separations.cancel(&job.run_id);
    let job = h.start(item, &[Vocals]).await;
    drop(held);
    h.until(&job, Stage::Done).await;
}

#[tokio::test]
async fn a_file_that_changed_or_left_gets_nothing() {
    let h = harness();
    let go = h.root.join("go");
    let item = h.save("a.mp3", &format!("wait {}\n{}", go.display(), well()));
    let job = h.start(item, &[Vocals]).await;
    h.until(&job, Stage::Separating).await;
    std::fs::write(h.song("a.mp3"), "another song").unwrap();
    std::fs::write(&go, "").unwrap();
    assert_eq!(h.error(&job).await.0, ErrorCode::FileChanged);
    assert_eq!(h.names(), ["a.mp3"]);

    std::fs::remove_file(&go).unwrap();
    let item = h.save("b.mp3", &format!("wait {}\n{}", go.display(), well()));
    let job = h.start(item, &[Vocals]).await;
    h.until(&job, Stage::Separating).await;
    h.env.history.delete(item).unwrap();
    h.separations.forget_gone();
    h.until(&job, Stage::Canceled).await;
    assert_eq!(h.names(), ["a.mp3", "b.mp3"]);
    h.is_idle().await;
    let req = SeparateRequest {
        item_id: item,
        outputs: vec![Vocals],
        quality: Quality::Fast,
    };
    let e = h.separations.start(req).await.unwrap_err();
    assert_eq!(e.code, ErrorCode::FileChanged);
}

#[tokio::test]
async fn quitting_stops_everything() {
    let h = harness();
    let script = format!("pid {}\n{READY}\nhang", h.root.join("pid").display());
    let working = h.start(h.save("a.mp3", &script), &[Vocals]).await;
    // At work when ymd closes, with the other two behind it.
    h.until(&working, Stage::Separating).await;
    let queued = h.start(h.save("b.mp3", &well()), &[Vocals]).await;
    std::fs::write(h.song("c (voz).mp3"), "mío").unwrap();
    let asking = h.start(h.save("c.mp3", &well()), &[Vocals]).await;
    h.until(&asking, Stage::Conflict).await;
    let pid = h.process().await;
    quits_with(&pid, h.separations.shutdown()).await;
    for job in [&working, &queued, &asking] {
        h.until(job, Stage::Canceled).await;
    }
    h.is_idle().await;
    assert_eq!(h.names(), ["a.mp3", "b.mp3", "c (voz).mp3", "c.mp3"]);
    let req = SeparateRequest {
        item_id: queued.item_id,
        outputs: vec![Vocals],
        quality: Quality::Fast,
    };
    assert!(h.separations.start(req).await.is_err());
}

/// Between looking at the entry and queuing it, when `forget_gone` does not see it yet.
#[tokio::test]
async fn a_file_that_leaves_is_not_separated() {
    let h = harness();
    let item = h.save("a.mp3", &well());
    h.env.leaving.store(true, Ordering::SeqCst);
    let job = h.start(item, &[Vocals]).await;
    h.until(&job, Stage::Canceled).await;
    assert!(h.separations.list().is_empty());
    assert_eq!(h.names(), ["a.mp3"]);
    h.is_idle().await;
}

/// Asked by the dialog or by a run: neither has the turn yet.
#[tokio::test]
async fn quitting_stops_the_question_about_the_card() {
    let h = harness();
    let item = h.save("a.mp3", &well());
    for by_the_dialog in [true, false] {
        let separations = h.stuck();
        if by_the_dialog {
            let asks = Arc::clone(&separations);
            tokio::spawn(async move { asks.options(item).await });
        } else {
            let req = SeparateRequest {
                item_id: item,
                outputs: vec![Vocals],
                quality: Quality::Best,
            };
            separations.start(req).await.unwrap();
        }
        let pid = h.process().await;
        assert!(is_running(&pid));
        quits_with(&pid, separations.shutdown()).await;

        // And nobody asks again.
        std::fs::remove_file(h.root.join("pid")).unwrap();
        let options = separations.options(item).await.unwrap();
        assert_eq!(options.best, BestQuality::Unsupported);
        assert!(!h.root.join("pid").exists());
    }
}

#[tokio::test]
async fn canceling_stops_the_question_about_the_card() {
    let h = harness();
    let item = h.save("a.mp3", &well());
    let separations = h.stuck();
    let req = SeparateRequest {
        item_id: item,
        outputs: vec![Vocals],
        quality: Quality::Best,
    };
    let job = separations.start(req).await.unwrap();
    let pid = h.process().await;
    separations.cancel(&job.run_id);
    let started = Instant::now();
    while is_running(&pid) {
        assert!(started.elapsed() < TOO_LONG, "it goes on");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(h.events_of(&job).pop().unwrap().stage, Stage::Canceled);
}

/// It is an extra: the song is what was asked for.
#[tokio::test]
async fn a_cover_that_cannot_be_read_is_left_out() {
    let h = harness();
    for (cover, name, output, made) in [
        ("damaged", "a.mp3", Vocals, "a (voz).mp3"),
        ("damaged", "b.m4a", Vocals, "b (voz).m4a"),
        ("damaged", "c.opus", Vocals, "c (voz).opus"),
        ("damaged", "d.mp4", Karaoke, "d (karaoke).mp4"),
        ("damaged", "e.mkv", Karaoke, "e (karaoke).mkv"),
        ("stuck", "f.opus", Vocals, "f (voz).opus"),
        ("stuck", "g.mkv", Karaoke, "g (karaoke).mkv"),
    ] {
        let item = h.save(name, &format!("{}\ncover {cover}", well()));
        let job = h.start(item, &[output]).await;
        h.until(&job, Stage::Done).await;
        let argv = h.made_with(made);
        let taken = after(&argv, "-map");
        assert!(
            !taken.contains(&"1:1") && !taken.contains(&"0:v"),
            "{taken:?}"
        );
        assert_eq!(after(&argv, "-attach"), [""; 0], "{name}");
        assert!(!argv.iter().any(|arg| arg == "ffmetadata"), "{name}");
        h.is_idle().await;
    }
}

/// A name never becomes an option or another protocol.
#[tokio::test]
async fn names_are_only_names() {
    let h = harness();
    for name in ["-i.mp3", "%(id)s & $(whoami) ' ; x.mp3", "歌 🎵 #1.mp3"] {
        let job = h.start(h.save(name, &well()), &[Vocals]).await;
        h.until(&job, Stage::Done).await;
        let made = name.replace(".mp3", " (voz).mp3");
        let argv = h.made_with(&made);
        let original = h.song(name);
        let expected = format!("file:{}", original.to_string_lossy());
        assert_eq!(after(&argv, "-i")[1], expected);
    }
}

/// FFmpeg cannot copy an image it makes nothing of, and says it by giving it no size. Run with
/// `YMD_TEST_FFMPEG`, the folder it is in.
#[tokio::test]
#[ignore = "needs YMD_TEST_FFMPEG"]
async fn real_ffmpeg_goes_on_without_a_damaged_cover() {
    let Some(ffmpeg) = std::env::var_os("YMD_TEST_FFMPEG").map(PathBuf::from) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let run = |args: &[&str]| {
        let mut command = std::process::Command::new(ffmpeg.join(exe_name("ffmpeg")));
        let command = command.current_dir(root).args(["-v", "error"]).args(args);
        assert!(command.status().unwrap().success(), "{args:?}");
    };
    let sound = ["-f", "lavfi", "-i", "sine=d=2", "-i", "cover.jpg"];
    let film = ["-f", "lavfi", "-i", "testsrc2=d=2"];
    run(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=d=0.04",
        "-frames:v",
        "1",
        "cover.jpg",
    ]);
    let covered = ["-map", "0:a", "-map", "1:v", "-c:v", "copy"];
    let attached = ["-disposition:v", "attached_pic"];
    run(&[&sound, &covered[..], &attached, &["a.mp3"]].concat());
    run(&[&sound, &covered[..], &attached, &["a.m4a"]].concat());
    let both = [
        "-map", "0:a", "-map", "2:v", "-map", "1:v", "-c:v:1", "copy",
    ];
    let second = ["-disposition:v:1", "attached_pic"];
    run(&[&sound, &film[..], &both, &second, &["a.mp4"]].concat());
    std::fs::write(root.join("pcm"), vec![0; 2 * 176_400]).unwrap();

    let tools = Tools {
        ffmpeg_dir: Some(ffmpeg.clone()),
        ..Tools::default()
    };
    let never = std::future::pending::<()>;
    let cover = std::fs::read(root.join("cover.jpg")).unwrap();
    for (name, output) in [("a.mp3", Vocals), ("a.m4a", Vocals), ("a.mp4", Karaoke)] {
        let original = root.join(name);
        let mut bytes = std::fs::read(&original).unwrap();
        let at = bytes.windows(cover.len()).position(|part| part == cover);
        let at = at.expect("the cover as it is");
        bytes[at..at + cover.len()].fill(0);
        std::fs::write(&original, bytes).unwrap();

        let about = media::look(&original, &tools, never()).await.unwrap();
        assert_eq!(about.cover, None, "{name}");
        let pcm = root.join("pcm");
        let work = tempfile::tempdir_in(root).unwrap();
        let sources = media::Sources {
            original: &original,
            about: &about,
            voice: &pcm,
            music: &pcm,
            dir: work.path(),
            english: true,
        };
        let made = media::make(output, &sources, &tools, never).await.unwrap();
        let again = media::look(&made, &tools, never()).await.unwrap();
        assert!((1900..2200).contains(&again.duration), "{name}: {again:?}");
    }
}

/// What FFmpeg makes of real files: everything that is not the sound stays. Run with
/// `YMD_TEST_FFMPEG`, the folder it is in.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs YMD_TEST_FFMPEG"]
async fn real_ffmpeg_keeps_everything_but_the_sound() {
    let Some(ffmpeg) = std::env::var_os("YMD_TEST_FFMPEG").map(PathBuf::from) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let tools = Tools {
        ffmpeg_dir: Some(ffmpeg.clone()),
        ..Tools::default()
    };
    let run = |program: &str, args: &[&str]| {
        let out = std::process::Command::new(ffmpeg.join(exe_name(program)))
            .current_dir(root)
            .args(["-v", "error"])
            .args(args)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{args:?}: {said}");
        out.stdout
    };
    let about = |file: &Path| -> serde_json::Value {
        let what = "format=duration:format_tags:stream=codec_type,codec_name\
                    :stream_tags:stream_disposition=attached_pic:chapter=start_time";
        let file = file.to_string_lossy();
        let said = run(
            "ffprobe",
            &["-show_entries", what, "-of", "json", "-i", &file],
        );
        serde_json::from_slice(&said).unwrap()
    };
    let image = |file: &Path| {
        let file = file.to_string_lossy();
        run(
            "ffmpeg",
            &["-i", &file, "-map", "0:v:0", "-c", "copy", "-f", "md5", "-"],
        )
    };

    // Noise makes the cover as large as a real one.
    let noise = "color=s=640x640:d=0.04,noise=alls=100:allf=t";
    run(
        "ffmpeg",
        &[
            "-f",
            "lavfi",
            "-i",
            noise,
            "-frames:v",
            "1",
            "-q:v",
            "2",
            "cover.jpg",
        ],
    );
    let text = "1\n00:00:01,000 --> 00:00:02,000\nHola\n";
    std::fs::write(root.join("s.srt"), text).unwrap();
    let tags = "METADATA\ntitle=Una; canción \\= ñ\nartist=Yo\n[CHAPTER]\nTIMEBASE=1/1\nSTART=0\n\
                END=2\ntitle=Uno\n[CHAPTER]\nTIMEBASE=1/1\nSTART=2\nEND=4\ntitle=Dos\n";
    std::fs::write(
        root.join("m.txt"),
        format!(";FF{tags}")
            .replace("; c", "\\; c")
            .replace("FFMETADATA\n", "FFMETADATA1\n"),
    )
    .unwrap();
    let sine = "sine=f=440:r=44100:d=4";
    let video = "testsrc2=s=320x240:r=25:d=4";
    let song = [
        "-f",
        "lavfi",
        "-i",
        sine,
        "-i",
        "cover.jpg",
        "-i",
        "m.txt",
        "-map",
        "0:a",
    ];
    let film = [
        "-f", "lavfi", "-i", sine, "-f", "lavfi", "-i", video, "-i", "m.txt", "-i", "s.srt",
    ];
    let covered = [
        "-map",
        "1:v",
        "-c:v",
        "copy",
        "-disposition:v",
        "attached_pic",
    ];
    let filmed = ["-map", "1:v", "-map", "0:a", "-map", "3:s"];
    let tagged = ["-map_metadata", "2"];
    let make = |parts: &[&[&str]]| run("ffmpeg", &parts.concat());
    make(&[&song, &covered, &tagged, &["-c:a", "libmp3lame", "a.mp3"]]);
    make(&[&song, &covered, &tagged, &["-c:a", "aac", "a.m4a"]]);
    make(&[&song, &covered, &tagged, &["-c:a", "flac", "a.flac"]]);
    make(&[
        &song,
        &["-map_metadata:s:a:0", "2:g", "-c:a", "libopus", "a.opus"],
    ]);
    make(&[
        &film,
        &filmed,
        &tagged,
        &["-c:v", "libx264", "-c:s", "mov_text", "v.mp4"],
    ]);
    make(&[
        &film,
        &filmed,
        &tagged,
        &["-c:v", "libx264", "-c:s", "srt", "v.mkv"],
    ]);
    make(&[
        &film,
        &filmed,
        &tagged,
        &["-c:v", "libvpx", "-c:s", "webvtt", "v.webm"],
    ]);
    // With a cover, as yt-dlp leaves it, after a font for its subtitles.
    make(&[
        &["-i", "v.mkv", "-map", "0", "-c", "copy"],
        &["-attach", "s.srt", "-attach", "cover.jpg"],
        &["-metadata:s:t:0", "mimetype=font/ttf"],
        &["-metadata:s:t:0", "filename=letra.ttf"],
        &["-metadata:s:t:1", "mimetype=image/jpeg"],
        &["-metadata:s:t:1", "filename=cover.jpg", "c.mkv"],
    ]);
    make(&[&["-i", "v.mp4", "-map", "0:v", "-c", "copy", "mudo.mp4"]]);
    make(&[&["-f", "lavfi", "-i", sine, "b.wav"]]);

    let never = std::future::pending::<()>;
    let silent = media::look(&root.join("mudo.mp4"), &tools, never()).await;
    let Err(ymd_core::addon::Stop::Failed(e)) = silent else {
        panic!("{silent:?}")
    };
    assert_eq!(e.code, ErrorCode::NoAudio);

    for (name, output, codec) in [
        ("a.mp3", Vocals, "mp3"),
        ("a.m4a", Vocals, "aac"),
        ("a.flac", Instrumental, "flac"),
        ("a.opus", Instrumental, "opus"),
        ("b.wav", Vocals, "aac"),
        ("v.mp4", Instrumental, "aac"),
        ("v.mp4", Karaoke, "aac"),
        ("v.mkv", Karaoke, "aac"),
        ("c.mkv", Karaoke, "aac"),
        ("v.webm", Karaoke, "opus"),
    ] {
        let original = root.join(name);
        let found = media::look(&original, &tools, never()).await.unwrap();
        assert!((3990..4100).contains(&found.duration), "{name}: {found:?}");
        let pcm = root.join("mix.pcm");
        ymd_core::addon::media::samples(
            &original,
            &pcm,
            found.duration,
            &media::AUDIO,
            &tools,
            never(),
        )
        .await
        .unwrap();
        let size = std::fs::metadata(&pcm).unwrap().len();
        assert!(size <= media::track_size(found.duration) && size > 176_400 * 39 / 10);
        let work = tempfile::tempdir_in(root).unwrap();
        let sources = media::Sources {
            original: &original,
            about: &found,
            voice: &pcm,
            music: &pcm,
            dir: work.path(),
            english: false,
        };
        let made = media::make(output, &sources, &tools, never).await.unwrap();
        let (before, after) = (about(&original), about(&made));
        let streams = |of: &serde_json::Value, kind: &str| -> Vec<serde_json::Value> {
            let all = of["streams"].as_array().unwrap().iter();
            all.filter(|s| s["codec_type"] == kind).cloned().collect()
        };
        let sound = streams(&after, "audio");
        assert_eq!(sound.len(), 1, "{name}");
        assert_eq!(sound[0]["codec_name"], codec, "{name}");
        let long: f64 = after["format"]["duration"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        assert!((3.9..4.2).contains(&long), "{name}: {long}");
        if name == "b.wav" {
            continue;
        }

        let label = match output {
            Instrumental => "(instrumental)",
            Vocals => "(voz)",
            Karaoke => "(karaoke)",
        };
        let tags = if codec == "opus" && output != Karaoke {
            &sound[0]["tags"]
        } else {
            &after["format"]["tags"]
        };
        let tag = |name: &str| tags.get(name).or(tags.get(name.to_uppercase()));
        assert_eq!(
            tag("title").unwrap(),
            &format!("Una; canción = ñ {label}"),
            "{name}"
        );
        assert_eq!(tag("artist").unwrap(), "Yo", "{name}");
        // FFmpeg doesn't write them in a FLAC file, not even in the first one.
        let expected = if name == "a.flac" {
            vec![]
        } else {
            vec![0.0, 2.0]
        };
        let chapters = after["chapters"].as_array().unwrap().iter();
        let chapters = chapters.map(|c| c["start_time"].as_str().unwrap().parse::<f64>());
        let chapters: Vec<f64> = chapters.map(Result::unwrap).collect();
        assert_eq!(chapters.len(), expected.len(), "{name}");
        // An MP3 begins some milliseconds late, and all of it moves together.
        let near = |(a, b): (&f64, &f64)| (a - b).abs() < 0.05;
        assert!(
            chapters.iter().zip(&expected).all(near),
            "{name}: {chapters:?}"
        );
        if output == Karaoke {
            assert_eq!(image(&original), image(&made), "{name}");
            let words = |of| streams(of, "subtitle").len();
            assert_eq!((words(&before), words(&after)), (1, 1), "{name}");
            let kinds = |of| -> Vec<_> {
                let all = streams(of, "video").into_iter();
                all.map(|s| (s["codec_name"].clone(), s["disposition"].clone()))
                    .collect()
            };
            assert_eq!(kinds(&before), kinds(&after), "{name}");
            assert_eq!(kinds(&after).len(), if name == "c.mkv" { 2 } else { 1 });
            let files = |of| -> Vec<_> {
                let all = streams(of, "attachment").into_iter();
                all.map(|s| s["tags"].clone()).collect()
            };
            assert_eq!(files(&before), files(&after), "{name}");
        } else if name.starts_with('a') && name != "a.opus" {
            assert_eq!(image(&original), image(&made), "{name}");
            let picture = &streams(&after, "video")[0];
            assert_eq!(picture["disposition"]["attached_pic"], 1, "{name}");
        } else {
            assert_eq!(streams(&after, "video").len(), 0, "{name}");
        }
    }
}
