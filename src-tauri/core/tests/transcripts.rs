//! `Transcripts` end to end against `fake-ytdlp` and a fake `ffprobe`, `ffmpeg` and transcriber
//! (the same program, see `tests/support/fake_ytdlp.rs`). The video of each test is a text file
//! that starts with its duration and goes on with what the transcriber will do with it, and its
//! link leads to a JSON file with what the site says of it.
#![cfg(feature = "test-support")]

use pretty_assertions::assert_eq;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use ymd_core::addon::program::Limits;
use ymd_core::deps::transcriber::{Engine, Transcriber};
use ymd_core::deps::translator::{self, Translator};
use ymd_core::deps::Tools;
use ymd_core::history::History;
use ymd_core::model::{
    ErrorCode, HistoryItem, HistoryQuery, Job, JobStage, MediaKind, Settings, TranscribeRequest,
    TranscriptJob, TranscriptSource, TranscriptStage as Stage,
};
use ymd_core::transcribe::{TranscriptEnv, Transcripts};
use ymd_core::ytdlp::progress::SavedFile;

#[path = "support/fake.rs"]
mod fake;

#[path = "support/limits.rs"]
mod limits;
use limits::{limits_of, quits_with, CALM, TOO_LONG};

#[path = "support/closed.rs"]
mod closed;
use closed::Closed;

#[path = "support/own.rs"]
mod own;
use own::own;

#[path = "support/running.rs"]
mod running;
use running::is_running;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-ytdlp");

/// Folder with the fake under the names of the other programs, one for every test. It is in the
/// folder of the build: nothing runs after the last test that could delete it.
fn ffmpeg_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("transcripts");
        std::fs::create_dir_all(&dir).unwrap();
        let fake = std::fs::read(FAKE).unwrap();
        for name in ["ffprobe", "ffmpeg", "ymd-transcribe", "ymd-translate"] {
            let copy = dir.join(ymd_core::paths::exe_name(name));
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

struct FakeEnv {
    settings: Arc<Settings>,
    tools: Mutex<Tools>,
    transcriber: Mutex<Transcriber>,
    translator: Mutex<Translator>,
    root: PathBuf,
    history: History,
    events: Mutex<Vec<TranscriptJob>>,
    cookies: Mutex<Option<PathBuf>>,
    /// Entries leave the catalog as soon as they are queued.
    leaving: AtomicBool,
    english: AtomicBool,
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
    fn translator(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Translator> + Send + '_>> {
        Box::pin(async move { self.translator.lock().unwrap().clone() })
    }
    fn auth_args(&self) -> Vec<String> {
        match self.cookies.lock().unwrap().as_ref() {
            Some(jar) => vec!["--cookies".into(), jar.to_string_lossy().into_owned()],
            None => vec![],
        }
    }
    fn english(&self) -> bool {
        self.english.load(Ordering::SeqCst)
    }
    fn tmp_dir(&self) -> PathBuf {
        self.root.join("tmp")
    }
    fn history(&self) -> &History {
        &self.history
    }
    fn emit(&self, job: &TranscriptJob) {
        if job.stage == Stage::Queued && self.leaving.load(Ordering::SeqCst) {
            self.history.delete(job.item_id).unwrap();
        }
        self.events.lock().unwrap().push(job.clone());
    }
}

struct Harness {
    root: PathBuf,
    env: Arc<FakeEnv>,
    transcripts: Arc<Transcripts>,
    /// The last one: while the database is open, Windows does not delete it.
    _dir: tempfile::TempDir,
}

const SPEECH: &str = r#"{"events": [
    {"tStartMs": 0, "dDurationMs": 100000},
    {"tStartMs": 1000, "dDurationMs": 4000, "segs": [
        {"utf8": "Hola"}, {"utf8": " a", "tOffsetMs": 300}, {"utf8": " todos.", "tOffsetMs": 500}]}
]}"#;

fn harness() -> Harness {
    harness_with(CALM)
}

fn harness_with(limits: Limits) -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    for name in ["tmp", "Vídeos", "site"] {
        std::fs::create_dir(root.join(name)).unwrap();
    }
    std::fs::write(root.join("site/speech.json3"), SPEECH).unwrap();
    let settings = ymd_core::settings::defaults(&root.join("Vídeos"), &root.join("Música"));
    let env = Arc::new(FakeEnv {
        settings: Arc::new(settings),
        tools: Mutex::new(Tools {
            ytdlp: Some(FAKE.into()),
            ffmpeg_dir: Some(ffmpeg_dir()),
            ..Tools::default()
        }),
        // As if there were none for this system, except in the tests about it.
        transcriber: Mutex::new(Transcriber::Unavailable),
        translator: Mutex::new(Translator::Unavailable),
        history: History::open(&root.join("history.sqlite3")).unwrap(),
        root: root.clone(),
        events: Mutex::default(),
        cookies: Mutex::default(),
        leaving: AtomicBool::default(),
        english: AtomicBool::default(),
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
    with_transcriber(harness())
}

fn with_transcriber(h: Harness) -> Harness {
    *h.env.transcriber.lock().unwrap() = Transcriber::Ready(Engine {
        exe: ffmpeg_dir().join(ymd_core::paths::exe_name("ymd-transcribe")),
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
            translate_to: None,
            video: false,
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
            album: None,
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
            translate_to: None,
            video: false,
        };
        self.transcripts.start(req).await.unwrap()
    }

    async fn translate(&self, item: &HistoryItem, to: &str) -> TranscriptJob {
        self.translate_from(item, None, to).await
    }

    async fn translate_from(
        &self,
        item: &HistoryItem,
        language: Option<&str>,
        to: &str,
    ) -> TranscriptJob {
        let req = TranscribeRequest {
            item_id: item.id,
            language: language.map(String::from),
            use_captions: true,
            translate_to: Some(to.into()),
            video: false,
        };
        self.transcripts.start(req).await.unwrap()
    }

    /// Installs the translator with those models.
    fn with_translator(self, pairs: &[&str]) -> Self {
        let models = self.root.join("Módulos de idioma");
        for pair in pairs {
            std::fs::create_dir_all(models.join(pair)).unwrap();
            std::fs::write(models.join(pair).join("model.bin"), "").unwrap();
        }
        *self.env.translator.lock().unwrap() = Translator::Ready(translator::Engine {
            exe: ffmpeg_dir().join(ymd_core::paths::exe_name("ymd-translate")),
            models,
        });
        self
    }

    /// What the translator does from now on.
    fn translator_does(&self, script: &str) {
        std::fs::write(self.root.join("Módulos de idioma/script"), script).unwrap();
    }

    /// The argv of every time the translator ran.
    fn translator_argv(&self) -> Vec<Vec<String>> {
        let argv = self.lines("Módulos de idioma/argv").into_iter();
        argv.map(|l| serde_json::from_str(&l).unwrap()).collect()
    }

    /// Path of the text the catalog opens.
    fn opens(&self, item: &HistoryItem) -> Option<PathBuf> {
        ymd_core::transcribe::text_of(&self.env.history, item.id).unwrap()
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
            assert!(started.elapsed() < TOO_LONG, "{last:?}");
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
            assert!(started.elapsed() < TOO_LONG, "{left:?}");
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
    assert!(asked.elapsed() < TOO_LONG);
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
        translate_to: None,
        video: false,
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
    assert!(asked.elapsed() < TOO_LONG);
    assert_eq!(h.events_of(&job).pop().unwrap().stage, Stage::Canceled);
    h.tmp_is_empty().await;
    let req = TranscribeRequest {
        item_id: item.id,
        language: None,
        use_captions: true,
        translate_to: None,
        video: false,
    };
    assert!(h.transcripts.start(req).await.is_err());
}

/// Between looking at the entry and queuing it, when `forget_gone` does not see it yet.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_that_leaves_is_not_transcribed() {
    let h = harness();
    let item = h.save("a.mp4", "fake://sleep", |_| {});
    h.env.leaving.store(true, Ordering::SeqCst);
    let job = h.start(&item).await;
    h.until(&job, Stage::Canceled).await;
    assert!(h.transcripts.list().is_empty());
    h.tmp_is_empty().await;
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
            translate_to: None,
            video: false,
        };
        assert!(h.transcripts.start(req).await.is_err(), "{odd}");
    }
}

/// F10. Not even the site is asked.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_folder_that_takes_no_files_is_told_first() {
    let h = harness();
    let item = h.save("a.mp4", &h.publish("a", site(&h)), |_| {});
    let closed = Closed::new(&h.root.join("Vídeos"));
    for job in [h.start(&item).await, h.burn(&item, None).await] {
        let failed = h.until(&job, Stage::Error).await.error.unwrap();
        assert_eq!(failed.code, ErrorCode::FolderNotWritable);
        assert!(failed.detail.starts_with("Vídeos: "), "{failed:?}");
        assert_eq!(h.stages(&job), [Stage::Queued, Stage::Error]);
    }
    assert!(h.argv("a").is_empty(), "the site was asked");
    assert_eq!(h.files(), ["a.mp4"]);

    drop(closed);
    h.until(&h.start(&item).await, Stage::Done).await;
    assert_eq!(h.files(), ["a.es.srt", "a.es.txt", "a.mp4"]);
    h.tmp_is_empty().await;
}

/// S6 and F7. There is none, whatever the request says.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_own_file_asks_no_site() {
    let h = harness();
    let item = h.save_speech("a.mp4", &hello());
    own(&h.root.join("history.sqlite3"), item.id);
    assert_eq!(h.item("a.mp4").unwrap().url, None);
    let ytdlp = h.root.join(ymd_core::paths::exe_name("yt-dlp"));
    fake::put(&ytdlp);
    // What it is told, a line each time.
    std::fs::write(h.root.join("yt-dlp.argv"), "").unwrap();
    h.env.tools.lock().unwrap().ytdlp = Some(ytdlp);

    // What it lacks is not what the site has.
    *h.env.transcriber.lock().unwrap() = Transcriber::Missing;
    let job = h.start(&item).await;
    assert_eq!(job.source, Some(TranscriptSource::Local));
    let failed = h.until(&job, Stage::Error).await;
    assert_eq!(failed.error.unwrap().code, ErrorCode::TranscriberMissing);
    assert_eq!(failed.skipped, None);

    let h = with_transcriber(h);
    let original = || {
        let modified = std::fs::metadata(h.video("a.mp4")).unwrap().modified();
        (h.read("a.mp4"), modified.unwrap())
    };
    let before = original();
    let job = h.start(&item).await;
    let done = h.until(&job, Stage::Done).await;
    assert_eq!(done.skipped, None);
    assert_eq!(original(), before);
    assert!(!h.stages(&job).contains(&Stage::Captions));
    assert_eq!(h.files(), ["a.mp4", "a.srt", "a.txt"]);
    assert_eq!(h.lines("yt-dlp.argv"), [""; 0]);
    h.tmp_is_empty().await;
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
    // One of them hangs, and the processor does it after that.
    let h = with_transcriber(harness_with(Limits {
        quiet: Duration::from_secs(5),
        ..CALM
    }));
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
    let hello = hello();
    let progress = r#"{"type":"progress","done_ms":0}"#;
    let runs = [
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
    .map(|script| async move {
        let mut limits = limits_of(&script);
        loop {
            let h = with_transcriber(harness_with(limits));
            let pid = h.root.join("pid");
            let script = format!("pid {}\n{script}", pid.to_string_lossy());
            let item = h.save_speech("a.mp4", &script);
            let ended = h.until(&h.start_here(&item).await, Stage::Error).await;
            assert_eq!(
                ended.error.unwrap().code,
                ErrorCode::TranscribeFailed,
                "{script}"
            );
            assert_eq!(h.files(), ["a.mp4"], "{script}");
            h.tmp_is_empty().await;
            // A busy computer can take so long to start it that it is closed before it notes its
            // pid, and that says nothing of one that runs: again, with more time.
            if !pid.exists() && limits.ready < TOO_LONG {
                limits.ready *= 2;
                continue;
            }
            assert!(!is_running(&pid), "{script}");
            break;
        }
    });
    futures_util::future::join_all(runs).await;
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
        assert!(started.elapsed() < TOO_LONG);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(h.transcripts.needs_transcriber());
    let canceled = Instant::now();
    h.transcripts.cancel(&job.run_id);
    h.until(&job, Stage::Canceled).await;
    h.until(&next, Stage::Done).await;
    assert!(canceled.elapsed() < TOO_LONG);
    assert!(!is_running(&pid));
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
        assert!(started.elapsed() < TOO_LONG);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    quits_with(&pid, h.transcripts.shutdown()).await;
    assert_eq!(h.events_of(&job).pop().unwrap().stage, Stage::Canceled);
    h.tmp_is_empty().await;
}

// ───────────────────────────── Translation ─────────────────────────────

const ORIGINAL: &str = "1\n00:00:01,000 --> 00:00:02,000\nHola a todos.\n\n";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_video_gets_its_captions_in_both_languages() {
    let h = harness().with_translator(&["es-en"]);
    let item = h.save("Año nuevo.mp4", &h.publish("a", site(&h)), |_| {});
    let job = h.translate(&item, "en").await;
    assert_eq!(job.translate_to.as_deref(), Some("en"));
    let done = h.until(&job, Stage::Done).await;
    assert_eq!(
        (done.language.as_deref(), done.translate_to.as_deref()),
        (Some("es"), Some("en"))
    );
    let mut stages: Vec<Stage> = h.events_of(&job).iter().map(|e| e.stage).collect();
    stages.dedup();
    use Stage::*;
    assert_eq!(stages, [Queued, Captions, Translating, Saving, Done]);
    let progress = h.events_of(&job).iter().rev().find_map(|e| e.progress);
    assert_eq!(progress, Some(1.0));

    assert_eq!(
        h.files(),
        [
            "Año nuevo.en.srt",
            "Año nuevo.en.txt",
            "Año nuevo.es.srt",
            "Año nuevo.es.txt",
            "Año nuevo.mp4",
        ]
    );
    assert_eq!(h.read("Año nuevo.es.srt"), ORIGINAL);
    // Said when the original is.
    assert_eq!(
        h.read("Año nuevo.en.srt"),
        ORIGINAL.replace("Hola a todos", "HOLA A TODOS")
    );
    assert_eq!(h.read("Año nuevo.en.txt"), "HOLA A TODOS.\n");
    assert_eq!(h.opens(&item), Some(h.video("Año nuevo.en.txt")));

    // Any program can read the arguments of another.
    let argv = h.translator_argv();
    assert_eq!(argv.len(), 1);
    assert!(
        !argv.concat().iter().any(|a| a.contains("Hola")),
        "{argv:?}"
    );
    assert!(
        argv[0].windows(2).any(|w| w == ["--from", "es"]),
        "{argv:?}"
    );
    h.tmp_is_empty().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_song_gets_the_text_in_both_languages() {
    let h = harness().with_translator(&["es-en", "en-fr"]);
    let song = |job: &mut Job| job.kind = MediaKind::Audio;
    let item = h.save("Canción.m4a", &h.publish("a", site(&h)), song);
    let job = h.translate(&item, "fr").await;
    h.until(&job, Stage::Done).await;
    assert_eq!(
        h.files(),
        ["Canción.es.txt", "Canción.fr.txt", "Canción.m4a"]
    );
    assert_eq!(h.read("Canción.fr.txt"), "HOLA A TODOS.\n");
}

/// What a person wrote is better, and there is nothing to install for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_translation_of_the_site_comes_first() {
    let h = harness().with_translator(&["es-en"]);
    std::fs::write(
        h.root.join("site/english.vtt"),
        "WEBVTT\n\n00:01.000 --> 00:03.000\nHi, everybody.\n",
    )
    .unwrap();
    let mut info = site(&h);
    info["subtitles"] = json!({ "en-GB": [{"ext": "vtt", "url": h.copy("english.vtt")}] });
    let item = h.save("Dos.mp4", &h.publish("a", info.clone()), |_| {});
    let job = h.translate(&item, "en").await;
    h.until(&job, Stage::Done).await;
    assert_eq!(h.read("Dos.es.srt"), ORIGINAL);
    assert_eq!(h.read("Dos.en.txt"), "Hi, everybody.\n");
    assert_eq!(h.opens(&item), Some(h.video("Dos.en.txt")));

    // Even if there are none in the language that is spoken.
    info["automatic_captions"] = json!({});
    let item = h.save("Una.mp4", &h.publish("b", info), |_| {});
    let job = h.translate(&item, "en").await;
    h.until(&job, Stage::Done).await;
    assert_eq!(h.read("Una.en.txt"), "Hi, everybody.\n");
    assert!(!h.files().contains(&"Una.es.txt".into()));
    assert!(h.translator_argv().is_empty());

    // With the transcriber there is an original too.
    let h = harness_with_transcriber().with_translator(&["es-en"]);
    std::fs::write(
        h.root.join("site/english.vtt"),
        "WEBVTT\n\n00:01.000 --> 00:03.000\nHi, everybody.\n",
    )
    .unwrap();
    let mut info = site(&h);
    info["automatic_captions"] = json!({});
    info["subtitles"] = json!({ "en": [{"ext": "vtt", "url": h.copy("english.vtt")}] });
    let item = h.save("Tres.mp4", &h.publish("c", info.clone()), |_| {});
    std::fs::write(h.video("Tres.mp4"), format!("100.02 s\n{}\n", hello())).unwrap();
    let job = h.translate(&item, "en").await;
    h.until(&job, Stage::Done).await;
    assert_eq!(h.read("Tres.es.txt"), "Hola a todos.\n");
    assert_eq!(h.read("Tres.en.txt"), "Hi, everybody.\n");

    // TikTok lists what a machine translated among them.
    info["extractor_key"] = "TikTok".into();
    let item = h.save("Cuatro.mp4", &h.publish("d", info), |_| {});
    std::fs::write(h.video("Cuatro.mp4"), format!("100.02 s\n{}\n", hello())).unwrap();
    let job = h.translate(&item, "en").await;
    h.until(&job, Stage::Done).await;
    assert_eq!(h.read("Cuatro.en.txt"), "HOLA A TODOS.\n");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_with_its_text_is_only_translated() {
    let h = harness().with_translator(&["es-en", "en-fr"]);
    let item = h.save("Uno.mp4", &h.publish("a", site(&h)), |_| {});
    let job = h.start(&item).await;
    h.until(&job, Stage::Done).await;
    let asked = h.argv("a").len();
    let fixed = ORIGINAL.replace("todos", "todas");
    std::fs::write(h.video("Uno.es.srt"), &fixed).unwrap();

    let job = h.translate(&item, "en").await;
    h.until(&job, Stage::Done).await;
    assert_eq!(h.read("Uno.en.txt"), "HOLA A TODAS.\n");
    assert_eq!(h.read("Uno.es.srt"), fixed);
    assert_eq!(h.argv("a").len(), asked);
    let mut stages: Vec<Stage> = h.events_of(&job).iter().map(|e| e.stage).collect();
    stages.dedup();
    use Stage::*;
    assert_eq!(stages, [Queued, Translating, Saving, Done]);

    // From the original, not from the translation the catalog opens now.
    assert_eq!(h.opens(&item), Some(h.video("Uno.en.txt")));
    let job = h.translate(&item, "fr").await;
    h.until(&job, Stage::Done).await;
    let argv = h.translator_argv().pop().unwrap();
    assert!(argv.windows(2).any(|w| w == ["--from", "es"]), "{argv:?}");

    // Again to the same one, after another correction: only the translation is in the way.
    std::fs::write(h.video("Uno.es.srt"), ORIGINAL).unwrap();
    let job = h.translate(&item, "en").await;
    let asked = h.until(&job, Stage::Conflict).await;
    assert_eq!(asked.conflicts, ["Uno.en.srt", "Uno.en.txt"]);
    assert_eq!(h.read("Uno.en.txt"), "HOLA A TODAS.\n");
    h.transcripts.resolve(&job.run_id, true).await.unwrap();
    assert_eq!(h.read("Uno.en.txt"), "HOLA A TODOS.\n");

    // The original is what it is: translating its translation back would replace it.
    let job = h.translate(&item, "es").await;
    let ended = h.until(&job, Stage::Error).await;
    assert_eq!(ended.error.unwrap().code, ErrorCode::SameLanguage);
    assert_eq!(h.read("Uno.es.srt"), ORIGINAL);

    // Files with those names that ymd did not make don't count.
    let other = h.save("Otro.mp4", &h.publish("b", site(&h)), |_| {});
    std::fs::write(h.video("Otro.fr.srt"), ORIGINAL).unwrap();
    let job = h.translate(&other, "en").await;
    h.until(&job, Stage::Done).await;
    assert_eq!(h.argv("b").len(), 2);
}

/// Whatever happens to the files, the text to translate is what is said and not a translation.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_original_is_not_mistaken_for_a_translation() {
    let h = harness().with_translator(&["es-en", "en-fr"]);
    let from = |h: &Harness| {
        let argv = h.translator_argv().pop().unwrap();
        let at = argv.iter().position(|a| a == "--from").unwrap();
        argv[at + 1].clone()
    };
    let item = h.save("Uno.mp4", &h.publish("a", site(&h)), |_| {});
    let job = h.translate(&item, "en").await;
    h.until(&job, Stage::Done).await;
    assert_eq!(h.opens(&item), Some(h.video("Uno.en.txt")));

    // Made again, the original is newer than its translation.
    let job = h.start(&item).await;
    h.until(&job, Stage::Conflict).await;
    h.transcripts.resolve(&job.run_id, true).await.unwrap();
    assert_eq!(h.opens(&item), Some(h.video("Uno.es.txt")));
    let job = h.translate(&item, "fr").await;
    h.until(&job, Stage::Done).await;
    assert_eq!(from(&h), "es");
    assert_eq!(h.opens(&item), Some(h.video("Uno.fr.txt")));

    // Without its last translation, the original is still there, with what was corrected.
    let asked = h.argv("a").len();
    let fixed = ORIGINAL.replace("todos", "todas");
    std::fs::write(h.video("Uno.es.srt"), &fixed).unwrap();
    for file in ["Uno.fr.srt", "Uno.fr.txt", "Uno.en.srt", "Uno.en.txt"] {
        std::fs::remove_file(h.video(file)).unwrap();
    }
    assert!(h.item("Uno.mp4").unwrap().transcript);
    let job = h.translate(&item, "en").await;
    h.until(&job, Stage::Done).await;
    assert_eq!(h.read("Uno.en.txt"), "HOLA A TODAS.\n");
    assert_eq!(h.read("Uno.es.srt"), fixed);
    assert_eq!(h.argv("a").len(), asked);

    // A text of the person's with the name of the song is not a transcript.
    let song = |job: &mut Job| job.kind = MediaKind::Audio;
    let item = h.save("Canción.m4a", &h.publish("b", site(&h)), song);
    std::fs::write(h.video("Canción.txt"), "Mis notas.").unwrap();
    for to in ["en", "fr"] {
        let job = h.translate(&item, to).await;
        h.until(&job, Stage::Done).await;
        assert_eq!(h.read(&format!("Canción.{to}.txt")), "HOLA A TODOS.\n");
    }
}

/// Swahili has no model, but its text is there: trying again must not make it again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_language_nobody_translates_is_told_and_nothing_else() {
    let h = harness().with_translator(&["es-en"]);
    let mut info = site(&h);
    info["language"] = "sw".into();
    info["automatic_captions"] = json!({
        "sw-orig": [{"ext": "json3", "url": h.copy("speech.json3")}],
    });
    let item = h.save("Uno.mp4", &h.publish("a", info), |_| {});
    let mut asked = None;
    for _ in 0..2 {
        let job = h.translate(&item, "en").await;
        let ended = h.until(&job, Stage::Error).await;
        assert_eq!(ended.error.unwrap().code, ErrorCode::TranslateFailed);
        assert_eq!(h.read("Uno.sw.srt"), ORIGINAL);
        let times = h.argv("a").len();
        assert_eq!(*asked.get_or_insert(times), times);
    }
    assert!(h.translator_argv().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_person_can_say_the_language() {
    let h = harness_with_transcriber().with_translator(&["es-en", "en-fr"]);
    let item = h.save_speech("Uno.mp4", &hello());
    let job = h.translate_from(&item, Some("es"), "en").await;
    h.until(&job, Stage::Done).await;
    assert_eq!(h.read("Uno.es.txt"), "Hola a todos.\n");
    let from_spanish = |argv: &Vec<String>| argv.windows(2).any(|w| w == ["--from", "es"]);
    assert!(from_spanish(&h.translator_argv()[0]));

    // Also of a text that is there without it.
    let mut info = site(&h);
    info["automatic_captions"] = json!({});
    info["language"] = Value::Null;
    let item = h.save("Dos.mp4", &h.publish("b", info), |_| {});
    std::fs::write(h.video("Dos.mp4"), format!("100.02 s\n{}\n", hello())).unwrap();
    let job = h.start(&item).await;
    h.until(&job, Stage::Done).await;
    assert_eq!(h.read("Dos.txt"), "Hola a todos.\n");
    let asked = h.argv("b").len();
    let job = h.translate_from(&item, Some("es"), "fr").await;
    h.until(&job, Stage::Done).await;
    assert!(from_spanish(&h.translator_argv()[1]));
    assert_eq!(h.read("Dos.fr.txt"), "HOLA A TODOS.\n");
    assert_eq!(h.argv("b").len(), asked);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_text_that_is_in_that_language_is_saved_and_told() {
    let h = harness_with_transcriber().with_translator(&["en-es"]);
    let known = h.save("Uno.mp4", &h.publish("a", site(&h)), |_| {});
    let job = h.translate(&known, "es").await;
    let ended = h.until(&job, Stage::Error).await;
    assert_eq!(ended.error.unwrap().code, ErrorCode::SameLanguage);
    assert_eq!(h.read("Uno.es.srt"), ORIGINAL);
    assert!(h.translator_argv().is_empty());
    // Once it is there, there is nothing to do.
    let job = h.translate(&known, "es").await;
    let ended = h.until(&job, Stage::Error).await;
    assert_eq!(ended.error.unwrap().code, ErrorCode::SameLanguage);

    // Only the text tells it: the site doesn't, and nobody else either.
    let mut info = site(&h);
    info["automatic_captions"] = json!({});
    info["language"] = Value::Null;
    let heard = h.save("Dos.mp4", &h.publish("b", info), |_| {});
    std::fs::write(h.video("Dos.mp4"), format!("100.02 s\n{}\n", hello())).unwrap();
    let job = h.translate(&heard, "en").await;
    let ended = h.until(&job, Stage::Error).await;
    assert_eq!(ended.error.unwrap().code, ErrorCode::SameLanguage);
    assert_eq!(ended.language.as_deref(), Some("en"));
    assert_eq!(h.read("Dos.en.txt"), "Hola a todos.\n");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_the_translator_the_original_is_saved_and_the_rest_waits() {
    let h = harness();
    *h.env.translator.lock().unwrap() = Translator::Missing;
    let item = h.save("Uno.mp4", &h.publish("a", site(&h)), |_| {});
    let job = h.translate(&item, "fr").await;
    let ended = h.until(&job, Stage::Error).await;
    assert_eq!(ended.error.unwrap().code, ErrorCode::TranslatorMissing);
    let missing = ended.missing.unwrap();
    assert_eq!(missing.pairs, ["es-en", "en-fr"]);
    assert!(missing.size > 20_000_000, "{}", missing.size);
    assert_eq!(
        h.transcripts.missing_models(&job.run_id),
        Some(missing.pairs)
    );
    assert_eq!(h.read("Uno.es.srt"), ORIGINAL);
    assert_eq!(h.opens(&item), Some(h.video("Uno.es.txt")));

    // With the program and one of the two, the other one is still missing.
    let h = h.with_translator(&["es-en"]);
    let job = h.translate(&item, "fr").await;
    let ended = h.until(&job, Stage::Error).await;
    let less = ended.missing.unwrap();
    assert_eq!(less.pairs, ["en-fr"]);
    assert!(less.size < missing.size);

    // Trying again doesn't ask the site.
    let h = h.with_translator(&["en-fr"]);
    let asked = h.argv("a").len();
    let job = h.translate(&item, "fr").await;
    h.until(&job, Stage::Done).await;
    assert_eq!(h.argv("a").len(), asked);
    assert_eq!(h.read("Uno.fr.txt"), "HOLA A TODOS.\n");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_translator_that_misbehaves_leaves_the_original() {
    const READY: &str = r#"{"type":"ready","protocol":1,"from":"es","route":["es-en"]}"#;
    const DONE: &str = r#"{"type":"done"}"#;
    let said = |id: usize, text: &str| {
        let line = json!({ "type": "sentence", "id": id, "text": text });
        format!("{READY}\n{line}\n{DONE}")
    };
    let runs = [
        "nonsense".into(),
        READY.replace(":1,", ":2,"),
        READY.replace("\"es\"", "\"../es\""),
        format!("{READY}\n{READY}"),
        format!("{READY}\n{DONE}"),
        DONE.into(),
        said(1, "Hi."),
        format!("{}\nexit 3", said(0, "Hi.")),
        format!("{READY}\nexit 0"),
        format!("{READY}\nhang"),
        r#"{"type":"error","kind":"model","detail":"a model is damaged"}"#.into(),
        r#"{"type":"error","kind":"missing","pairs":["../../es"]}"#.into(),
        r#"{"type":"error","kind":"missing","from":"es","pairs":["fr-en","../es"]}"#.into(),
        format!(r#"{{"type":"error","kind":"{}"}}"#, "Hi".repeat(9_000)),
    ]
    .map(|script| async move {
        let h = harness_with(limits_of(&script)).with_translator(&["es-en"]);
        h.translator_does(&script);
        let item = h.save("Video.mp4", &h.publish("Video", site(&h)), |_| {});
        let job = h.translate(&item, "en").await;
        let ended = h.until(&job, Stage::Error).await;
        let error = ended.error.unwrap();
        assert_eq!(
            error.code,
            ErrorCode::TranslateFailed,
            "{script}: {error:?}"
        );
        assert!(!error.detail.contains("Hola"), "{error:?}");
        assert!(error.detail.len() < 400, "{error:?}");
        assert_eq!(h.read("Video.es.srt"), ORIGINAL, "{script}");
        assert!(!h.files().contains(&"Video.en.txt".into()), "{script}");
        h
    });
    // Trying again only translates.
    let h = futures_util::future::join_all(runs).await.swap_remove(0);
    let (item, asked) = (h.item("Video.mp4").unwrap(), h.argv("Video").len());
    h.translator_does(&said(0, "Hi, everybody."));
    let job = h.translate(&item, "en").await;
    h.until(&job, Stage::Done).await;
    assert_eq!(h.read("Video.en.txt"), "Hi, everybody.\n");
    assert_eq!(h.argv("Video").len(), asked);

    // One sentence that makes no sense is left as it was, and what is in a good one is cleaned.
    let round = "and the world ".repeat(12);
    for (n, (text, want)) in [
        ("", "Hola a todos."),
        (&*round, "Hola a todos."),
        ("<b>Hi</b>,\u{7}\n everybody.", "Hi, everybody."),
    ]
    .into_iter()
    .enumerate()
    {
        h.translator_does(&said(0, text));
        let name = format!("Bien {n}");
        let link = h.publish(&name, site(&h));
        let item = h.save(&format!("{name}.mp4"), &link, |_| {});
        let job = h.translate(&item, "en").await;
        h.until(&job, Stage::Done).await;
        assert_eq!(h.read(&format!("{name}.en.txt")), format!("{want}\n"));
    }
    h.tmp_is_empty().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn canceling_closes_the_translator_and_leaves_nothing() {
    let h = harness().with_translator(&["es-en"]);
    let pid = h.root.join("pid");
    h.translator_does(&format!("pid {}\nhang", pid.to_string_lossy()));
    let item = h.save("Uno.mp4", &h.publish("a", site(&h)), |_| {});
    let job = h.translate(&item, "en").await;
    let started = Instant::now();
    while h.lines("pid").is_empty() {
        assert!(started.elapsed() < TOO_LONG);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(h.transcripts.needs_translator());
    assert!(!h.transcripts.needs_transcriber());
    let canceled = Instant::now();
    h.transcripts.cancel(&job.run_id);
    h.tmp_is_empty().await;
    assert!(canceled.elapsed() < TOO_LONG);
    assert!(!is_running(&pid));
    assert_eq!(h.files(), ["Uno.mp4"]);
    assert!(!h.transcripts.needs_translator());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn files_in_the_way_are_one_question() {
    let h = harness().with_translator(&["es-en"]);
    let item = h.save("Uno.mp4", &h.publish("a", site(&h)), |_| {});
    std::fs::write(h.video("Uno.es.srt"), "mine").unwrap();
    std::fs::write(h.video("Uno.en.txt"), "mine").unwrap();
    let job = h.translate(&item, "en").await;
    let asked = h.until(&job, Stage::Conflict).await;
    assert_eq!(asked.conflicts, ["Uno.es.srt", "Uno.en.txt"]);
    assert_eq!(h.files(), ["Uno.en.txt", "Uno.es.srt", "Uno.mp4"]);
    // The yes is for those two: one that came later is asked about too.
    std::fs::write(h.video("Uno.es.txt"), "mine").unwrap();
    h.transcripts.resolve(&job.run_id, true).await.unwrap();
    let asked = h.transcripts.list().remove(0);
    assert_eq!(asked.stage, Stage::Conflict);
    assert_eq!(asked.conflicts, ["Uno.es.srt", "Uno.es.txt", "Uno.en.txt"]);
    for name in ["Uno.es.srt", "Uno.es.txt", "Uno.en.txt"] {
        assert_eq!(h.read(name), "mine", "{name}");
    }
    h.transcripts.resolve(&job.run_id, true).await.unwrap();
    assert_eq!(h.until(&job, Stage::Done).await.stage, Stage::Done);
    assert_eq!(h.read("Uno.es.srt"), ORIGINAL);
    assert_eq!(h.read("Uno.en.txt"), "HOLA A TODOS.\n");

    // Without the translation the question is about the original, and then it is told.
    *h.env.translator.lock().unwrap() = Translator::Missing;
    let item = h.save("Dos.mp4", &h.publish("b", site(&h)), |_| {});
    std::fs::write(h.video("Dos.es.txt"), "mine").unwrap();
    let job = h.translate(&item, "en").await;
    let asked = h.until(&job, Stage::Conflict).await;
    assert_eq!(asked.conflicts, ["Dos.es.txt"]);
    h.transcripts.resolve(&job.run_id, true).await.unwrap();
    let ended = h.until(&job, Stage::Error).await;
    assert_eq!(ended.error.unwrap().code, ErrorCode::TranslatorMissing);
    assert!(ended.missing.is_some());
    assert_eq!(h.read("Dos.es.txt"), "Hola a todos.\n");
}

/// A translator needs to know where sentences end, and automatic captions may not tell.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn captions_without_punctuation_are_heard_again_to_translate_them() {
    let h = harness_with_transcriber().with_translator(&["es-en"]);
    let word = |n: u64| json!({"tStartMs": n * 1000, "dDurationMs": 1000, "segs": [{"utf8": "hola", "tOffsetMs": 0}]});
    let events: Vec<Value> = (0..90).map(word).collect();
    let speech = json!({ "events": events }).to_string();
    std::fs::write(h.root.join("site/speech.json3"), speech).unwrap();
    let save = |name: &str, script: &str| {
        let item = h.save(name, &h.publish(name, site(&h)), |_| {});
        std::fs::write(h.video(name), format!("100.02 s\n{script}\n")).unwrap();
        item
    };
    let item = save("Uno.mp4", &hello());
    let job = h.translate(&item, "en").await;
    let done = h.until(&job, Stage::Done).await;
    assert_eq!(
        (done.source, done.skipped),
        (Some(TranscriptSource::Local), None)
    );
    assert_eq!(h.read("Uno.en.txt"), "HOLA A TODOS.\n");
    assert_eq!(h.read("Uno.es.txt"), "Hola a todos.\n");

    // To read them they are good enough.
    let item = save("Dos.mp4", &hello());
    let job = h.start(&item).await;
    let done = h.until(&job, Stage::Done).await;
    assert_eq!(done.source, Some(TranscriptSource::AutoCaptions));

    // And to translate them, if the transcriber can't.
    let item = save("Tres.mp4", "exit 3");
    let job = h.translate(&item, "en").await;
    let done = h.until(&job, Stage::Done).await;
    assert_eq!(done.source, Some(TranscriptSource::AutoCaptions));
    assert!(h.read("Tres.en.txt").starts_with("HOLA HOLA"));
}

#[tokio::test]
async fn nothing_is_translated_to_a_language_without_a_model() {
    let h = harness().with_translator(&["es-en"]);
    let item = h.save("Uno.mp4", &h.publish("a", site(&h)), |_| {});
    for to in ["mt", "../en", "english"] {
        let req = TranscribeRequest {
            item_id: item.id,
            language: None,
            use_captions: true,
            translate_to: Some(to.into()),
            video: false,
        };
        assert!(h.transcripts.start(req).await.is_err(), "{to}");
    }
}

// ───────────────────────────── The video ─────────────────────────────

impl Harness {
    /// A video with a picture. `more` are lines for the fake FFmpeg.
    fn save_film(&self, name: &str, more: &str) -> HistoryItem {
        let item = self.save(name, &self.publish(name, site(self)), |_| {});
        self.film(name, more);
        item
    }

    fn film(&self, name: &str, more: &str) {
        std::fs::write(self.video(name), format!("100.02 s\nfilm\n{more}\n")).unwrap();
    }

    /// Asks for the video with its captions in the picture.
    async fn burn(&self, item: &HistoryItem, to: Option<&str>) -> TranscriptJob {
        self.burn_from(item, None, to).await
    }

    async fn burn_from(
        &self,
        item: &HistoryItem,
        language: Option<&str>,
        to: Option<&str>,
    ) -> TranscriptJob {
        let req = TranscribeRequest {
            item_id: item.id,
            language: language.map(String::from),
            use_captions: true,
            translate_to: to.map(String::from),
            video: true,
        };
        self.transcripts.start(req).await.unwrap()
    }

    fn stages(&self, job: &TranscriptJob) -> Vec<Stage> {
        let mut stages: Vec<Stage> = self.events_of(job).iter().map(|e| e.stage).collect();
        stages.dedup();
        stages
    }

    /// Where the fake FFmpeg stops half way, as `slowly` for a video, until it is deleted.
    fn half_way(&self) -> PathBuf {
        self.root.join("half way")
    }

    async fn until_half_way(&self) {
        let started = Instant::now();
        while !self.half_way().exists() {
            assert!(started.elapsed() < TOO_LONG);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// The argv FFmpeg got and the captions it read, which is what the fake one writes.
    fn made(&self, name: &str) -> (Vec<String>, String) {
        let made = self.read(name);
        let (argv, captions) = made.split_once('\n').unwrap();
        (serde_json::from_str(argv).unwrap(), captions.to_string())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_video_gets_its_captions_in_the_picture() {
    let h = harness();
    let slowly = format!("slowly {}", h.half_way().to_string_lossy());
    let item = h.save_film("Año nuevo.mp4", &slowly);
    let whole = h.read("Año nuevo.mp4");
    let job = h.burn(&item, None).await;
    assert!(job.video && !job.only_video);
    h.until_half_way().await;
    let half = h.transcripts.list().remove(0);
    assert_eq!(half.stage, Stage::Burning);
    // The text does not wait for the video, and nothing of the video is there until it is whole.
    assert_eq!(
        h.files(),
        ["Año nuevo.es.srt", "Año nuevo.es.txt", "Año nuevo.mp4"]
    );
    assert_eq!(h.opens(&item), Some(h.video("Año nuevo.es.txt")));
    // Nothing uses the add-ons any more, and it has the turn.
    assert!(!h.transcripts.needs_transcriber() && !h.transcripts.needs_translator());
    let next = h.save("Otro.mp4", &h.publish("b", site(&h)), |_| {});
    let next = h.start(&next).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(h.stages(&next), [Stage::Queued]);

    std::fs::remove_file(h.half_way()).unwrap();
    let done = h.until(&job, Stage::Done).await;
    assert!(done.only_video);
    assert_eq!(done.language.as_deref(), Some("es"));
    use Stage::*;
    assert_eq!(h.stages(&job), [Queued, Captions, Saving, Burning, Done]);
    let shares: Vec<_> = h
        .events_of(&job)
        .iter()
        .filter_map(|e| e.progress)
        .collect();
    assert!(shares.is_sorted() && shares.contains(&0.5), "{shares:?}");

    let (argv, captions) = h.made("Año nuevo (subtítulos es).mp4");
    assert_eq!(captions, ORIGINAL);
    // Any program can read the arguments of another.
    assert!(!argv.concat().contains("Hola"), "{argv:?}");
    assert_eq!(h.read("Año nuevo.mp4"), whole);
    h.until(&next, Stage::Done).await;
    h.tmp_is_empty().await;

    // In English too, and without a language nobody knows.
    h.env.english.store(true, Ordering::SeqCst);
    let item = h.save_film("Uno.mp4", "");
    for name in ["Uno.srt", "Uno.txt"] {
        std::fs::write(h.video(name), ORIGINAL).unwrap();
    }
    let text = h.video("Uno.txt");
    h.env.history.set_transcript(item.id, &text).unwrap();
    let done = h.until(&h.burn(&item, None).await, Stage::Done).await;
    assert_eq!(done.language, None);
    assert_eq!(h.made("Uno (captions).mp4").1, ORIGINAL);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_video_has_the_translation() {
    let h = harness().with_translator(&["es-en", "en-es"]);
    let item = h.save_film("Uno.mp4", "");
    let job = h.burn(&item, Some("en")).await;
    h.until(&job, Stage::Done).await;
    use Stage::*;
    assert_eq!(
        h.stages(&job),
        [Queued, Captions, Translating, Saving, Burning, Done]
    );
    let shouted = ORIGINAL.replace("Hola a todos", "HOLA A TODOS");
    assert_eq!(h.made("Uno (subtítulos en).mp4").1, shouted);
    assert!(!h.files().contains(&"Uno (subtítulos es).mp4".into()));

    // The text it has is translated again, with what was corrected.
    let asked = h.argv("Uno.mp4").len();
    for name in ["Uno.en.srt", "Uno.en.txt", "Uno (subtítulos en).mp4"] {
        std::fs::remove_file(h.video(name)).unwrap();
    }
    std::fs::write(h.video("Uno.es.srt"), ORIGINAL.replace("todos", "todas")).unwrap();
    let job = h.burn(&item, Some("en")).await;
    h.until(&job, Stage::Done).await;
    assert_eq!(h.stages(&job), [Queued, Translating, Saving, Burning, Done]);
    let (_, captions) = h.made("Uno (subtítulos en).mp4");
    assert!(captions.contains("HOLA A TODAS."), "{captions}");
    assert_eq!(h.argv("Uno.mp4").len(), asked);

    // Nothing to translate is no reason to be without the video.
    let translated = h.translator_argv().len();
    let job = h.burn(&item, Some("es")).await;
    h.until(&job, Stage::Done).await;
    assert_eq!(h.stages(&job), [Queued, Burning, Done]);
    assert!(h
        .made("Uno (subtítulos es).mp4")
        .1
        .contains("Hola a todas."));
    let other = h.save_film("Dos.mp4", "");
    h.until(&h.burn(&other, Some("es")).await, Stage::Done)
        .await;
    assert_eq!(h.made("Dos (subtítulos es).mp4").1, ORIGINAL);
    assert_eq!(h.translator_argv().len(), translated);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_with_its_text_only_gets_the_video() {
    let h = harness();
    let item = h.save_film("Uno.mp4", "");
    h.until(&h.start(&item).await, Stage::Done).await;
    let asked = h.argv("Uno.mp4").len();
    let fixed = ORIGINAL.replace("todos", "todas");
    std::fs::write(h.video("Uno.es.srt"), &fixed).unwrap();

    let job = h.burn(&item, None).await;
    let done = h.until(&job, Stage::Done).await;
    use Stage::*;
    assert_eq!(h.stages(&job), [Queued, Burning, Done]);
    // Who opens it has to say which one it is.
    assert_eq!(done.language.as_deref(), Some("es"));
    assert_eq!(h.made("Uno (subtítulos es).mp4").1, fixed);
    assert_eq!(h.argv("Uno.mp4").len(), asked);
    assert_eq!(h.read("Uno.es.srt"), fixed);

    // One that was emptied has nothing to put there.
    std::fs::write(h.video("Uno.es.srt"), "").unwrap();
    std::fs::remove_file(h.video("Uno (subtítulos es).mp4")).unwrap();
    let ended = h.until(&h.burn(&item, None).await, Stage::Error).await;
    assert_eq!(ended.error.unwrap().code, ErrorCode::VideoFailed);

    // In another language it is not that text, and the site is asked.
    let job = h.burn_from(&item, Some("pt"), None).await;
    h.until(&job, Stage::Error).await;
    assert!(h.argv("Uno.mp4").len() > asked);

    // A song has no picture.
    let song = h.save("Canción.m4a", &h.publish("b", site(&h)), |job| {
        job.kind = MediaKind::Audio;
    });
    let job = h.burn(&song, None).await;
    assert!(!job.video);
    h.until(&job, Stage::Done).await;
    assert!(!h.files().iter().any(|name| name.contains("(subtítulos")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn canceling_the_video_leaves_the_text_and_nothing_else() {
    let h = harness();
    let slowly = format!("slowly {}", h.half_way().to_string_lossy());
    let item = h.save_film("Uno.mp4", &slowly);
    let left = ["Uno.es.srt", "Uno.es.txt", "Uno.mp4"];
    let job = h.burn(&item, None).await;
    h.until_half_way().await;
    h.transcripts.cancel(&job.run_id);
    assert_eq!(h.events_of(&job).pop().unwrap().stage, Stage::Canceled);
    // Its folder can only go when FFmpeg is gone.
    h.tmp_is_empty().await;
    assert_eq!(h.files(), left);
    assert!(h.item("Uno.mp4").unwrap().transcript);

    // Also when its entry leaves, and when ymd does.
    for stop in ["quit", "leave"] {
        let h = harness();
        let slowly = format!("slowly {}", h.half_way().to_string_lossy());
        let item = h.save_film("Uno.mp4", &slowly);
        let job = h.burn(&item, None).await;
        h.until_half_way().await;
        if stop == "quit" {
            h.transcripts.shutdown().await;
        } else {
            h.env.history.delete(item.id).unwrap();
            h.transcripts.forget_gone();
        }
        assert_eq!(h.events_of(&job).pop().unwrap().stage, Stage::Canceled);
        h.tmp_is_empty().await;
        assert_eq!(h.files(), left, "{stop}");
    }
}

/// Once the text is being written it is too late for it, and not for the video.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn canceling_while_the_text_is_written_leaves_out_the_video() {
    let h = harness();
    let item = h.save_film("Uno.mp4", "");
    std::fs::write(h.video("Uno.es.txt"), "mine").unwrap();
    let job = h.burn(&item, None).await;
    h.until(&job, Stage::Conflict).await;
    let mut answer = std::pin::pin!(h.transcripts.resolve(&job.run_id, true));
    tokio::select! {
        biased;
        ended = &mut answer => ended.unwrap(),
        () = std::future::ready(()) => {
            h.transcripts.cancel(&job.run_id);
            answer.await.unwrap();
        }
    }
    h.until(&job, Stage::Canceled).await;
    assert!(h.transcripts.list().is_empty());
    assert_eq!(h.read("Uno.es.txt"), "Hola a todos.\n");
    assert_eq!(h.files(), ["Uno.es.srt", "Uno.es.txt", "Uno.mp4"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_video_that_fails_leaves_the_text_and_is_tried_alone() {
    let h = harness().with_translator(&["es-en"]);
    let item = h.save_film("Uno.mp4", "unsavable Conversion failed!");
    let job = h.burn(&item, Some("en")).await;
    let ended = h.until(&job, Stage::Error).await;
    assert!(ended.only_video);
    let error = ended.error.unwrap();
    assert_eq!(error.code, ErrorCode::VideoFailed);
    assert_eq!(error.detail, "FFmpeg: Conversion failed!");
    let texts = ["Uno.en.srt", "Uno.en.txt", "Uno.es.srt", "Uno.es.txt"];
    assert_eq!(h.files(), [&texts[..], &["Uno.mp4"]].concat());
    h.tmp_is_empty().await;

    // Neither the site nor the translator, and the translation can be corrected meanwhile.
    let (asked, translated) = (h.argv("Uno.mp4").len(), h.translator_argv().len());
    let fixed = h.read("Uno.en.srt").replace("TODOS", "TODAS");
    std::fs::write(h.video("Uno.en.srt"), &fixed).unwrap();
    h.film("Uno.mp4", "unsavable No space left on device");
    // The store sends the language that was found out.
    let job = h.burn_from(&item, Some("es"), Some("en")).await;
    let ended = h.until(&job, Stage::Error).await;
    assert_eq!(ended.error.unwrap().code, ErrorCode::DiskFull);
    h.film("Uno.mp4", "");
    let job = h.burn_from(&item, Some("es"), Some("en")).await;
    h.until(&job, Stage::Done).await;
    use Stage::*;
    assert_eq!(h.stages(&job), [Queued, Burning, Done]);
    assert_eq!(h.made("Uno (subtítulos en).mp4").1, fixed);
    assert_eq!(h.argv("Uno.mp4").len(), asked);
    assert_eq!(h.translator_argv().len(), translated);

    // What was left is not for somebody who asks for something else.
    let item = h.save_film("Dos.mp4", "unsavable Conversion failed!");
    h.until(&h.burn(&item, Some("en")).await, Stage::Error)
        .await;
    h.film("Dos.mp4", "");
    h.until(&h.burn(&item, None).await, Stage::Done).await;
    assert_eq!(h.made("Dos (subtítulos es).mp4").1, ORIGINAL);

    // Without a picture there is nothing to put them in.
    let item = h.save("Tres.mp4", &h.publish("c", site(&h)), |_| {});
    let ended = h.until(&h.burn(&item, None).await, Stage::Error).await;
    assert_eq!(ended.error.unwrap().code, ErrorCode::VideoFailed);
    assert!(h.item("Tres.mp4").unwrap().transcript);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_video_in_the_way_is_asked_about_before_working() {
    let h = harness();
    let name = "Uno (subtítulos es).mp4";
    let item = h.save_film("Uno.mp4", "");
    std::fs::write(h.video(name), "mine").unwrap();
    // Nobody knows its language until the text is there, which is saved all the same.
    let job = h.burn(&item, None).await;
    let asked = h.until(&job, Stage::Conflict).await;
    assert_eq!(asked.conflicts, [name]);
    assert!(asked.only_video);
    assert_eq!(h.opens(&item), Some(h.video("Uno.es.txt")));
    h.transcripts.resolve(&job.run_id, false).await.unwrap();
    h.until(&job, Stage::Canceled).await;
    assert_eq!(h.files(), [name, "Uno.es.srt", "Uno.es.txt", "Uno.mp4"]);

    // Now it is known, and the question does not wait for who has the turn.
    let slowly = format!("slowly {}", h.half_way().to_string_lossy());
    let other = h.save_film("Dos.mp4", &slowly);
    let working = h.burn(&other, None).await;
    h.until_half_way().await;
    let job = h.burn(&item, None).await;
    h.until(&job, Stage::Conflict).await;
    assert_eq!(h.read(name), "mine");
    h.transcripts.resolve(&job.run_id, true).await.unwrap();
    assert_eq!(h.transcripts.job(&job.run_id).unwrap().stage, Stage::Queued);
    // One that appears in the meantime is asked about at the end.
    let late = "Dos (subtítulos es).mp4";
    std::fs::write(h.video(late), "mine").unwrap();
    std::fs::remove_file(h.half_way()).unwrap();
    let asked = h.until(&working, Stage::Conflict).await;
    assert_eq!(asked.conflicts, [late]);
    h.until(&job, Stage::Done).await;
    assert_eq!(h.made(name).1, ORIGINAL);
    assert_eq!(h.read(late), "mine");
    h.film("Dos.mp4", "");
    h.transcripts.resolve(&working.run_id, true).await.unwrap();
    h.until(&working, Stage::Done).await;
    assert_eq!(h.made(late).1, ORIGINAL);
    h.tmp_is_empty().await;
}

/// F11. The video would take the place of another one that the person has in the catalog.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_result_never_takes_the_place_of_an_entry() {
    let h = harness();
    let name = "Uno (subtítulos es).mp4";
    let item = h.save_film("Uno.mp4", "");
    let theirs = h.save_film(name, "theirs");
    let body = h.read(name);
    let refused = async |job: &TranscriptJob| {
        let failed = h.until(job, Stage::Error).await;
        assert_eq!(failed.error.unwrap().code, ErrorCode::InCatalog);
        assert_eq!(failed.conflicts, [name]);
        assert_eq!(h.read(name), body);
        failed.only_video
    };
    // Its name is known from the start.
    let job = h.burn_from(&item, Some("es"), None).await;
    assert!(!refused(&job).await);
    assert_eq!(h.stages(&job), [Stage::Queued, Stage::Error]);
    assert_eq!(h.files(), [name, "Uno.mp4"]);

    // Or once the text is there, which stays. The question about a text says nothing of the video.
    std::fs::write(h.video("Uno.es.txt"), "mine").unwrap();
    let job = h.burn(&item, None).await;
    let asked = h.until(&job, Stage::Conflict).await;
    assert_eq!(asked.conflicts, ["Uno.es.txt"]);
    h.transcripts.resolve(&job.run_id, true).await.unwrap();
    assert!(refused(&job).await);
    assert_eq!(h.read("Uno.es.srt"), ORIGINAL);

    // It gets in the catalog later than the yes.
    h.env.history.delete(theirs.id).unwrap();
    let slowly = format!("slowly {}", h.half_way().to_string_lossy());
    h.film("Uno.mp4", &slowly);
    let job = h.burn(&item, None).await;
    h.until(&job, Stage::Conflict).await;
    h.transcripts.resolve(&job.run_id, true).await.unwrap();
    h.until_half_way().await;
    h.save_film(name, "theirs");
    std::fs::remove_file(h.half_way()).unwrap();
    assert!(refused(&job).await);
    h.tmp_is_empty().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_video_and_its_text_are_one_question() {
    let h = harness();
    let all = ["Uno.es.srt", "Uno.es.txt", "Uno (subtítulos es).mp4"];
    // With the language that is spoken, all the names are known from the start.
    let item = h.save_film("Uno.mp4", "");
    for name in all {
        std::fs::write(h.video(name), "mine").unwrap();
    }
    let job = h.burn_from(&item, Some("es"), None).await;
    let asked = h.until(&job, Stage::Conflict).await;
    assert_eq!(asked.conflicts, all);
    assert!(h.argv("Uno.mp4").is_empty(), "before asking the site");
    h.transcripts.resolve(&job.run_id, true).await.unwrap();
    h.until(&job, Stage::Done).await;
    assert_eq!(h.read("Uno.es.srt"), ORIGINAL);
    assert_eq!(h.made("Uno (subtítulos es).mp4").1, ORIGINAL);

    // Without it, once the text is there.
    let item = h.save_film("Dos.mp4", "");
    let all = all.map(|name| name.replace("Uno", "Dos"));
    for name in &all {
        std::fs::write(h.video(name), "mine").unwrap();
    }
    let job = h.burn(&item, None).await;
    let asked = h.until(&job, Stage::Conflict).await;
    assert_eq!(asked.conflicts, all);
    assert!(!asked.only_video);
    h.transcripts.resolve(&job.run_id, true).await.unwrap();
    h.until(&job, Stage::Done).await;
    assert_eq!(h.read("Dos.es.txt"), "Hola a todos.\n");
    assert_eq!(h.made("Dos (subtítulos es).mp4").1, ORIGINAL);
}

/// It is not the video those captions are for any more.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_video_that_changes_while_it_works_is_left_as_it_is() {
    let h = harness();
    let slowly = format!("slowly {}", h.half_way().to_string_lossy());
    let item = h.save_film("Uno.mp4", &slowly);
    let job = h.burn(&item, None).await;
    h.until_half_way().await;
    h.film("Uno.mp4", "another one");
    std::fs::remove_file(h.half_way()).unwrap();
    let ended = h.until(&job, Stage::Error).await;
    assert_eq!(ended.error.unwrap().code, ErrorCode::FileChanged);
    assert!(ended.only_video);
    assert_eq!(h.files(), ["Uno.es.srt", "Uno.es.txt", "Uno.mp4"]);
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
        let made = std::process::Command::new(ffmpeg.join(ymd_core::paths::exe_name("ffmpeg")))
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg(format!("color=s=64x64:r=10:d={}", total as f64 / 1000.0))
            .args(["-itsoffset", before, "-f", "lavfi", "-i"])
            .arg(format!("sine=f=440:r=16000:d={long}"))
            .args(["-af", filter, "-c:a", "aac"])
            .arg(&file)
            .status();
        assert!(made.unwrap().success());
        let never = std::future::pending();
        ymd_core::addon::media::samples(
            &file,
            &pcm,
            total,
            &ymd_core::transcribe::AUDIO,
            &tools,
            never,
        )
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
/// `YMD_TEST_YTDLP=/path/to/yt-dlp cargo test -p ymd-core --features test-support --test transcripts -- --ignored --nocapture`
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
