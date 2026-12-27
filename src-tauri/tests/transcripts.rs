//! `Transcripts` end to end against `fake-ytdlp` and a fake `ffprobe` (the same program, see
//! `tests/support/fake_ytdlp.rs`). The video of each test is a text file that starts with its
//! duration, and its link leads to a JSON file with what the site says of it.
#![cfg(feature = "test-support")]

use pretty_assertions::assert_eq;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use ymd_lib::deps::Tools;
use ymd_lib::history::History;
use ymd_lib::model::{
    ErrorCode, HistoryItem, HistoryQuery, Job, JobStage, MediaKind, Settings, TranscribeRequest,
    TranscriptJob, TranscriptSource, TranscriptStage as Stage,
};
use ymd_lib::transcribe::{TranscriptEnv, Transcripts};
use ymd_lib::ytdlp::progress::SavedFile;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-ytdlp");

/// Folder with the fake under the name `ffprobe`, one for every test.
fn ffmpeg_dir() -> PathBuf {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let name = ymd_lib::paths::exe_name("ffprobe");
        std::fs::copy(FAKE, dir.path().join(name)).unwrap();
        dir
    });
    dir.path().to_path_buf()
}

struct FakeEnv {
    settings: Arc<Settings>,
    tools: Mutex<Tools>,
    root: PathBuf,
    history: History,
    events: Mutex<Vec<TranscriptJob>>,
    cookies: Mutex<Option<PathBuf>>,
}

impl TranscriptEnv for FakeEnv {
    fn settings(&self) -> Arc<Settings> {
        Arc::clone(&self.settings)
    }
    fn tools(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Tools> + Send + '_>> {
        Box::pin(async move { self.tools.lock().unwrap().clone() })
    }
    fn auth_args(&self) -> Vec<String> {
        match self.cookies.lock().unwrap().as_ref() {
            Some(jar) => vec!["--cookies".into(), jar.to_string_lossy().into_owned()],
            None => vec![],
        }
    }
    fn tmp_dir(&self) -> PathBuf {
        self.root.join("tmp")
    }
    fn history(&self) -> &History {
        &self.history
    }
    fn emit(&self, job: &TranscriptJob) {
        self.events.lock().unwrap().push(job.clone());
    }
}

struct Harness {
    _dir: tempfile::TempDir,
    root: PathBuf,
    env: Arc<FakeEnv>,
    transcripts: Arc<Transcripts>,
}

const SPEECH: &str = r#"{"events": [
    {"tStartMs": 0, "dDurationMs": 100000},
    {"tStartMs": 1000, "dDurationMs": 4000, "segs": [
        {"utf8": "Hola"}, {"utf8": " a", "tOffsetMs": 300}, {"utf8": " todos.", "tOffsetMs": 500}]}
]}"#;

fn harness() -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    for name in ["tmp", "Vídeos", "site"] {
        std::fs::create_dir(root.join(name)).unwrap();
    }
    std::fs::write(root.join("site/speech.json3"), SPEECH).unwrap();
    let settings = ymd_lib::settings::defaults(&root.join("Vídeos"), &root.join("Música"));
    let env = Arc::new(FakeEnv {
        settings: Arc::new(settings),
        tools: Mutex::new(Tools {
            ytdlp: Some(FAKE.into()),
            ffmpeg_dir: Some(ffmpeg_dir()),
            ..Tools::default()
        }),
        history: History::open(&root.join("history.sqlite3")).unwrap(),
        root: root.clone(),
        events: Mutex::default(),
        cookies: Mutex::default(),
    });
    Harness {
        _dir: dir,
        root,
        transcripts: Transcripts::new(env.clone()),
        env,
    }
}

/// What a site says of a video of 100 s spoken in Spanish, with recognized speech.
fn site(h: &Harness) -> Value {
    json!({
        "_type": "video", "id": "vid", "language": "es", "duration": 100,
        "automatic_captions": {
            "es-orig": [{"ext": "json3", "url": h.copy("speech.json3")}],
            "es": [{"ext": "json3", "url": "error:unavailable"}],
        },
    })
}

impl Harness {
    fn copy(&self, file: &str) -> String {
        format!(
            "copy:{}",
            self.root.join("site").join(file).to_string_lossy()
        )
    }

    fn video(&self, name: &str) -> PathBuf {
        self.root.join("Vídeos").join(name)
    }

    /// Link to a video the site describes with `info`.
    fn publish(&self, name: &str, mut info: Value) -> String {
        let file = self.root.join("site").join(format!("{name}.json"));
        let url = format!("fake://json/{}", file.to_string_lossy());
        info["webpage_url"] = url.clone().into();
        std::fs::write(file, info.to_string()).unwrap();
        url
    }

    /// Puts a file of 100 s in the catalog, downloaded from `url`.
    fn save(&self, name: &str, url: &str, change: impl Fn(&mut Job)) -> HistoryItem {
        let path = self.video(name);
        std::fs::write(&path, "100.02 s").unwrap();
        let mut job: Job = serde_json::from_value(json!({
            "id": uuid::Uuid::new_v4(), "seq": 1, "url": url, "title": "Un vídeo",
            "thumbnail": null, "presetId": "mp4-1080", "kind": "video", "stage": JobStage::Done,
            "progress": 1.0, "downloadedBytes": null, "totalBytes": null, "speed": null,
            "eta": null, "outputDir": self.root, "filepath": path, "error": null,
            "playlistIndex": null, "playlistCount": null, "createdAt": "2026-12-27T10:00:00Z",
            "finishedAt": null,
        }))
        .unwrap();
        change(&mut job);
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
        self.item(name).expect("just recorded")
    }

    fn item(&self, name: &str) -> Option<HistoryItem> {
        let all = HistoryQuery {
            search: None,
            kind: None,
            limit: 100,
            offset: 0,
        };
        let path = self.video(name).to_string_lossy().into_owned();
        let page = self.env.history.query(&all).unwrap();
        page.items.into_iter().find(|i| i.filepath == path)
    }

    async fn start(&self, item: &HistoryItem) -> TranscriptJob {
        self.start_in(item, None).await
    }

    async fn start_in(&self, item: &HistoryItem, language: Option<&str>) -> TranscriptJob {
        let req = TranscribeRequest {
            item_id: item.id,
            language: language.map(String::from),
        };
        self.transcripts.start(req).await.unwrap()
    }

    fn events_of(&self, job: &TranscriptJob) -> Vec<TranscriptJob> {
        let events = self.env.events.lock().unwrap();
        let mine = events.iter().filter(|e| e.run_id == job.run_id);
        mine.cloned().collect()
    }

    /// Waits until the run gets to one of its ends, or to `stage`.
    async fn until(&self, job: &TranscriptJob, stage: Stage) -> TranscriptJob {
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
            assert!(!ended, "{last:?}");
            assert!(started.elapsed() < Duration::from_secs(20), "{last:?}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    async fn error_of(&self, item: &HistoryItem) -> ErrorCode {
        let job = self.start(item).await;
        let ended = self.until(&job, Stage::Error).await;
        ended.error.unwrap().code
    }

    /// Names of what is next to the videos.
    fn files(&self) -> Vec<String> {
        names(&self.root.join("Vídeos"))
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.video(name)).unwrap()
    }

    /// The argv of every time yt-dlp was asked about the video published as `name`.
    fn argv(&self, name: &str) -> Vec<Vec<String>> {
        let log = self.root.join("site").join(format!("{name}.json.argv"));
        let log = std::fs::read_to_string(log).unwrap_or_default();
        log.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    async fn tmp_is_empty(&self) {
        let started = Instant::now();
        while !names(&self.root.join("tmp")).is_empty() {
            let left = names(&self.root.join("tmp"));
            assert!(started.elapsed() < Duration::from_secs(5), "{left:?}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_captions_of_the_site_end_up_next_to_the_video() {
    let h = harness();
    let item = h.save("Año nuevo.mp4", &h.publish("a", site(&h)), |_| {});
    assert!(!item.transcript);
    let job = h.start(&item).await;
    let done = h.until(&job, Stage::Done).await;

    assert_eq!(done.source, Some(TranscriptSource::AutoCaptions));
    assert_eq!(done.language.as_deref(), Some("es"));
    assert_eq!(
        h.files(),
        ["Año nuevo.es.srt", "Año nuevo.es.txt", "Año nuevo.mp4"]
    );
    assert_eq!(h.read("Año nuevo.es.txt"), "Hola a todos.\n");
    assert_eq!(
        h.read("Año nuevo.es.srt"),
        "1\n00:00:01,000 --> 00:00:02,000\nHola a todos.\n\n"
    );
    let item = h.item("Año nuevo.mp4").unwrap();
    assert!(item.transcript);
    let text = h.env.history.transcript_of(item.id).unwrap().unwrap();
    assert!(text.ends_with("Año nuevo.es.txt"), "{text}");

    let stages: Vec<Stage> = h.events_of(&job).iter().map(|e| e.stage).collect();
    let expected = [Stage::Queued, Stage::Captions, Stage::Saving, Stage::Done];
    assert_eq!(stages, expected);
    // A finished one has nothing left to say.
    assert_eq!(h.transcripts.list().len(), 0);
    h.tmp_is_empty().await;

    // The text that is gone is no longer offered.
    std::fs::remove_file(h.video("Año nuevo.es.txt")).unwrap();
    assert!(!h.item("Año nuevo.mp4").unwrap().transcript);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn yt_dlp_runs_twice_without_retries_and_with_its_own_cookies() {
    let h = harness();
    let jar = h.root.join("cookies.txt");
    std::fs::write(&jar, "# Netscape HTTP Cookie File\n").unwrap();
    *h.env.cookies.lock().unwrap() = Some(jar.clone());
    let item = h.save("a.mp4", &h.publish("a", site(&h)), |_| {});
    h.until(&h.start(&item).await, Stage::Done).await;

    let runs = h.argv("a");
    assert_eq!(runs.len(), 2);
    for argv in &runs {
        let after = |flag: &str| {
            let at = argv.iter().rposition(|a| a == flag).unwrap();
            argv[at + 1].as_str()
        };
        assert_eq!(after("--retries"), "0");
        assert_eq!(after("--extractor-retries"), "0");
        assert!(argv.contains(&"--ignore-config".to_string()));
        assert_ne!(after("--cookies"), jar.to_string_lossy());
    }
    // The site is only asked for its data the first time.
    assert!(runs[0].contains(&"-J".to_string()));
    assert!(runs[1].contains(&"--load-info-json".to_string()));
    assert!(!runs[1].iter().any(|a| a.starts_with("fake://")));
    // The fake writes to the jar it gets: the real one is as it was.
    assert_eq!(
        std::fs::read_to_string(jar).unwrap(),
        "# Netscape HTTP Cookie File\n"
    );
    h.tmp_is_empty().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_song_only_gets_the_text_and_the_language_that_was_chosen() {
    let h = harness();
    std::fs::write(
        h.root.join("site/en.vtt"),
        "WEBVTT\n\n00:01.000 --> 00:02.000\nHello\n",
    )
    .unwrap();
    let mut info = site(&h);
    info["subtitles"] = json!({"en": [{"ext": "vtt", "url": h.copy("en.vtt")}]});
    let item = h.save("Tema.mp3", &h.publish("a", info), |job| {
        job.kind = MediaKind::Audio;
    });
    let done = h
        .until(&h.start_in(&item, Some("EN")).await, Stage::Done)
        .await;
    assert_eq!(done.source, Some(TranscriptSource::Captions));
    assert_eq!(h.files(), ["Tema.en.txt", "Tema.mp3"]);
    assert_eq!(h.read("Tema.en.txt"), "Hello\n");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn captions_that_do_not_fit_the_file_are_not_used() {
    let h = harness();
    let url = h.publish("a", site(&h));

    // A section never asks the site.
    let clip = h.save("tramo.mp4", &url, |job| {
        job.clip = serde_json::from_value(json!({"start": 1.0, "end": 5.0})).unwrap();
    });
    assert_eq!(h.error_of(&clip).await, ErrorCode::NoCaptions);
    assert_eq!(h.argv("a").len(), 0);

    // Something was cut out of it.
    let cut = h.save("cortado.mp4", &url, |_| {});
    std::fs::write(h.video("cortado.mp4"), "98.5").unwrap();
    assert_eq!(h.error_of(&cut).await, ErrorCode::NoCaptions);
    assert_eq!(h.argv("a").len(), 1);

    let mut unknown = site(&h);
    unknown["duration"] = Value::Null;
    let live = h.save("directo.mp4", &h.publish("live", unknown), |_| {});
    assert_eq!(h.error_of(&live).await, ErrorCode::NoCaptions);

    let mut silent = site(&h);
    silent["automatic_captions"]["es-orig"][0]["url"] = json!(h.copy("silent.json3"));
    std::fs::write(
        h.root.join("site/silent.json3"),
        r#"{"events": [{"tStartMs": 0, "dDurationMs": 9000, "segs": [{"utf8": "[Música]"}]}]}"#,
    )
    .unwrap();
    let music = h.save("música.mp4", &h.publish("silent", silent), |_| {});
    assert_eq!(h.error_of(&music).await, ErrorCode::NoCaptions);

    assert_eq!(h.files().len(), 4, "{:?}", h.files());
    assert_eq!(h.transcripts.list().len(), 4);
}

/// Every problem has the code whose advice helps, whichever of the two runs it happens in.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_the_site_or_a_tool_refuses_is_told_apart() {
    let h = harness();
    let item = h.save("a.mp4", "fake://error/private", |_| {});
    assert_eq!(h.error_of(&item).await, ErrorCode::Private);

    for (how, code) in [
        ("error:rate_limited", ErrorCode::RateLimited),
        ("warned:rate_limited", ErrorCode::RateLimited),
        ("warned:none", ErrorCode::NoCaptions),
    ] {
        let mut info = site(&h);
        info["automatic_captions"]["es-orig"][0]["url"] = json!(how);
        let item = h.save("a.mp4", &h.publish("a", info), |_| {});
        assert_eq!(h.error_of(&item).await, code, "{how}");
    }

    let item = h.save("a.mp4", &h.publish("a", site(&h)), |_| {});
    h.env.tools.lock().unwrap().ffmpeg_dir = Some(h.root.join("nowhere"));
    assert_eq!(h.error_of(&item).await, ErrorCode::FfmpegMissing);
    h.env.tools.lock().unwrap().ffmpeg_dir = Some(ffmpeg_dir());
    h.env.tools.lock().unwrap().ytdlp = None;
    assert_eq!(h.error_of(&item).await, ErrorCode::BinaryMissing);
    assert_eq!(h.files(), ["a.mp4"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn captions_without_end_are_cut_off() {
    let h = harness();
    let mut endless = site(&h);
    endless["automatic_captions"]["es-orig"][0]["url"] = "flood".into();
    let item = h.save("a.mp4", &h.publish("a", endless), |_| {});
    let asked = Instant::now();
    let job = h.start(&item).await;
    let failed = h.until(&job, Stage::Error).await.error.unwrap();
    assert_eq!(failed.code, ErrorCode::NoCaptions);
    assert_eq!(failed.detail, "the captions are too large");
    // Long before the 400 MB it had ready.
    assert!(
        asked.elapsed() < Duration::from_secs(4),
        "{:?}",
        asked.elapsed()
    );
    assert_eq!(h.files(), ["a.mp4"]);
    h.tmp_is_empty().await;
}

/// The answer to a question writes out of the queue, and closing the app waits for it too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quitting_waits_for_files_being_replaced() {
    let h = harness();
    let item = h.save("a.mp4", &h.publish("a", site(&h)), |_| {});
    std::fs::write(h.video("a.es.srt"), "viejo").unwrap();
    std::fs::write(h.video("a.es.txt"), "viejo").unwrap();
    let job = h.start(&item).await;
    h.until(&job, Stage::Conflict).await;
    let mut answer = std::pin::pin!(h.transcripts.resolve(&job.run_id, true));
    tokio::select! {
        biased;
        ended = &mut answer => ended.unwrap(),
        () = std::future::ready(()) => {
            let (ended, ()) = tokio::join!(answer, async {
                h.transcripts.shutdown().await;
                assert_eq!(h.read("a.es.srt"), "1\n00:00:01,000 --> 00:00:02,000\nHola a todos.\n\n");
                assert_eq!(h.read("a.es.txt"), "Hola a todos.\n");
            });
            ended.unwrap();
        }
    }
    assert_eq!(h.files(), ["a.es.srt", "a.es.txt", "a.mp4"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_of_the_person_is_only_replaced_when_they_say_so() {
    let h = harness();
    let item = h.save("a.mp4", &h.publish("a", site(&h)), |_| {});
    std::fs::write(h.video("a.es.txt"), "mis notas").unwrap();

    let job = h.start(&item).await;
    let asks = h.until(&job, Stage::Conflict).await;
    assert_eq!(asks.conflicts, ["a.es.txt"]);
    assert_eq!(h.files(), ["a.es.txt", "a.mp4"]);
    // Asking again brings the same question, not another run.
    assert_eq!(h.start(&item).await.run_id, job.run_id);

    h.transcripts.resolve(&job.run_id, false).await.unwrap();
    h.until(&job, Stage::Canceled).await;
    assert_eq!(h.read("a.es.txt"), "mis notas");
    assert!(!h.item("a.mp4").unwrap().transcript);

    let job = h.start(&item).await;
    h.until(&job, Stage::Conflict).await;
    // While it waits, others go on.
    let other = h.save("b.mp4", &h.publish("b", site(&h)), |_| {});
    h.until(&h.start(&other).await, Stage::Done).await;

    let mut answer = std::pin::pin!(h.transcripts.resolve(&job.run_id, true));
    tokio::select! {
        biased;
        ended = &mut answer => ended.unwrap(),
        () = std::future::ready(()) => {
            // Once the files are being written it is too late to cancel.
            h.transcripts.cancel(&job.run_id);
            answer.await.unwrap();
        }
    }
    let done = h.until(&job, Stage::Done).await;
    assert_eq!(done.conflicts, [""; 0]);
    assert_eq!(h.read("a.es.txt"), "Hola a todos.\n");
    assert!(h.item("a.mp4").unwrap().transcript);
    // It is over: there is nothing more to answer.
    assert!(h.transcripts.resolve(&job.run_id, true).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_that_changed_meanwhile_gets_nothing() {
    let h = harness();
    let item = h.save("a.mp4", &h.publish("a", site(&h)), |_| {});
    std::fs::write(h.video("a.es.srt"), "").unwrap();
    let job = h.start(&item).await;
    h.until(&job, Stage::Conflict).await;
    std::fs::write(h.video("a.mp4"), "100.02 s, but another video").unwrap();
    h.transcripts.resolve(&job.run_id, true).await.unwrap();
    let failed = h.until(&job, Stage::Error).await;
    assert_eq!(failed.error.unwrap().code, ErrorCode::FileChanged);
    assert_eq!(h.read("a.es.srt"), "");

    std::fs::remove_file(h.video("a.mp4")).unwrap();
    assert_eq!(h.error_of(&item).await, ErrorCode::FileChanged);
}

/// Canceling is immediate for whoever asks, and yt-dlp is gone soon after.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn canceling_frees_the_turn_and_leaves_nothing() {
    let h = harness();
    let mut info = site(&h);
    info["automatic_captions"]["es-orig"][0]["url"] = json!("hang");
    let stuck = h.save("a.mp4", &h.publish("a", info), |_| {});
    let next = h.save("b.mp4", &h.publish("b", site(&h)), |_| {});

    let first = h.start(&stuck).await;
    h.until(&first, Stage::Captions).await;
    assert_eq!(h.start(&stuck).await.run_id, first.run_id);
    let second = h.start(&next).await;
    while h.argv("a").len() < 2 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    // One at a time.
    assert_eq!(h.events_of(&second).len(), 1);

    let asked = Instant::now();
    h.transcripts.cancel(&first.run_id);
    assert_eq!(h.events_of(&first).pop().unwrap().stage, Stage::Canceled);
    h.until(&second, Stage::Done).await;
    assert!(asked.elapsed() < Duration::from_secs(4));
    assert_eq!(h.files(), ["a.mp4", "b.es.srt", "b.es.txt", "b.mp4"]);
    h.tmp_is_empty().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_entry_that_leaves_the_catalog_stops_its_transcript() {
    let h = harness();
    let mut info = site(&h);
    info["automatic_captions"]["es-orig"][0]["url"] = json!("hang");
    let url = h.publish("a", info);
    let item = h.save("a.mp4", &url, |_| {});
    let job = h.start(&item).await;
    h.until(&job, Stage::Captions).await;
    h.transcripts.forget_gone();
    assert_eq!(h.transcripts.list().len(), 1);

    // Downloaded again: the same file has a new entry.
    let again = h.save("a.mp4", &url, |_| {});
    assert_ne!(again.id, item.id);
    h.transcripts.forget_gone();
    h.until(&job, Stage::Canceled).await;
    assert_eq!(h.transcripts.list().len(), 0);

    h.env.history.delete(again.id).unwrap();
    let req = TranscribeRequest {
        item_id: again.id,
        language: None,
    };
    let e = h.transcripts.start(req).await.unwrap_err();
    assert_eq!(e.code, ErrorCode::FileChanged);
}

/// A failed one stays in the list until it is dismissed or tried again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failure_waits_for_the_person() {
    let h = harness();
    let item = h.save("a.mp4", "fake://error/private", |_| {});
    let job = h.start(&item).await;
    h.until(&job, Stage::Error).await;
    let again = h.start(&item).await;
    assert_ne!(again.run_id, job.run_id);
    h.until(&again, Stage::Error).await;
    assert_eq!(h.transcripts.list().len(), 1);
    h.transcripts.cancel(&again.run_id);
    assert_eq!(h.transcripts.list().len(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quitting_stops_everything() {
    let h = harness();
    let item = h.save("a.mp4", "fake://sleep", |_| {});
    let job = h.start(&item).await;
    h.until(&job, Stage::Captions).await;
    let asked = Instant::now();
    h.transcripts.shutdown().await;
    assert!(asked.elapsed() < Duration::from_secs(4));
    assert_eq!(h.events_of(&job).pop().unwrap().stage, Stage::Canceled);
    h.tmp_is_empty().await;
    let req = TranscribeRequest {
        item_id: item.id,
        language: None,
    };
    assert!(h.transcripts.start(req).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_language_that_is_not_one_is_refused() {
    let h = harness();
    let item = h.save("a.mp4", "fake://sleep", |_| {});
    for odd in ["español", "e", "--all", "es-419"] {
        let req = TranscribeRequest {
            item_id: item.id,
            language: Some(odd.into()),
        };
        assert!(h.transcripts.start(req).await.is_err(), "{odd}");
    }
}

/// The whole path against a real site: downloads the audio of a video, puts it in the catalog as
/// ymd would and transcribes it. Run with:
/// `YMD_TEST_YTDLP=/path/to/yt-dlp cargo test --features test-support --test transcripts -- --ignored --nocapture`
/// ffmpeg and ffprobe must be next to it. `YMD_TEST_URL` is another video, and `YMD_TEST_LANG` the
/// language spoken in it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs YMD_TEST_YTDLP and network"]
async fn real_site_smoke() {
    let Some(ytdlp) = std::env::var_os("YMD_TEST_YTDLP").map(PathBuf::from) else {
        return;
    };
    // This one has captions somebody wrote, but does not say which language is spoken.
    let (url, spoken) = match std::env::var("YMD_TEST_URL") {
        Ok(url) => (url, std::env::var("YMD_TEST_LANG").ok()),
        Err(_) => (
            "https://www.youtube.com/watch?v=jNQXAC9IVRw".into(),
            Some("en".into()),
        ),
    };
    let bin = ytdlp.parent().unwrap().to_path_buf();
    let h = harness();
    let name = "Ñandú y «canción» [vid].m4a";
    let status = std::process::Command::new(&ytdlp)
        .args(["--ignore-config", "-q", "-x", "--audio-format", "m4a"])
        .args(["-f", "bestaudio/best", "--ffmpeg-location"])
        .arg(&bin)
        .arg("-o")
        .arg(h.video("Ñandú y «canción» [vid].%(ext)s"))
        .args(["--", &url])
        .status()
        .unwrap();
    assert!(status.success());
    let downloaded = std::fs::read(h.video(name)).unwrap();
    *h.env.tools.lock().unwrap() = Tools {
        ytdlp: Some(ytdlp),
        ffmpeg_dir: Some(bin),
        ..Tools::default()
    };
    let item = h.save(name, &url, |_| {});
    std::fs::write(h.video(name), &downloaded).unwrap();
    // `save` notes a made-up id.
    let id = url.rsplit(['=', '/']).next().unwrap();
    let db = rusqlite::Connection::open(h.root.join("history.sqlite3")).unwrap();
    db.execute("UPDATE downloads SET video_id = ?1", [id])
        .unwrap();

    let started = Instant::now();
    let job = h.start_in(&item, spoken.as_deref()).await;
    let ended = loop {
        let last = h.events_of(&job).pop().unwrap();
        if matches!(last.stage, Stage::Done | Stage::Error) {
            break last;
        }
        assert!(started.elapsed() < Duration::from_secs(130), "{last:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    println!("{:?} in {:?}: {ended:?}", ended.stage, started.elapsed());
    for file in h.files().iter().filter(|f| !f.ends_with(".m4a")) {
        println!("--- {file}\n{}", h.read(file));
    }
    if std::env::var_os("YMD_TEST_URL").is_none() {
        assert_eq!(ended.stage, Stage::Done);
        assert_eq!(ended.language.as_deref(), Some("en"));
    }
    assert_eq!(std::fs::read(h.video(name)).unwrap(), downloaded);
    h.tmp_is_empty().await;
}
