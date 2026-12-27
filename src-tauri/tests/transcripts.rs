//! `Transcripts` end to end against `fake-ytdlp` and a fake `ffprobe`, `ffmpeg` and transcriber
//! (the same program, see `tests/support/fake_ytdlp.rs`). The video of each test is a text file
//! that starts with its duration and goes on with what the transcriber will do with it, and its
//! link leads to a JSON file with what the site says of it.
#![cfg(feature = "test-support")]

use pretty_assertions::assert_eq;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use ymd_lib::deps::transcriber::{Engine, Transcriber};
use ymd_lib::deps::Tools;
use ymd_lib::history::History;
use ymd_lib::model::{
    ErrorCode, HistoryItem, HistoryQuery, Job, JobStage, MediaKind, Settings, TranscribeRequest,
    TranscriptJob, TranscriptSource, TranscriptStage as Stage,
};
use ymd_lib::transcribe::engine::Limits;
use ymd_lib::transcribe::{TranscriptEnv, Transcripts};
use ymd_lib::ytdlp::progress::SavedFile;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-ytdlp");

/// Folder with the fake under the names of the other programs, one for every test.
fn ffmpeg_dir() -> PathBuf {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        for name in ["ffprobe", "ffmpeg", "ymd-transcribe"] {
            let name = ymd_lib::paths::exe_name(name);
            std::fs::copy(FAKE, dir.path().join(name)).unwrap();
        }
        dir
    });
    dir.path().to_path_buf()
}

struct FakeEnv {
    settings: Arc<Settings>,
    tools: Mutex<Tools>,
    transcriber: Mutex<Transcriber>,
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
    fn transcriber(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Transcriber> + Send + '_>> {
        Box::pin(async move { self.transcriber.lock().unwrap().clone() })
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
    harness_with(Limits {
        ready: Duration::from_secs(3),
        quiet: Duration::from_secs(1),
    })
}

fn harness_with(limits: Limits) -> Harness {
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
        // As if there were none for this system, except in the tests about it.
        transcriber: Mutex::new(Transcriber::Unavailable),
        history: History::open(&root.join("history.sqlite3")).unwrap(),
        root: root.clone(),
        events: Mutex::default(),
        cookies: Mutex::default(),
    });
    Harness {
        _dir: dir,
        root,
        transcripts: Transcripts::with_limits(env.clone(), limits),
        env,
    }
}

/// The same with the transcriber installed.
fn harness_with_transcriber() -> Harness {
    let h = harness();
    *h.env.transcriber.lock().unwrap() = Transcriber::Ready(Engine {
        exe: ffmpeg_dir().join(ymd_lib::paths::exe_name("ymd-transcribe")),
        model: "Módulo de voz.gguf".into(),
    });
    h
}

const READY: &str = r#"{"type":"ready","protocol":1,"device":"gpu","total_ms":100000}"#;
const HELLO: &str = r#"{"type":"segment","t0":1000,"t1":2600,"text":"Hola a todos.",
"words":[[1000,1300,"Hola"],[1400,1500,"a"],[1600,2600,"todos."]]}"#;
const DONE: &str = r#"{"type":"done"}"#;

/// What the transcriber does when all goes well.
fn hello() -> String {
    let progress = |ms: u32| format!(r#"{{"type":"progress","done_ms":{ms}}}"#);
    let (half, all) = (progress(50_000), progress(100_000));
    [READY, &HELLO.replace('\n', ""), &half, &all, DONE].join("\n")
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

    /// A video without captions; `script` is what the transcriber does with it.
    fn save_speech(&self, name: &str, script: &str) -> HistoryItem {
        let mut info = site(self);
        info["automatic_captions"] = json!({});
        let item = self.save(name, &self.publish(name, info), |_| {});
        std::fs::write(self.video(name), format!("100.02 s\n{script}\n")).unwrap();
        item
    }

    /// The same that `start` with the captions of the site turned off.
    async fn start_here(&self, item: &HistoryItem) -> TranscriptJob {
        let req = TranscribeRequest {
            item_id: item.id,
            language: None,
            use_captions: false,
        };
        self.transcripts.start(req).await.unwrap()
    }

    /// Lines a program left in `name`, a file of the test's folder.
    fn lines(&self, name: &str) -> Vec<String> {
        let text = std::fs::read_to_string(self.root.join(name)).unwrap_or_default();
        text.lines().map(String::from).collect()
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
            use_captions: true,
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
    let job = h.start(&item).await;
    let failed = h.until(&job, Stage::Error).await.error.unwrap();
    assert_eq!(failed.code, ErrorCode::NoCaptions);
    // Said by who cuts it off; one that ends leaves no captions with a name that is read.
    assert_eq!(failed.detail, "the captions are too large");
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
        use_captions: true,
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
        use_captions: true,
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
            use_captions: true,
        };
        assert!(h.transcripts.start(req).await.is_err(), "{odd}");
    }
}

// ───────────────────────────── Transcriber ─────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_captions_the_transcriber_does_it() {
    let h = harness_with_transcriber();
    let argv = h.root.join("argv");
    let script = format!("argv {}\n{}", argv.to_string_lossy(), hello());
    let item = h.save_speech("Año «1».mp4", &script);
    let job = h.start(&item).await;
    let done = h.until(&job, Stage::Done).await;

    assert_eq!(done.source, Some(TranscriptSource::Local));
    assert_eq!(done.skipped, Some(ErrorCode::NoCaptions));
    // The site has no captions, but it says what is spoken.
    assert_eq!(done.language.as_deref(), Some("es"));
    assert_eq!(h.read("Año «1».es.txt"), "Hola a todos.\n");
    assert_eq!(
        h.read("Año «1».es.srt"),
        "1\n00:00:01,000 --> 00:00:02,600\nHola a todos.\n\n"
    );
    assert!(h.item("Año «1».mp4").unwrap().transcript);

    let mut steps: Vec<(Stage, Option<f64>)> = Vec::new();
    for e in h.events_of(&job) {
        let step = (e.stage, e.progress);
        if steps.last() != Some(&step) {
            steps.push(step);
        }
    }
    assert_eq!(
        steps,
        [
            (Stage::Queued, None),
            (Stage::Captions, None),
            (Stage::Audio, None),
            (Stage::Transcribing, None),
            (Stage::Transcribing, Some(0.0)),
            (Stage::Transcribing, Some(0.49)),
            (Stage::Transcribing, Some(0.99)),
            (Stage::Saving, None),
            (Stage::Done, None),
        ]
    );
    h.tmp_is_empty().await;

    let argv: Vec<String> = serde_json::from_str(&h.lines("argv")[0]).unwrap();
    let after = |flag: &str| {
        let at = argv.iter().position(|a| a == flag).expect(flag);
        argv[at + 1].as_str()
    };
    assert_eq!(after("--protocol"), "1");
    assert_eq!(after("--backend"), "auto");
    assert_eq!(after("--language"), "es");
    assert_eq!(after("--model"), "Módulo de voz.gguf");
    assert!(after("--audio").ends_with("audio.pcm"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_transcriber_only_starts_when_it_is_needed() {
    let h = harness_with_transcriber();
    // Good captions: it does not even get the audio.
    let item = h.save("a.mp4", &h.publish("a", site(&h)), |_| {});
    let done = h.until(&h.start(&item).await, Stage::Done).await;
    assert_eq!(done.source, Some(TranscriptSource::AutoCaptions));
    assert_eq!(done.skipped, None);

    // A section, or a person who doesn't want the captions: the site is not asked.
    let clip = h.save("b.mp4", &h.publish("b", site(&h)), |job| {
        job.clip = Some(serde_json::from_value(json!({"start": 0.0, "end": 100.0})).unwrap());
    });
    let whole = h.save("c.mp4", &h.publish("c", site(&h)), |_| {});
    for name in ["b.mp4", "c.mp4"] {
        std::fs::write(h.video(name), format!("100.02 s\n{}\n", hello())).unwrap();
    }
    let done = h.until(&h.start(&clip).await, Stage::Done).await;
    assert_eq!(done.source, Some(TranscriptSource::Local));
    let job = h.start_here(&whole).await;
    let done = h.until(&job, Stage::Done).await;
    assert_eq!((done.skipped, done.language), (None, None));
    assert_eq!(h.argv("b").len() + h.argv("c").len(), 0);
    assert_eq!(h.read("c.txt"), "Hola a todos.\n");
    assert!(h.events_of(&job).iter().all(|e| e.stage != Stage::Captions));

    // A site that fails is no reason to go without the text.
    let mut info = site(&h);
    info["automatic_captions"]["es-orig"][0]["url"] = "error:rate_limited".into();
    let item = h.save("d.mp4", &h.publish("d", info), |_| {});
    std::fs::write(h.video("d.mp4"), format!("100.02 s\n{}\n", hello())).unwrap();
    let done = h.until(&h.start(&item).await, Stage::Done).await;
    assert_eq!(done.skipped, Some(ErrorCode::RateLimited));
}

/// Without it, the advice is about whatever can be done: installing it, or the site.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_is_missing_is_told_apart() {
    let h = harness();
    let speech = h.save_speech("a.mp4", &hello());
    let mut info = site(&h);
    info["automatic_captions"]["es-orig"][0]["url"] = "error:rate_limited".into();
    let limited = h.save("b.mp4", &h.publish("b", info), |_| {});
    let failed = async |item: &HistoryItem| {
        let job = h.until(&h.start(item).await, Stage::Error).await;
        (job.error.unwrap().code, job.source)
    };

    assert_eq!(failed(&speech).await, (ErrorCode::NoCaptions, None));
    let ended = h.until(&h.start_here(&speech).await, Stage::Error).await;
    assert_eq!(ended.error.unwrap().code, ErrorCode::TranscribeFailed);

    *h.env.transcriber.lock().unwrap() = Transcriber::Missing;
    let local = Some(TranscriptSource::Local);
    let missing = ErrorCode::TranscriberMissing;
    assert_eq!(failed(&speech).await, (missing, local));
    // What the site said is kept, to go on from there once it is installed.
    let kept = h.transcripts.list().pop().unwrap();
    assert_eq!(kept.language.as_deref(), Some("es"));
    assert_eq!(failed(&limited).await, (ErrorCode::RateLimited, None));

    // Installing it would be of no use for this one.
    let job = h.start_in(&speech, Some("ja")).await;
    let ended = h.until(&job, Stage::Error).await;
    assert_eq!(ended.error.unwrap().code, ErrorCode::LanguageUnsupported);
    h.tmp_is_empty().await;
}

/// The processor gets one chance, and only when it can do better.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn when_the_graphics_card_fails_the_processor_does_it() {
    let h = harness_with_transcriber();
    let argv = h.root.join("argv").to_string_lossy().into_owned();
    let error = |kind: &str| format!(r#"{{"type":"error","kind":"{kind}","detail":"lost"}}"#);
    let on_cpu = READY.replace("gpu", "cpu");
    let said_twice = HELLO.replace('\n', "");
    for (n, (script, runs, ends)) in [
        // It says so, before and after having started, or dies without a word.
        (
            format!("auto:{}\nauto:exit 1\n{}", error("gpu"), hello()),
            2,
            Ok(()),
        ),
        (
            format!(
                "auto:{READY}\nauto:{said_twice}\nauto:{}\n{}",
                error("gpu"),
                hello()
            ),
            2,
            Ok(()),
        ),
        (format!("auto:{READY}\nauto:exit 3\n{}", hello()), 2, Ok(())),
        // It hangs, or the driver takes it down when everything was said.
        (format!("auto:{READY}\nauto:hang\n{}", hello()), 2, Ok(())),
        (
            format!("auto:{READY}\nauto:{DONE}\nauto:exit 5\n{}", hello()),
            2,
            Ok(()),
        ),
        ("exit 3".into(), 2, Err(ErrorCode::TranscribeFailed)),
        // Nothing the processor would do better.
        (error("model"), 1, Err(ErrorCode::TranscribeFailed)),
        (error("language"), 1, Err(ErrorCode::LanguageUnsupported)),
        (
            format!("{on_cpu}\nexit 3"),
            1,
            Err(ErrorCode::TranscribeFailed),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let _ = std::fs::remove_file(&argv);
        let name = format!("{n}.mp4");
        let item = h.save_speech(&name, &format!("argv {argv}\n{script}"));
        let job = h.start_here(&item).await;
        match ends {
            Ok(()) => {
                h.until(&job, Stage::Done).await;
                // What was heard before it failed is not there twice.
                assert_eq!(h.read(&format!("{n}.txt")), "Hola a todos.\n", "{script}");
            }
            Err(code) => {
                let ended = h.until(&job, Stage::Error).await;
                assert_eq!(ended.error.unwrap().code, code, "{script}");
            }
        }
        let runs_of = h.lines("argv");
        assert_eq!(runs_of.len(), runs, "{script}");
        assert!(runs_of[0].contains("\"auto\""));
        assert!(runs_of[1..].iter().all(|argv| argv.contains("\"cpu\"")));
    }
}

/// Whatever it does, the run ends, says it and takes the program with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_transcriber_that_misbehaves_is_closed() {
    let h = harness_with_transcriber();
    let hello = hello();
    let progress = r#"{"type":"progress","done_ms":0}"#;
    for (n, script) in [
        "hang".to_string(),
        format!("{READY}\nhang"),
        // Talking is not getting further.
        format!("{READY}\n{progress}\n{progress}\nhang"),
        "endless".into(),
        format!("{READY}\nnot JSON\n{DONE}"),
        READY.replace(":1,", ":2,") + "\n" + DONE,
        format!("{READY}\n{READY}\n{DONE}"),
        DONE.into(),
        HELLO.replace('\n', "") + "\n" + DONE,
        format!("{hello}\nexit 1"),
        format!("{hello}\nhang"),
    ]
    .into_iter()
    .enumerate()
    {
        let pid = h.root.join(format!("{n}.pid"));
        let item = h.save_speech(
            &format!("{n}.mp4"),
            &format!("pid {}\n{script}", pid.to_string_lossy()),
        );
        let ended = h.until(&h.start_here(&item).await, Stage::Error).await;
        assert_eq!(
            ended.error.unwrap().code,
            ErrorCode::TranscribeFailed,
            "{script}"
        );
        for pid in h.lines(&format!("{n}.pid")) {
            assert!(!is_running(pid.parse().unwrap()), "{script}");
        }
    }
    assert!(h.files().iter().all(|f| f.ends_with(".mp4")));
    h.tmp_is_empty().await;
}

fn is_running(pid: u32) -> bool {
    let (program, args) = if cfg!(windows) {
        (
            "tasklist",
            vec!["/NH".into(), "/FI".into(), format!("PID eq {pid}")],
        )
    } else {
        (
            "ps",
            vec!["-o".into(), "pid=".into(), "-p".into(), pid.to_string()],
        )
    };
    let out = std::process::Command::new(program).args(args).output();
    let out = String::from_utf8_lossy(&out.unwrap().stdout).into_owned();
    out.split_whitespace().any(|word| word == pid.to_string())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_where_nobody_speaks_gets_nothing() {
    let h = harness_with_transcriber();
    for (name, script) in [
        ("silence.mp4", format!("{READY}\n{DONE}")),
        // No audio at all.
        ("mute.mp4", "mute".into()),
    ] {
        let item = h.save_speech(name, &script);
        let ended = h.until(&h.start(&item).await, Stage::Error).await;
        assert_eq!(ended.error.unwrap().code, ErrorCode::NoSpeech, "{name}");
    }
    assert_eq!(h.files(), ["mute.mp4", "silence.mp4"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn canceling_closes_the_transcriber() {
    let h = harness_with_transcriber();
    let pid = h.root.join("pid");
    let script = format!("{READY}\npid {}\nhang", pid.to_string_lossy());
    let (first, second) = (
        h.save_speech("a.mp4", &script),
        h.save_speech("b.mp4", &hello()),
    );
    let job = h.start_here(&first).await;
    let next = h.start_here(&second).await;
    let started = Instant::now();
    while h.lines("pid").is_empty() {
        assert!(started.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(h.transcripts.needs_transcriber());
    let canceled = Instant::now();
    h.transcripts.cancel(&job.run_id);
    h.until(&job, Stage::Canceled).await;
    h.until(&next, Stage::Done).await;
    assert!(canceled.elapsed() < Duration::from_secs(4) + Duration::from_secs(2));
    assert!(!is_running(h.lines("pid")[0].parse().unwrap()));
    assert!(!h.transcripts.needs_transcriber());
    assert_eq!(h.files(), ["a.mp4", "b.mp4", "b.srt", "b.txt"]);
    h.tmp_is_empty().await;
}

/// What failed before getting to the audio is still something the site was not asked for.
#[tokio::test]
async fn without_the_captions_every_failure_is_of_this_computer() {
    let h = harness_with_transcriber();
    h.env.tools.lock().unwrap().ffmpeg_dir = None;
    let item = h.save_speech("a.mp4", &hello());
    let job = h.start_here(&item).await;
    assert!(h.transcripts.needs_transcriber());
    let ended = h.until(&job, Stage::Error).await;
    assert_eq!(ended.error.unwrap().code, ErrorCode::FfmpegMissing);
    assert_eq!(ended.source, Some(TranscriptSource::Local));
    assert!(!h.transcripts.needs_transcriber());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quitting_closes_the_transcriber() {
    let h = harness_with_transcriber();
    let pid = h.root.join("pid");
    let script = format!("{READY}\npid {}\nhang", pid.to_string_lossy());
    let job = h.start_here(&h.save_speech("a.mp4", &script)).await;
    let started = Instant::now();
    while h.lines("pid").is_empty() {
        assert!(started.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    h.transcripts.shutdown().await;
    assert!(!is_running(h.lines("pid")[0].parse().unwrap()));
    assert_eq!(h.events_of(&job).pop().unwrap().stage, Stage::Canceled);
    h.tmp_is_empty().await;
}

/// The samples keep the times of the file with the real FFmpeg, which leaves out the silence of a
/// track that starts late or has a hole. Run with `YMD_TEST_FFMPEG`, the folder it is in.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs YMD_TEST_FFMPEG"]
async fn real_ffmpeg_keeps_the_times() {
    let Some(ffmpeg) = std::env::var_os("YMD_TEST_FFMPEG").map(PathBuf::from) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let tools = Tools {
        ffmpeg_dir: Some(ffmpeg.clone()),
        ..Tools::default()
    };
    let hole = "aselect='not(between(t,2,5))'";
    for (name, before, filter, total, sound) in [
        ("whole.mp4", "0", "anull", 4000, vec![(0, 4000)]),
        ("late.mp4", "2.7", "anull", 6700, vec![(2700, 6700)]),
        ("late.mkv", "2.7", "anull", 6700, vec![(2700, 6700)]),
        ("hole.mkv", "0", hole, 7000, vec![(0, 2000), (5000, 7000)]),
    ] {
        let (file, pcm) = (dir.path().join(name), dir.path().join("audio.pcm"));
        let long = if filter == hole { "7" } else { "4" };
        let made = std::process::Command::new(ffmpeg.join(ymd_lib::paths::exe_name("ffmpeg")))
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg(format!("color=s=64x64:r=10:d={}", total as f64 / 1000.0))
            .args(["-itsoffset", before, "-f", "lavfi", "-i"])
            .arg(format!("sine=f=440:r=16000:d={long}"))
            .args(["-af", filter, "-c:a", "aac"])
            .arg(&file)
            .status();
        assert!(made.unwrap().success());
        let never = std::future::pending();
        ymd_lib::transcribe::media::samples(&file, &pcm, total, &tools, never)
            .await
            .unwrap();
        let pcm = std::fs::read(&pcm).unwrap();
        let loud = |ms: u64| {
            let samples = pcm
                .as_chunks::<2>()
                .0
                .iter()
                .skip(ms as usize * 16)
                .take(320);
            samples
                .map(|s| i16::from_le_bytes(*s).unsigned_abs())
                .max()
                .unwrap_or(0)
                > 500
        };
        for ms in (0..total).step_by(20) {
            // A few milliseconds of a codec at each end.
            if sound
                .iter()
                .any(|(a, b)| ms.abs_diff(*a) < 80 || ms.abs_diff(*b) < 80)
            {
                continue;
            }
            let expected = sound.iter().any(|(a, b)| (*a..*b).contains(&ms));
            assert_eq!(loud(ms), expected, "{name} at {ms} ms");
        }
    }
}

/// The whole path with the real transcriber, without network. Run with `YMD_TEST_TRANSCRIBER`
/// (the program), `YMD_TEST_MODEL`, `YMD_TEST_MEDIA` (what to transcribe) and `YMD_TEST_FFMPEG`
/// (the folder with ffmpeg and ffprobe).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs YMD_TEST_TRANSCRIBER and its model"]
async fn real_transcriber_smoke() {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let (Some(exe), Some(model), Some(media), Some(ffmpeg)) = (
        var("YMD_TEST_TRANSCRIBER"),
        var("YMD_TEST_MODEL"),
        var("YMD_TEST_MEDIA"),
        var("YMD_TEST_FFMPEG"),
    ) else {
        return;
    };
    let h = harness_with(Limits::default());
    *h.env.transcriber.lock().unwrap() = Transcriber::Ready(Engine { exe, model });
    h.env.tools.lock().unwrap().ffmpeg_dir = Some(ffmpeg);
    let extension = media.extension().unwrap().to_string_lossy();
    let name = format!("Ñandú y «canción» [vid].{extension}");
    let item = h.save(&name, "https://example.com/v", |_| {});
    std::fs::copy(&media, h.video(&name)).unwrap();

    let started = Instant::now();
    let job = h.start_here(&item).await;
    let ended = loop {
        let last = h.events_of(&job).pop().unwrap();
        if matches!(last.stage, Stage::Done | Stage::Error) {
            break last;
        }
        assert!(started.elapsed() < Duration::from_secs(1200), "{last:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let steps = h.events_of(&job).len();
    println!("{steps} updates in {:?}: {ended:?}", started.elapsed());
    assert_eq!(ended.stage, Stage::Done);
    let srt = h.read("Ñandú y «canción» [vid].srt");
    println!("{}", srt.chars().take(1200).collect::<String>());
    h.tmp_is_empty().await;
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
