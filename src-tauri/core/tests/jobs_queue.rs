//! `JobManager` end to end against `fake-ytdlp` (see `tests/support/fake_ytdlp.rs`).
//! Each test picks its scenario through the URL (`fake://<scenario>`), so tests run in parallel.
#![cfg(feature = "test-support")]

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ymd_core::deps::Tools;
use ymd_core::history::albums::{AlbumName, Placed};
use ymd_core::history::History;
use ymd_core::jobs::{self, JobEnv, JobManager, EMIT_INTERVAL};
use ymd_core::model::{
    AlbumChoice, Clip, CommandError, EnqueueRequest, ErrorCode, HistoryItem, HistoryQuery, Job,
    JobId, JobStage, PendingJob, Preset, Settings, VideoContainer,
};
use ymd_core::process::PIPE_GRACE;
use ymd_core::tmp;
use ymd_core::ytdlp::progress::SavedFile;

#[path = "support/folder.rs"]
mod folder;
#[path = "support/process.rs"]
mod process;
use process::{is_alive, kill};

const FAKE: &str = env!("CARGO_BIN_EXE_fake-ytdlp");

/// Told of each announcement just before it goes out: a job, or `None` for the schedule.
type Announcing = Arc<dyn Fn(Option<&Job>) + Send + Sync>;

struct FakeEnv {
    settings: Mutex<Settings>,
    tools: Tools,
    tmp: PathBuf,
    archive: PathBuf,
    first_seq: u64,
    events: Mutex<Vec<(Instant, Job)>>,
    /// Every `saved` call: the job, the preset id and the file.
    saved: Mutex<Vec<(Job, String, SavedFile)>>,
    /// Canonical cookies.txt handed over as `--cookies` (cookie source "file").
    cookies: Mutex<Option<PathBuf>>,
    /// Every `schedule_changed` payload, in order.
    schedules: Mutex<Vec<Option<String>>>,
    /// Real history database (on disk) holding the pending rows.
    history: Arc<History>,
    /// Ids reported through `JobEnv::removed` (evicted finished jobs).
    removed: Mutex<Vec<JobId>>,
    /// How long `auth_args` takes (a keychain waiting to be unlocked).
    slow_auth: Mutex<Option<Duration>>,
    /// When the last slow `auth_args` began and ended.
    auth_call: Mutex<Option<(Instant, Instant)>>,
    announcing: Mutex<Option<Announcing>>,
    /// Nothing more fits in the catalog.
    catalog_full: Mutex<bool>,
}

impl FakeEnv {
    fn announce(&self, job: Option<&Job>) {
        let announcing = self.announcing.lock().unwrap().clone();
        if let Some(told) = announcing {
            told(job);
        }
    }
}

impl JobEnv for FakeEnv {
    fn settings(&self) -> Arc<Settings> {
        Arc::new(self.settings.lock().unwrap().clone())
    }
    fn tools(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Tools> + Send + '_>> {
        Box::pin(async move { self.tools.clone() })
    }
    fn auth_args(&self, req: &EnqueueRequest) -> Vec<String> {
        // Lets a test crash the job runner mid-job (panic safety).
        assert!(req.url != "fake://panic", "fake env panics on purpose");
        if let Some(wait) = *self.slow_auth.lock().unwrap() {
            let from = Instant::now();
            std::thread::sleep(wait);
            *self.auth_call.lock().unwrap() = Some((from, Instant::now()));
        }
        let mut args: Vec<String> = match &req.video_password {
            Some(p) => vec!["--video-password".into(), p.clone()],
            None => vec![],
        };
        if let Some(c) = self.cookies.lock().unwrap().as_ref() {
            args.push("--cookies".into());
            args.push(c.to_string_lossy().into_owned());
        }
        args
    }
    fn tmp_dir(&self) -> PathBuf {
        self.tmp.clone()
    }
    fn archive_file(&self) -> PathBuf {
        self.archive.clone()
    }
    fn emit(&self, job: &Job) {
        self.announce(Some(job));
        self.events
            .lock()
            .unwrap()
            .push((Instant::now(), job.clone()));
    }
    fn is_filed(&self, path: &str) -> bool {
        self.history.has_file(path).unwrap()
    }
    fn saved(
        &self,
        job: &Job,
        preset: &Preset,
        file: &SavedFile,
        album: Option<&AlbumChoice>,
    ) -> anyhow::Result<Placed> {
        if *self.catalog_full.lock().unwrap() {
            anyhow::bail!("database or disk is full");
        }
        self.saved
            .lock()
            .unwrap()
            .push((job.clone(), preset.id.clone(), file.clone()));
        self.history.record_in(job, preset, file, album)
    }
    fn first_seq(&self) -> u64 {
        self.first_seq
    }
    fn schedule_changed(&self, start_at: Option<&str>) {
        self.announce(None);
        self.schedules
            .lock()
            .unwrap()
            .push(start_at.map(String::from));
    }
    fn pending_save(&self, pending: &PendingJob) {
        self.history.pending_save(pending).unwrap();
    }
    fn pending_delete(&self, id: &JobId) {
        self.history.pending_delete(id).unwrap();
    }
    fn removed(&self, id: &JobId) {
        self.removed.lock().unwrap().push(*id);
    }
}

fn settings(root: &Path, concurrency: u32) -> Settings {
    let video = |id: &str, h: u32| {
        serde_json::json!({
            "id": id, "name": id, "kind": "video",
            "video": {"maxHeight": h, "container": "mp4"},
            "audio": {"format": "best", "quality": "0"},
            "postprocess": {"embedThumbnail": true, "embedMetadata": true, "embedSubs": false,
                            "subLangs": "", "sponsorblockRemove": []},
            "outputDir": null, "builtin": true
        })
    };
    serde_json::from_value(serde_json::json!({
        "language": "system",
        "theme": {"mode": "system", "accent": null, "density": "comfortable", "radius": "soft", "fontScale": 1.0},
        "videoDir": root.join("Videos"), "audioDir": root.join("Music"),
        "askEachTime": false, "filenameTemplate": "%(title)s [%(id)s].%(ext)s",
        "concurrency": concurrency, "binDir": null, "ytdlpChannel": "nightly", "autoUpdate": true,
        "useDownloadArchive": false, "useAria2c": false, "cookies": {"kind": "none"},
        "presets": [
            video("mp4-1080", 1080),
            {
                "id": "mp3-320", "name": "MP3 320", "kind": "audio",
                "video": {"maxHeight": null, "container": "any"},
                "audio": {"format": "mp3", "quality": "320K"},
                "postprocess": {"embedThumbnail": true, "embedMetadata": true, "embedSubs": false,
                                "subLangs": "", "sponsorblockRemove": []},
                "outputDir": null, "builtin": true
            }
        ],
        "defaultPresetId": "mp4-1080", "onboarded": true
    }))
    .unwrap()
}

struct Harness {
    root: PathBuf,
    env: Arc<FakeEnv>,
    jobs: Arc<JobManager>,
}

fn harness_with(concurrency: u32, ytdlp: Option<PathBuf>) -> Harness {
    harness_of(
        concurrency,
        Tools {
            ytdlp,
            ..Tools::default()
        },
    )
}

fn harness_of(concurrency: u32, tools: Tools) -> Harness {
    let root = folder::new();
    let env = Arc::new(FakeEnv {
        settings: Mutex::new(settings(&root, concurrency)),
        tools,
        tmp: root.join("tmp"),
        archive: root.join("archive.txt"),
        first_seq: 41,
        events: Mutex::new(vec![]),
        saved: Mutex::new(vec![]),
        cookies: Mutex::new(None),
        schedules: Mutex::new(vec![]),
        history: Arc::new(History::open(&root.join("history.sqlite3")).unwrap()),
        removed: Mutex::new(vec![]),
        slow_auth: Mutex::new(None),
        auth_call: Mutex::new(None),
        announcing: Mutex::new(None),
        catalog_full: Mutex::new(false),
    });
    let jobs = JobManager::new(env.clone());
    Harness { root, env, jobs }
}

fn harness(concurrency: u32) -> Harness {
    harness_with(concurrency, Some(FAKE.into()))
}

fn req(url: &str, preset: &str) -> EnqueueRequest {
    EnqueueRequest {
        url: url.into(),
        preset_id: preset.into(),
        playlist_items: None,
        output_dir: None,
        video_password: None,
        twofactor: None,
        title: None,
        thumbnail: None,
        clip: None,
        album: None,
    }
}

impl Harness {
    /// The next session, with what this one left.
    fn reopened(self) -> Self {
        let jobs = JobManager::new(self.env.clone());
        Self { jobs, ..self }
    }

    /// The catalog, oldest entry first.
    fn catalog(&self) -> Vec<HistoryItem> {
        let all = HistoryQuery {
            search: None,
            kind: None,
            album: None,
            limit: 500,
            offset: 0,
        };
        let mut items = self.env.history.query(&all).unwrap().items;
        items.sort_by_key(|i| i.id);
        items
    }

    async fn job(&self, id: &JobId) -> Job {
        self.jobs
            .list()
            .into_iter()
            .find(|j| j.id == *id)
            .expect("job listed")
    }

    async fn wait<F: Fn(&[Job]) -> bool>(&self, what: &str, pred: F) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let jobs = self.jobs.list();
            if pred(&jobs) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {what}: {jobs:#?}"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn wait_terminal(&self, id: &JobId) -> Job {
        self.wait("terminal", |jobs| {
            jobs.iter().any(|j| j.id == *id && j.stage.is_terminal())
        })
        .await;
        self.job(id).await
    }

    fn events_of(&self, id: &JobId) -> Vec<(Instant, Job)> {
        self.env
            .events
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, j)| j.id == *id)
            .cloned()
            .collect()
    }

    /// Highest number of jobs simultaneously running, replaying emissions in order.
    fn max_running(&self) -> usize {
        let mut stages: HashMap<JobId, JobStage> = HashMap::new();
        let mut max = 0;
        for (_, j) in self.env.events.lock().unwrap().iter() {
            stages.insert(j.id, j.stage);
            let running = stages
                .values()
                .filter(|s| !s.is_terminal() && **s != JobStage::Queued)
                .count();
            max = max.max(running);
        }
        max
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn success_video_reaches_done_with_file() {
    let h = harness(3);
    let job = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    assert_eq!(job.stage, JobStage::Queued);
    assert_eq!(job.seq, 41, "seq starts at env.first_seq()");
    assert_eq!(job.output_dir, h.root.join("Videos").to_string_lossy());

    let done = h.wait_terminal(&job.id).await;
    assert_eq!(done.stage, JobStage::Done, "{done:#?}");
    assert_eq!(done.progress, 1.0);
    assert_eq!(done.title.as_deref(), Some("Fake Video"));
    assert!(done.finished_at.is_some() && done.error.is_none());
    let file = PathBuf::from(done.filepath.clone().expect("filepath"));
    assert!(file.exists(), "{file:?}");
    assert_eq!(h.jobs.file_of(&job.id), done.filepath);
    assert_eq!(
        file,
        h.root.join("Videos").join("Fake Video [dQw4w9WgXcQ].mp4")
    );
    assert!(
        !h.root.join("tmp").join(job.id.to_string()).exists(),
        "tmp dir removed"
    );

    let saved = h.env.saved.lock().unwrap().clone();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].0.id, job.id);
    assert_eq!(saved[0].1, "mp4-1080");
    assert_eq!(Some(&saved[0].2.path), done.filepath.as_ref());
    assert_eq!(saved[0].2.video_id.as_deref(), Some("dQw4w9WgXcQ"));
    // One video keeps the link the user gave.
    assert_eq!(h.catalog()[0].url.as_deref(), Some("fake://success"));

    let stages: Vec<JobStage> = h.events_of(&job.id).iter().map(|(_, j)| j.stage).collect();
    assert_eq!(stages.first(), Some(&JobStage::Queued));
    assert!(stages.contains(&JobStage::Downloading));
    assert!(stages.contains(&JobStage::Merging));
    assert_eq!(stages.last(), Some(&JobStage::Done));
    assert_eq!(stages.iter().filter(|s| **s == JobStage::Done).count(), 1);

    let second = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    assert_eq!(second.seq, 42);
    h.wait_terminal(&second.id).await;
}

/// yt-dlp writes each of these characters with six, so their line is much longer than the title.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_very_long_title_reaches_the_catalog() {
    let h = harness(1);
    // No file can have a name that long.
    h.env.settings.lock().unwrap().filename_template = "%(id)s.%(ext)s".into();
    let job = h.start("fake://titled/2000", "mp4-1080").await;
    let done = h.wait_terminal(&job.id).await;
    assert_eq!(done.stage, JobStage::Done, "{:?}", done.error);
    let title = "漢".repeat(2000);
    assert!(done.title.as_ref() == Some(&title), "the row has its title");
    let catalog = h.catalog();
    assert_eq!(catalog.len(), 1);
    assert!(catalog[0].title == title && catalog[0].exists);
    assert_eq!(done.filepath.as_ref(), Some(&catalog[0].filepath));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn audio_and_output_dir_override() {
    let h = harness(2);
    let mut r = req("fake://success", "mp3-320");
    let custom = h.root.join("custom out");
    r.output_dir = Some(custom.to_string_lossy().into_owned());
    let job = h.jobs.enqueue(r).await.unwrap();
    let done = h.wait_terminal(&job.id).await;
    assert_eq!(done.stage, JobStage::Done, "{done:#?}");
    let file = PathBuf::from(done.filepath.unwrap());
    assert_eq!(file, custom.join("Fake Video [dQw4w9WgXcQ].mp3"));
    assert!(file.exists());
    assert!(h
        .events_of(&job.id)
        .iter()
        .any(|(_, j)| j.stage == JobStage::Postprocessing));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn playlist_goes_to_its_folder() {
    let h = harness(2);
    let mut r = req("fake://playlist", "mp3-320");
    r.playlist_items = Some(vec![2, 5, 9]);
    let job = h.jobs.enqueue(r).await.unwrap();
    let done = h.wait_terminal(&job.id).await;
    assert_eq!(done.stage, JobStage::Done, "{done:#?}");
    assert_eq!(
        (done.playlist_index, done.playlist_count),
        (Some(3), Some(3))
    );
    let folder = h.root.join("Music").join("Fake Playlist");
    for (i, n) in [(2, "02"), (5, "05"), (9, "09")] {
        let f = folder.join(format!("{n} - Fake Item {i} [fakeid{i:05}].mp3"));
        assert!(f.exists(), "{f:?}");
    }
    assert_eq!(
        PathBuf::from(done.filepath.unwrap()),
        folder.join("09 - Fake Item 9 [fakeid00009].mp3")
    );
    let items: Vec<_> = h
        .events_of(&job.id)
        .iter()
        .filter_map(|(_, j)| j.playlist_index)
        .collect();
    assert!(items.contains(&1) && items.contains(&2) && items.contains(&3));

    // Each file has its own entry, with its own link and the playlist's number.
    let entries: Vec<_> = h
        .catalog()
        .into_iter()
        .map(|i| (i.title, i.url, i.seq, i.exists))
        .collect();
    let entry = |n: u32| {
        (
            format!("Fake Item {n}"),
            Some(format!("https://www.youtube.com/watch?v=fakeid{n:05}")),
            Some(done.seq),
            true,
        )
    };
    assert_eq!(entries, [entry(2), entry(5), entry(9)]);
}

/// One unavailable video fails the job, but what was saved is in the catalog; trying again does
/// not repeat it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_playlist_that_fails_keeps_the_files_it_saved() {
    let h = harness(1);
    let mut r = req("fake://playlist-fail", "mp3-320");
    r.playlist_items = Some(vec![]);
    let job = h.jobs.enqueue(r).await.unwrap();
    let failed = h.wait_terminal(&job.id).await;
    assert_eq!(failed.stage, JobStage::Error, "{failed:#?}");
    let titles = || -> Vec<String> { h.catalog().into_iter().map(|i| i.title).collect() };
    assert_eq!(titles(), ["Fake Item 1", "Fake Item 3"]);

    let again = h.jobs.retry(&job.id).await.unwrap();
    h.wait_terminal(&again.id).await;
    assert_eq!(titles(), ["Fake Item 1", "Fake Item 3"]);
    assert!(h.catalog().iter().all(|i| i.seq == Some(again.seq)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_playlist_canceled_halfway_keeps_the_files_it_saved() {
    let h = harness(1);
    // It stays in the second item until it is killed.
    let mut r = req("fake://playlist-hang", "mp3-320");
    r.playlist_items = Some(vec![]);
    let job = h.jobs.enqueue(r).await.unwrap();
    h.second_item(&job.id).await;
    h.jobs.cancel(&job.id).await.unwrap();
    assert_eq!(h.wait_terminal(&job.id).await.stage, JobStage::Canceled);
    let titles: Vec<_> = h.catalog().into_iter().map(|i| i.title).collect();
    assert_eq!(titles, ["Fake Item 1"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrency_limit_is_respected() {
    let h = harness(2);
    // Held until all five are in: on a slow machine the first would finish before the last arrives.
    h.jobs
        .set_start_at(Some(chrono::Utc::now() + chrono::Duration::hours(1)));
    let mut ids = vec![];
    for _ in 0..5 {
        ids.push(
            h.jobs
                .enqueue(req("fake://slow/15", "mp3-320"))
                .await
                .unwrap()
                .id,
        );
    }
    assert_eq!(h.jobs.active_count(), 5);
    h.jobs.set_start_at(None);
    for id in &ids {
        assert_eq!(h.wait_terminal(id).await.stage, JobStage::Done);
    }
    assert_eq!(h.max_running(), 2);
    assert_eq!(h.env.saved.lock().unwrap().len(), 5);
    assert_eq!(h.jobs.active_count(), 0);
    // FIFO: jobs start in enqueue order.
    let starts: Vec<JobId> = {
        let ev = h.env.events.lock().unwrap();
        let mut seen = vec![];
        for (_, j) in ev.iter() {
            if j.stage == JobStage::Downloading && !seen.contains(&j.id) {
                seen.push(j.id);
            }
        }
        seen
    };
    assert_eq!(starts, ids);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn raising_concurrency_starts_queued_jobs() {
    let h = harness(1);
    let mut ids = vec![];
    for _ in 0..3 {
        ids.push(
            h.jobs
                .enqueue(req("fake://slow/40", "mp3-320"))
                .await
                .unwrap()
                .id,
        );
    }
    h.wait("first running", |jobs| {
        jobs.iter().filter(|j| j.stage == JobStage::Queued).count() == 2
            && jobs.iter().any(|j| j.stage == JobStage::Downloading)
    })
    .await;
    h.jobs.set_concurrency(3);
    h.wait("all running", |jobs| {
        jobs.iter().all(|j| j.stage != JobStage::Queued)
    })
    .await;
    for id in &ids {
        assert_eq!(h.wait_terminal(id).await.stage, JobStage::Done);
    }
    assert_eq!(h.max_running(), 3);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_kills_tree_and_cleans_tmp() {
    let h = harness(2);
    let job = h
        .jobs
        .enqueue(req("fake://hang", "mp4-1080"))
        .await
        .unwrap();
    let tmp = h.root.join("tmp").join(job.id.to_string());
    let pids_file = tmp.join("pids.txt");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !pids_file.exists() {
        assert!(Instant::now() < deadline, "fake never started");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    let pids: Vec<u32> = std::fs::read_to_string(&pids_file)
        .unwrap()
        .split_whitespace()
        .map(|p| p.parse().unwrap())
        .collect();
    assert_eq!(pids.len(), 2);
    assert!(pids.iter().all(|p| is_alive(*p)));
    assert!(std::fs::read_dir(&tmp).unwrap().any(|e| e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .ends_with(".part")));
    assert_eq!(h.job(&job.id).await.stage, JobStage::Downloading);

    h.jobs.cancel(&job.id).await.unwrap();
    let j = h.wait_terminal(&job.id).await;
    assert_eq!(j.stage, JobStage::Canceled);
    assert!(j.error.is_none() && j.filepath.is_none());
    assert!(!tmp.exists(), "tmp dir removed");
    wait_gone(&pids).await;
    assert!(h.env.saved.lock().unwrap().is_empty());
    assert_eq!(h.jobs.file_of(&job.id), None, "nothing was saved");
    // Cancelling again is a no-op; unknown ids are errors.
    h.jobs.cancel(&job.id).await.unwrap();
    assert!(h.jobs.cancel(&JobId::new_v4()).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_queued_job_never_starts() {
    let h = harness(1);
    let running = h
        .jobs
        .enqueue(req("fake://hang", "mp4-1080"))
        .await
        .unwrap();
    let queued = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    h.jobs.cancel(&queued.id).await.unwrap();
    assert_eq!(h.job(&queued.id).await.stage, JobStage::Canceled);
    h.jobs.cancel(&running.id).await.unwrap();
    assert_eq!(h.wait_terminal(&running.id).await.stage, JobStage::Canceled);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let stages: Vec<_> = h
        .events_of(&queued.id)
        .iter()
        .map(|(_, j)| j.stage)
        .collect();
    assert_eq!(stages, [JobStage::Queued, JobStage::Canceled]);
}

/// It is what people copy to report it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_error_of_a_download_does_not_say_whose_it_is() {
    let h = harness(1);
    let job = h.jobs.enqueue(req("fake://error/home_denied", "mp4-1080"));
    let failed = h.wait_terminal(&job.await.unwrap().id).await.error.unwrap();
    assert_eq!(failed.code, ErrorCode::PermissionDenied);
    let shown = r"Permission denied: '~\\Videos\\clip.mp4.part'";
    assert!(failed.detail.ends_with(shown), "{}", failed.detail);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn errors_are_classified() {
    let h = harness(4);
    let cases = [
        ("bot_check", ErrorCode::BotCheck),
        ("ffmpeg_missing", ErrorCode::FfmpegMissing),
        ("cookies_locked", ErrorCode::CookiesLocked),
        ("network", ErrorCode::Network),
    ];
    let mut ids = vec![];
    for (fixture, _) in cases {
        let url = format!("fake://error/{fixture}");
        ids.push(h.jobs.enqueue(req(&url, "mp4-1080")).await.unwrap().id);
    }
    for (id, (fixture, code)) in ids.iter().zip(cases) {
        let j = h.wait_terminal(id).await;
        assert_eq!(j.stage, JobStage::Error, "{fixture}");
        let err = j.error.expect("error set");
        assert_eq!(err.code, code, "{fixture}: {}", err.detail);
        assert!(err.detail.starts_with("ERROR:"), "{}", err.detail);
        assert!(!h.root.join("tmp").join(id.to_string()).exists());
    }
    assert!(h.env.saved.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn missing_binary_and_unknown_preset() {
    let h = harness_with(2, None);
    let j = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    let j = h.wait_terminal(&j.id).await;
    assert_eq!(j.error.unwrap().code, ErrorCode::BinaryMissing);

    let h = harness_with(2, Some(h.root.join("does-not-exist").join("yt-dlp.exe")));
    let j = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    let j = h.wait_terminal(&j.id).await;
    assert_eq!(j.error.unwrap().code, ErrorCode::BinaryMissing);

    let err = h
        .jobs
        .enqueue(req("fake://success", "nope"))
        .await
        .unwrap_err();
    let ce: CommandError = err.downcast().unwrap();
    assert!(ce.detail.contains("unknown preset"));
    assert!(h.jobs.enqueue(req("   ", "mp4-1080")).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn retry_remove_and_clear() {
    let h = harness(2);
    // A job given a video password forgets it when it ends: retrying it asks for the link again.
    let mut r = req("fake://error/network", "mp4-1080");
    r.video_password = Some("s3cret".into());
    let secret = h.jobs.enqueue(r).await.unwrap();
    assert_eq!(h.wait_terminal(&secret.id).await.stage, JobStage::Error);
    let err = h.jobs.retry(&secret.id).await.unwrap_err();
    let ce: CommandError = err.downcast().unwrap();
    assert_eq!(ce.code, ErrorCode::LoginRequired);
    h.jobs.remove(&secret.id).await.unwrap();

    let failed = h
        .jobs
        .enqueue(req("fake://error/network", "mp4-1080"))
        .await
        .unwrap();
    assert_eq!(h.wait_terminal(&failed.id).await.stage, JobStage::Error);

    let retried = h.jobs.retry(&failed.id).await.unwrap();
    assert_ne!(retried.id, failed.id);
    assert_eq!(retried.seq, failed.seq + 1);
    assert_eq!(retried.url, failed.url);
    assert_eq!(retried.stage, JobStage::Queued);
    assert_eq!(h.wait_terminal(&retried.id).await.stage, JobStage::Error);
    assert_eq!(h.jobs.list().len(), 2);

    // Secrets never reach emitted jobs.
    for (_, j) in h.env.events.lock().unwrap().iter() {
        assert!(!serde_json::to_string(j).unwrap().contains("s3cret"));
    }

    let hanging = h
        .jobs
        .enqueue(req("fake://hang", "mp4-1080"))
        .await
        .unwrap();
    assert!(h.jobs.retry(&hanging.id).await.is_err(), "active job");
    assert!(h.jobs.remove(&hanging.id).await.is_err(), "active job");

    h.jobs.remove(&failed.id).await.unwrap();
    assert!(h.jobs.remove(&failed.id).await.is_err());
    let cleared = h.jobs.clear_finished();
    assert_eq!(cleared, vec![retried.id]);
    let left: Vec<_> = h.jobs.list().into_iter().map(|j| j.id).collect();
    assert_eq!(left, vec![hanging.id]);
    h.jobs.cancel(&hanging.id).await.unwrap();
    h.wait_terminal(&hanging.id).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn throttling_keeps_terminal_event() {
    let h = harness(1);
    // 2 streams × 20 steps × 5 ms: far more progress lines than 4/s.
    let job = h
        .jobs
        .enqueue(req("fake://slow/5", "mp4-1080"))
        .await
        .unwrap();
    let done = h.wait_terminal(&job.id).await;
    assert_eq!(done.stage, JobStage::Done);
    let events = h.events_of(&job.id);
    let (_, last) = events.last().unwrap();
    assert_eq!(last.stage, JobStage::Done);
    assert_eq!(last.progress, 1.0);
    assert!(last.filepath.is_some());
    // Consecutive emissions that carry no significant change are ≥ EMIT_INTERVAL apart.
    let key = |j: &Job| {
        (
            j.stage,
            j.title.clone(),
            j.filepath.clone(),
            j.playlist_index,
        )
    };
    for w in events.windows(2) {
        let ((t0, a), (t1, b)) = (&w[0], &w[1]);
        if key(a) == key(b) {
            assert!(
                *t1 - *t0 >= EMIT_INTERVAL - Duration::from_millis(5),
                "throttle violated: {:?}",
                *t1 - *t0
            );
        }
    }
    assert!(events.len() < 20, "throttled: {} emissions", events.len());
}

/// yt-dlp rewrites the `--cookies` jar on exit; jobs must hand it a per-run copy so the
/// canonical cookies.txt (written by the extension / import) is never clobbered.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cookies_jar_is_an_ephemeral_copy() {
    let h = harness(1);
    let canonical = h.root.join("auth").join("cookies.txt");
    std::fs::create_dir_all(canonical.parent().unwrap()).unwrap();
    let jar = "# Netscape HTTP Cookie File\n.a.com\tTRUE\t/\tFALSE\t0\tn\tv\n";
    std::fs::write(&canonical, jar).unwrap();
    *h.env.cookies.lock().unwrap() = Some(canonical.clone());

    let job = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    let done = h.wait_terminal(&job.id).await;
    assert_eq!(done.stage, JobStage::Done, "{:?}", done.error);
    assert_eq!(std::fs::read_to_string(&canonical).unwrap(), jar);
    // The copy lived in the job's tmp dir, which is gone with it.
    assert!(!h.env.tmp.join(job.id.to_string()).exists());

    // A missing jar fails the job cleanly instead of running without cookies.
    std::fs::remove_file(&canonical).unwrap();
    let job = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    let failed = h.wait_terminal(&job.id).await;
    assert_eq!(failed.stage, JobStage::Error);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn speed_limit_setting_reaches_the_download() {
    let h = harness(1);
    h.env.settings.lock().unwrap().limit_rate_mbps = Some(5);
    let job = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    // The fake parses `--limit-rate 5M` as a flag with a value: the URL still drives it.
    let done = h.wait_terminal(&job.id).await;
    assert_eq!(done.stage, JobStage::Done, "{:?}", done.error);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn network_settings_reach_the_download() {
    let h = harness(1);
    h.env.settings.lock().unwrap().network = ymd_core::model::NetworkSettings {
        proxy: Some("socks5h://127.0.0.1:1080".into()),
        ip_version: ymd_core::model::IpVersion::V6,
        socket_timeout_s: Some(20),
        retries: Some(3),
    };
    let job = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    // The fake takes `--proxy`, `--socket-timeout`, `--retries` and `--fragment-retries` as
    // flags with a value: the URL after `--` still drives it.
    let done = h.wait_terminal(&job.id).await;
    assert_eq!(done.stage, JobStage::Done, "{:?}", done.error);
}

fn in_ms(ms: i64) -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now() + chrono::Duration::milliseconds(ms)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn scheduled_start_holds_queued_jobs_until_the_timer() {
    let h = harness(2);
    let at = in_ms(1500);
    h.jobs.set_start_at(Some(at));
    assert_eq!(h.jobs.start_at(), Some(at));
    let a = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    let b = h
        .jobs
        .enqueue(req("fake://success", "mp3-320"))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    for id in [&a.id, &b.id] {
        assert_eq!(
            h.job(id).await.stage,
            JobStage::Queued,
            "held by the schedule"
        );
    }
    for id in [&a.id, &b.id] {
        assert_eq!(h.wait_terminal(id).await.stage, JobStage::Done);
    }
    assert!(chrono::Utc::now() >= at);
    assert_eq!(h.jobs.start_at(), None, "the timer clears the schedule");
    let schedules = h.env.schedules.lock().unwrap().clone();
    assert_eq!(schedules.len(), 2, "{schedules:?}");
    assert!(schedules[0].as_deref().is_some_and(|s| s.ends_with('Z')));
    assert_eq!(schedules[1], None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn clearing_or_replacing_the_schedule() {
    let h = harness(1);
    h.jobs.set_start_at(Some(in_ms(60 * 60 * 1000)));
    let job = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    // Replacing with a later time keeps holding; the earlier timer is superseded.
    h.jobs.set_start_at(Some(in_ms(2 * 60 * 60 * 1000)));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(h.job(&job.id).await.stage, JobStage::Queued);
    // «Empezar ahora»: clearing starts queued jobs at once.
    h.jobs.set_start_at(None);
    assert_eq!(h.jobs.start_at(), None);
    assert_eq!(h.wait_terminal(&job.id).await.stage, JobStage::Done);

    // A past instant counts as no schedule.
    h.jobs.set_start_at(Some(in_ms(-1000)));
    assert_eq!(h.jobs.start_at(), None);
    let schedules = h.env.schedules.lock().unwrap().clone();
    assert_eq!(schedules.len(), 4, "{schedules:?}");
    assert!(schedules[0].is_some() && schedules[1].is_some());
    assert_eq!(schedules[2..], [None, None]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn superseded_timer_does_not_start_the_queue() {
    let h = harness(1);
    h.jobs.set_start_at(Some(in_ms(300)));
    // Replaced before it fires by a far-away schedule: the first timer must not pump.
    h.jobs.set_start_at(Some(in_ms(60 * 60 * 1000)));
    let job = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!(h.job(&job.id).await.stage, JobStage::Queued);
    assert!(h.jobs.start_at().is_some());
    h.jobs.set_start_at(None);
    assert_eq!(h.wait_terminal(&job.id).await.stage, JobStage::Done);
}

// ───────────── Resume after restart ─────────────

/// Waits until the `hang` scenario started (it writes `<tmp>/pids.txt`) and returns its pids.
async fn hang_pids(tmp: &Path) -> Vec<u32> {
    let pids_file = tmp.join("pids.txt");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !pids_file.exists() {
        assert!(Instant::now() < deadline, "fake never started");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    std::fs::read_to_string(&pids_file)
        .unwrap()
        .split_whitespace()
        .map(|p| p.parse().unwrap())
        .collect()
}

/// The row goes right after the terminal state is published: poll until no row is left.
async fn wait_no_pending(history: &History) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let rows = history.pending_list().unwrap();
        if rows.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "rows left: {rows:#?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// yt-dlp and what it started. Windows takes a moment to let go of a program that was ended.
async fn wait_gone(pids: &[u32]) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while pids.iter().any(|p| is_alive(*p)) {
        assert!(Instant::now() < deadline, "process tree alive: {pids:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn has_part(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .is_ok_and(|mut it| it.any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".part")))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pending_row_lives_from_enqueue_to_the_end() {
    let h = harness(1);
    let ok = h
        .jobs
        .enqueue(req("fake://slow/20", "mp4-1080"))
        .await
        .unwrap();
    let queued = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    let mut pl = req("fake://playlist", "mp3-320");
    pl.playlist_items = Some(vec![2, 5]);
    let failing = h.jobs.enqueue(req("fake://error-bot", "mp4-1080")).await;
    let failing = failing.unwrap();
    let rows = h.env.history.pending_list().unwrap();
    assert_eq!(
        rows.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![ok.id, queued.id, failing.id]
    );
    assert_eq!(rows[0].seq, ok.seq);
    assert_eq!(rows[0].output_dir, ok.output_dir);
    assert!(rows.iter().all(|p| !p.needs_secret));

    // Canceling a queued job forgets it at once.
    h.jobs.cancel(&queued.id).await.unwrap();
    assert!(h
        .env
        .history
        .pending_list()
        .unwrap()
        .iter()
        .all(|p| p.id != queued.id));

    // Done and Error forget it too.
    assert_eq!(h.wait_terminal(&ok.id).await.stage, JobStage::Done);
    assert_eq!(h.wait_terminal(&failing.id).await.stage, JobStage::Error);
    wait_no_pending(&h.env.history).await;

    // Playlist selection is kept as is.
    let p = h.jobs.enqueue(pl).await.unwrap();
    let row = h.env.history.pending_list().unwrap().remove(0);
    assert_eq!(row.id, p.id);
    assert_eq!(row.playlist_items, Some(vec![2, 5]));
    h.wait_terminal(&p.id).await;
    wait_no_pending(&h.env.history).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn secrets_are_never_persisted_only_flagged() {
    let h = harness(1);
    let mut r = req("fake://hang", "mp4-1080");
    r.video_password = Some("placeholder-video-pw".into());
    let a = h.jobs.enqueue(r).await.unwrap();
    let mut r = req("fake://success", "mp4-1080");
    r.twofactor = Some("placeholder-2fa".into());
    let b = h.jobs.enqueue(r).await.unwrap();
    let mut r = req("fake://success", "mp4-1080");
    r.video_password = Some(String::new());
    let c = h.jobs.enqueue(r).await.unwrap();

    let rows = h.env.history.pending_list().unwrap();
    let flag = |id: &JobId| rows.iter().find(|p| p.id == *id).unwrap().needs_secret;
    assert!(flag(&a.id) && flag(&b.id));
    assert!(!flag(&c.id), "an empty password is no secret");
    for p in &rows {
        let json = serde_json::to_string(p).unwrap();
        assert!(!json.contains("placeholder-video-pw") && !json.contains("placeholder-2fa"));
    }
    // Nothing in the database files either (WAL included).
    for f in ["history.sqlite3", "history.sqlite3-wal"] {
        if let Ok(bytes) = std::fs::read(h.root.join(f)) {
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.contains("placeholder-video-pw"), "{f}");
            assert!(!text.contains("placeholder-2fa"), "{f}");
        }
    }

    // Resume never re-queues a job that needs its secret.
    h.jobs.shutdown().await;
    let fresh = JobManager::new(h.env.clone());
    let resumed = fresh.resume(h.env.history.pending_list().unwrap()).await;
    assert!(resumed.iter().all(|j| j.id != a.id && j.id != b.id));
    fresh.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quitting_keeps_partial_files_but_cancel_deletes_them() {
    let h = harness(2);
    let quit = h
        .jobs
        .enqueue(req("fake://hang", "mp4-1080"))
        .await
        .unwrap();
    let canceled = h
        .jobs
        .enqueue(req("fake://hang", "mp4-1080"))
        .await
        .unwrap();
    let quit_tmp = h.root.join("tmp").join(quit.id.to_string());
    let canceled_tmp = h.root.join("tmp").join(canceled.id.to_string());
    let pids = hang_pids(&quit_tmp).await;
    hang_pids(&canceled_tmp).await;

    h.jobs.cancel(&canceled.id).await.unwrap();
    assert_eq!(
        h.wait_terminal(&canceled.id).await.stage,
        JobStage::Canceled
    );
    assert!(!canceled_tmp.exists(), "user cancel removes tmp");

    // A third job waits in the queue behind the running one.
    h.jobs.set_concurrency(1);
    let waiting = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();

    h.jobs.shutdown().await;
    wait_gone(&pids).await;
    assert!(quit_tmp.exists(), "quitting keeps tmp/<id>");
    assert!(has_part(&quit_tmp));
    let ids: Vec<_> = h
        .env
        .history
        .pending_list()
        .unwrap()
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(ids, vec![quit.id, waiting.id]);
    // Nothing new starts while quitting.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(h.job(&waiting.id).await.stage, JobStage::Queued);
    // Idempotent.
    h.jobs.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resume_reuses_the_id_tmp_dir_and_number() {
    let h = harness(1);
    let first = h
        .jobs
        .enqueue(req("fake://hang", "mp4-1080"))
        .await
        .unwrap();
    let tmp = h.root.join("tmp").join(first.id.to_string());
    hang_pids(&tmp).await;
    h.jobs.shutdown().await;
    assert!(has_part(&tmp));

    // Next session: a new manager on the same data. The row comes back with its id; here
    // yt-dlp finishes this time.
    let fresh = JobManager::new(h.env.clone());
    let mut rows = h.env.history.pending_list().unwrap();
    assert_eq!(rows.len(), 1);
    rows[0].url = "fake://success".into();
    let resumed = fresh.resume(rows.clone()).await;
    assert_eq!(resumed.len(), 1);
    assert_eq!(resumed[0].id, first.id);
    assert_eq!(resumed[0].seq, first.seq);
    assert_eq!(resumed[0].created_at, first.created_at);
    assert_eq!(resumed[0].stage, JobStage::Queued);
    // Resuming twice does not duplicate it.
    assert!(fresh.resume(rows).await.is_empty());

    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let j = fresh.list().into_iter().find(|j| j.id == first.id).unwrap();
        if j.stage.is_terminal() {
            assert_eq!(j.stage, JobStage::Done, "{j:#?}");
            break;
        }
        assert!(Instant::now() < deadline);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(!tmp.exists(), "done removes tmp/<id>");
    wait_no_pending(&h.env.history).await;
    // Numbers continue after the resumed one.
    let next = fresh
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    assert_eq!(next.seq, first.seq + 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resumed_number_moves_the_counter_forward_only() {
    let h = harness(1);
    let row = |id: JobId, seq: u64| PendingJob {
        id,
        seq,
        url: "fake://success".into(),
        preset_id: "mp4-1080".into(),
        playlist_items: None,
        output_dir: h.root.join("Videos").to_string_lossy().into_owned(),
        title: Some("T".into()),
        thumbnail: None,
        kind: ymd_core::model::MediaKind::Video,
        created_at: "2026-01-01T00:00:00Z".into(),
        needs_secret: false,
        clip: None,
        album: None,
    };
    let (a, b) = (JobId::new_v4(), JobId::new_v4());
    let got = h.jobs.resume(vec![row(a, 90)]).await;
    assert_eq!(got[0].seq, 90);
    assert_eq!(h.jobs.next_seq().await, 91);
    // An older number does not move the counter back.
    h.jobs.resume(vec![row(b, 7)]).await;
    assert_eq!(h.jobs.next_seq().await, 91);
    for id in [a, b] {
        h.wait_terminal(&id).await;
    }
}

// ───────────── Pause and resume ─────────────

impl Harness {
    fn tmp_of(&self, id: &JobId) -> PathBuf {
        self.root.join("tmp").join(id.to_string())
    }

    async fn start(&self, url: &str, preset: &str) -> Job {
        self.jobs.enqueue(req(url, preset)).await.unwrap()
    }

    /// `playlist-hang` is in its second item, and ymd knows: what yt-dlp wrote before may still be
    /// on its way when the process is seen.
    async fn second_item(&self, id: &JobId) {
        hang_pids(&self.tmp_of(id)).await;
        self.wait("the second item", |jobs| {
            jobs.iter()
                .any(|j| j.id == *id && j.playlist_index == Some(2))
        })
        .await;
    }

    async fn wait_stage(&self, id: &JobId, stage: JobStage) -> Job {
        self.wait(&format!("{stage:?}"), |jobs| {
            jobs.iter().any(|j| j.id == *id && j.stage == stage)
        })
        .await;
        self.job(id).await
    }

    fn pending_ids(&self) -> Vec<JobId> {
        let rows = self.env.history.pending_list().unwrap();
        rows.into_iter().map(|p| p.id).collect()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_paused_download_goes_on_with_its_files_id_and_number() {
    // Stopped while it downloads, and while it converts.
    for (url, stage) in [
        ("fake://hang-once", JobStage::Downloading),
        ("fake://hang-once/pp", JobStage::Merging),
    ] {
        let h = harness(1);
        let job = h.start(url, "mp4-1080").await;
        let tmp = h.tmp_of(&job.id);
        let pids = hang_pids(&tmp).await;
        let running = h.wait_stage(&job.id, stage).await;
        assert!(running.progress > 0.0, "{running:#?}");
        assert_eq!(h.jobs.active_count(), 1);

        h.jobs.pause(&[job.id]);
        let paused = h.wait_stage(&job.id, JobStage::Paused).await;
        wait_gone(&pids).await;
        assert_eq!(paused.progress, running.progress, "the bar stays");
        assert_eq!((paused.speed, paused.eta), (None, None));
        assert!(paused.finished_at.is_none() && paused.error.is_none());
        assert!(tmp.join("pids.txt").exists(), "its files stay");
        assert_eq!(h.pending_ids(), [job.id], "its row stays");
        // yt-dlp can be updated meanwhile, but nobody may sweep its folder.
        assert_eq!(h.jobs.active_count(), 0);
        assert!(h.jobs.active_ids().contains(&job.id));
        assert_eq!(h.jobs.sweep_tmp(HashSet::new), 0);
        // Neither «clear finished» nor «remove» takes it for an ended one.
        assert!(h.jobs.clear_finished().is_empty());
        assert!(h.jobs.remove(&job.id).await.is_err());

        let back = h.jobs.unpause(&[job.id]);
        assert_eq!(back.len(), 1);
        assert_eq!((back[0].id, back[0].seq), (job.id, job.seq));
        assert_eq!(back[0].stage, JobStage::Queued);
        assert!(h.jobs.unpause(&[job.id]).is_empty(), "only once");
        assert_eq!(h.wait_terminal(&job.id).await.stage, JobStage::Done);
        assert_eq!(h.jobs.list().len(), 1);
        assert!(!tmp.exists());
        wait_no_pending(&h.env.history).await;
        assert_eq!(h.catalog().len(), 1);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pausing_everything_starts_nothing_and_resuming_keeps_the_order() {
    let h = harness(1);
    let first = h.start("fake://hang-once", "mp4-1080").await;
    let second = h.start("fake://success", "mp4-1080").await;
    let third = h.start("fake://success", "mp4-1080").await;
    hang_pids(&h.tmp_of(&first.id)).await;

    h.jobs.pause(&[first.id, second.id, third.id]);
    for id in [&second.id, &third.id] {
        assert_eq!(h.job(id).await.stage, JobStage::Paused, "at once");
    }
    h.wait_stage(&first.id, JobStage::Paused).await;
    // The free slot goes to what is added later, not to a paused one.
    let later = h.start("fake://success", "mp4-1080").await;
    assert_eq!(h.wait_terminal(&later.id).await.stage, JobStage::Done);
    for id in [&first.id, &second.id, &third.id] {
        assert_eq!(h.job(id).await.stage, JobStage::Paused);
    }

    // Back in front of what waits, and in their order whatever the order of the request.
    h.jobs
        .set_start_at(Some(chrono::Utc::now() + chrono::Duration::hours(1)));
    let last = h.start("fake://success", "mp4-1080").await;
    let back = h.jobs.unpause(&[third.id, first.id, second.id]);
    assert_eq!(
        back.iter().map(|j| j.id).collect::<Vec<_>>(),
        [first.id, second.id, third.id]
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        back.iter().all(|j| h
            .jobs
            .list()
            .iter()
            .any(|k| k.id == j.id && k.stage == JobStage::Queued)),
        "a scheduled start still holds them"
    );
    h.jobs.set_start_at(None);
    h.wait_terminal(&last.id).await;
    let mut started: Vec<JobId> = Vec::new();
    for (_, j) in h.env.events.lock().unwrap().iter() {
        if j.stage == JobStage::Done {
            started.push(j.id);
        }
    }
    assert_eq!(started, [later.id, first.id, second.id, third.id, last.id]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pausing_one_lets_the_next_one_start() {
    let h = harness(1);
    let first = h.start("fake://hang", "mp4-1080").await;
    let next = h.start("fake://success", "mp4-1080").await;
    hang_pids(&h.tmp_of(&first.id)).await;
    h.jobs.pause(&[first.id]);
    assert_eq!(h.wait_terminal(&next.id).await.stage, JobStage::Done);
    assert_eq!(h.job(&first.id).await.stage, JobStage::Paused);
    // Ended and unknown ones are left alone.
    h.jobs.pause(&[next.id, JobId::new_v4()]);
    assert_eq!(h.job(&next.id).await.stage, JobStage::Done);
    assert!(h.jobs.unpause(&[next.id, JobId::new_v4()]).is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn canceling_a_paused_download_deletes_its_files() {
    let h = harness(2);
    // Paused, then canceled. The half-copied file in the output folder goes too.
    let job = h.start("fake://hang", "mp4-1080").await;
    let tmp = h.tmp_of(&job.id);
    hang_pids(&tmp).await;
    h.jobs.pause(&[job.id]);
    h.wait_stage(&job.id, JobStage::Paused).await;
    std::fs::write(tmp.join("clip.mp4"), b"the whole file").unwrap();
    let copy = h.root.join("Videos").join("clip.mp4");
    std::fs::write(&copy, b"the wh").unwrap();
    h.jobs.cancel(&job.id).await.unwrap();
    let canceled = h.job(&job.id).await;
    assert_eq!(canceled.stage, JobStage::Canceled);
    assert!(canceled.finished_at.is_some());
    assert!(!tmp.exists() && !copy.exists());
    assert!(h.pending_ids().is_empty());

    // Canceling wins over a pause that is still on its way, and pausing does not undo it.
    let job = h.start("fake://hang", "mp4-1080").await;
    let tmp = h.tmp_of(&job.id);
    hang_pids(&tmp).await;
    h.jobs.pause(&[job.id]);
    h.jobs.cancel(&job.id).await.unwrap();
    h.jobs.pause(&[job.id]);
    assert_eq!(h.wait_terminal(&job.id).await.stage, JobStage::Canceled);
    assert!(!tmp.exists());
    wait_no_pending(&h.env.history).await;

    // Resumed but still waiting for its turn: it has files as well.
    let job = h.start("fake://hang", "mp4-1080").await;
    let tmp = h.tmp_of(&job.id);
    hang_pids(&tmp).await;
    h.jobs.pause(&[job.id]);
    h.wait_stage(&job.id, JobStage::Paused).await;
    h.jobs
        .set_start_at(Some(chrono::Utc::now() + chrono::Duration::hours(1)));
    h.jobs.unpause(&[job.id]);
    h.jobs.cancel(&job.id).await.unwrap();
    assert!(!tmp.exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resuming_the_moment_it_stops_does_not_fail_it() {
    let h = harness(2);
    let job = h.start("fake://hang-once", "mp4-1080").await;
    hang_pids(&h.tmp_of(&job.id)).await;
    h.jobs.pause(&[job.id]);
    while h.jobs.unpause(&[job.id]).is_empty() {
        tokio::task::yield_now().await;
    }
    assert_eq!(h.wait_terminal(&job.id).await.stage, JobStage::Done);
    // Its slot was given back exactly once: both are free again.
    for _ in 0..2 {
        h.start("fake://slow/20", "mp4-1080").await;
    }
    h.wait("both at work", |jobs| {
        jobs.iter().filter(|j| j.stage.is_running()).count() == 2
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_paused_download_keeps_its_password_until_ymd_quits() {
    let h = harness(1);
    let mut r = req("fake://hang-once", "mp4-1080");
    r.video_password = Some("placeholder-video-pw".into());
    let job = h.jobs.enqueue(r).await.unwrap();
    hang_pids(&h.tmp_of(&job.id)).await;
    h.jobs.pause(&[job.id]);
    h.wait_stage(&job.id, JobStage::Paused).await;
    // Only the flag is on disk, so another session has to ask for it.
    assert!(h.env.history.pending_list().unwrap()[0].needs_secret);
    h.jobs.unpause(&[job.id]);
    assert_eq!(h.wait_terminal(&job.id).await.stage, JobStage::Done);
    // Dropped at the end, as always.
    assert!(h.jobs.retry(&job.id).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quitting_keeps_a_paused_download_for_the_next_session() {
    let h = harness(1);
    let job = h.start("fake://hang-once", "mp4-1080").await;
    let tmp = h.tmp_of(&job.id);
    hang_pids(&tmp).await;
    h.jobs.pause(&[job.id]);
    h.wait_stage(&job.id, JobStage::Paused).await;
    h.jobs.shutdown().await;
    assert!(tmp.exists());
    assert_eq!(h.pending_ids(), [job.id]);

    let fresh = JobManager::new(h.env.clone());
    let rows = h.env.history.pending_list().unwrap();
    assert_eq!(fresh.resume(rows).await[0].seq, job.seq);
    let deadline = Instant::now() + Duration::from_secs(30);
    while !fresh.list().iter().all(|j| j.stage == JobStage::Done) {
        assert!(Instant::now() < deadline, "{:#?}", fresh.list());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(!tmp.exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_resumed_playlist_skips_the_items_it_saved() {
    let h = harness(1);
    let mut r = req("fake://playlist-hang", "mp3-320");
    r.playlist_items = Some(vec![4, 6, 9]);
    let job = h.jobs.enqueue(r).await.unwrap();
    h.second_item(&job.id).await;
    h.jobs.pause(&[job.id]);
    let paused = h.wait_stage(&job.id, JobStage::Paused).await;
    assert_eq!(
        (paused.playlist_index, paused.playlist_count),
        (Some(2), Some(3))
    );
    assert_eq!(h.catalog().len(), 1);

    h.jobs.unpause(&[job.id]);
    assert_eq!(h.wait_terminal(&job.id).await.stage, JobStage::Done);
    let saved: Vec<Option<String>> = h
        .env
        .saved
        .lock()
        .unwrap()
        .iter()
        .map(|(_, _, file)| file.title.clone())
        .collect();
    let title = |n: u32| Some(format!("Fake Item {n}"));
    assert_eq!(saved, [title(4), title(6), title(9)], "each one once");
    assert_eq!(h.catalog().len(), 3);
    assert!(
        !h.root.join("archive.txt").exists(),
        "not the user's archive"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_that_could_not_be_filed_is_told() {
    let h = harness(1);
    let full = |full: bool| *h.env.catalog_full.lock().unwrap() = full;
    // The file is there, so the download did not fail.
    full(true);
    let one = h.start("fake://success", "mp4-1080").await;
    let done = h.wait_terminal(&one.id).await;
    assert_eq!((done.stage, done.not_filed), (JobStage::Done, true));
    assert!(Path::new(&done.filepath.unwrap()).is_file());
    assert!(h.events_of(&one.id).last().unwrap().1.not_filed);
    assert!(h.catalog().is_empty());

    // In a playlist, resuming it goes through that video again.
    let mut r = req("fake://playlist-hang", "mp3-320");
    r.playlist_items = Some(vec![4, 6, 9]);
    let list = h.jobs.enqueue(r).await.unwrap();
    h.second_item(&list.id).await;
    h.jobs.pause(&[list.id]);
    assert!(h.wait_stage(&list.id, JobStage::Paused).await.not_filed);
    full(false);
    h.jobs.unpause(&[list.id]);
    let done = h.wait_terminal(&list.id).await;
    let titles: Vec<_> = h.catalog().into_iter().map(|i| i.title).collect();
    assert_eq!(titles, ["Fake Item 4", "Fake Item 6", "Fake Item 9"]);
    // They are all there in the end.
    assert_eq!((done.stage, done.not_filed), (JobStage::Done, false));
}

/// yt-dlp notes in its archive what it downloaded, and from then on it skips it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_archive_only_has_what_is_in_the_catalog() {
    let h = harness(1);
    h.env.settings.lock().unwrap().use_download_archive = true;
    let full = |full: bool| *h.env.catalog_full.lock().unwrap() = full;
    let archive = h.root.join("archive.txt");
    let titles = || -> Vec<_> { h.catalog().into_iter().map(|i| i.title).collect() };
    // From another day.
    std::fs::write(&archive, "youtube another\n").unwrap();
    let noted = || std::fs::read_to_string(&archive).unwrap().lines().count();

    full(true);
    let one = h.start("fake://success", "mp4-1080").await;
    assert!(h.wait_terminal(&one.id).await.not_filed);
    assert_eq!(noted(), 1);
    full(false);
    let again = h.start("fake://success", "mp4-1080").await;
    assert!(!h.wait_terminal(&again.id).await.not_filed);
    assert_eq!((titles().len(), noted()), (1, 2));
    // Now it is.
    let skipped = h.start("fake://success", "mp4-1080").await;
    assert_eq!(h.wait_terminal(&skipped.id).await.filepath, None);

    // The first of a playlist does not fit, and the rest do.
    let mut r = req("fake://playlist-hang", "mp3-320");
    r.playlist_items = Some(vec![4, 6, 9]);
    full(true);
    let list = h.jobs.enqueue(r).await.unwrap();
    h.second_item(&list.id).await;
    h.jobs.pause(&[list.id]);
    assert!(h.wait_stage(&list.id, JobStage::Paused).await.not_filed);
    full(false);
    h.jobs.unpause(&[list.id]);
    assert!(!h.wait_terminal(&list.id).await.not_filed);
    assert_eq!(titles()[1..], ["Fake Item 4", "Fake Item 6", "Fake Item 9"]);
    assert_eq!(noted(), 5);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resuming_clears_what_yt_dlp_would_take_for_finished() {
    let h = harness(1);
    let job = h.start("fake://hang", "mp3-320").await;
    let tmp = h.tmp_of(&job.id);
    hang_pids(&tmp).await;
    h.jobs.pause(&[job.id]);
    h.wait_stage(&job.id, JobStage::Paused).await;
    for name in ["a.webm", "a.mp3", "b.webm.part", "b.webm.part.aria2"] {
        std::fs::write(tmp.join(name), b"x").unwrap();
    }
    std::fs::write(tmp.join("c.mp3"), b"a whole song").unwrap();
    let copy = h.root.join("Music").join("c.mp3");
    std::fs::write(&copy, b"a whole \0\0\0\0").unwrap();
    std::fs::remove_file(tmp.join("pids.txt")).unwrap();

    h.jobs.unpause(&[job.id]);
    hang_pids(&tmp).await;
    let there = |name: &str| tmp.join(name).exists();
    assert!(there("a.webm") && there("c.mp3"));
    assert!(!there("a.mp3") && !there("b.webm.part") && !there("b.webm.part.aria2"));
    assert!(!copy.exists());
    h.jobs.shutdown().await;
}

#[test]
fn orphan_tmp_dirs_are_swept_and_only_job_dirs_are_touched() {
    let dir = tempfile::tempdir().unwrap();
    let tmp = dir.path().join("tmp");
    let kept = "0b7c2f8e-3a1d-4c5b-9e6f-112233445566";
    let orphan = "0b7c2f8e-3a1d-4c5b-9e6f-665544332211";
    // Uppercase or without hyphens: a UUID, but not a name ymd gives.
    let strangers = [
        "not-a-job",
        "0B7C2F8E-3A1D-4C5B-9E6F-AABBCCDDEEFF",
        "0b7c2f8e3a1d4c5b9e6f000000000000",
    ];
    for d in [kept, orphan].into_iter().chain(strangers) {
        std::fs::create_dir_all(tmp.join(d)).unwrap();
        std::fs::write(tmp.join(d).join("x.part"), "p").unwrap();
    }
    std::fs::write(tmp.join("ymd-cookies-1.txt"), "c").unwrap();
    // One that starts during the sweep is not swept, nor is a dir made after listing them.
    let (starting, later) = (JobId::new_v4(), JobId::new_v4());
    std::fs::create_dir(tmp.join(starting.to_string())).unwrap();
    let keep = || {
        std::fs::create_dir(tmp.join(later.to_string())).unwrap();
        [kept.parse().unwrap(), starting].into()
    };
    assert_eq!(tmp::sweep_orphan_tmp(&tmp, keep), 1);
    for id in [starting, later] {
        assert!(tmp.join(id.to_string()).exists());
    }
    assert!(tmp.join(kept).join("x.part").exists());
    assert!(!tmp.join(orphan).exists());
    for d in strangers {
        assert!(tmp.join(d).exists(), "only job dirs are touched: {d}");
    }
    assert!(tmp.join("ymd-cookies-1.txt").exists());
    assert_eq!(
        tmp::sweep_orphan_tmp(&dir.path().join("missing"), HashSet::new),
        0
    );

    assert!(tmp::discard_tmp(&tmp, &kept.parse().unwrap()));
    assert!(!tmp::discard_tmp(&tmp, &JobId::new_v4()));
    assert!(!tmp.join(kept).exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_the_newest_finished_jobs_are_kept() {
    let h = harness(1);
    let active = h
        .jobs
        .enqueue(req("fake://hang", "mp4-1080"))
        .await
        .unwrap();
    h.wait("running", |jobs| {
        jobs.iter()
            .any(|j| j.id == active.id && j.stage == JobStage::Downloading)
    })
    .await;
    // Hold the queue so the rest stay queued, then end them (cancel) one by one.
    h.jobs.set_start_at(Some(in_ms(60 * 60 * 1000)));
    let extra = 5;
    let mut ended = Vec::new();
    for _ in 0..jobs::MAX_FINISHED_JOBS + extra {
        let j = h
            .jobs
            .enqueue(req("fake://success", "mp4-1080"))
            .await
            .unwrap();
        h.jobs.cancel(&j.id).await.unwrap();
        ended.push(j.id);
    }
    let still_queued = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();

    let removed = h.env.removed.lock().unwrap().clone();
    assert_eq!(removed, ended[..extra].to_vec(), "oldest finished first");
    let listed: Vec<JobId> = h.jobs.list().into_iter().map(|j| j.id).collect();
    assert_eq!(listed.len(), jobs::MAX_FINISHED_JOBS + 2);
    assert!(
        listed.contains(&active.id),
        "a running job is never evicted"
    );
    assert!(
        listed.contains(&still_queued.id),
        "a queued job is never evicted"
    );
    assert!(!listed.contains(&ended[0]));
    assert!(listed.contains(&ended[extra]));

    h.jobs.set_start_at(None);
    h.jobs.cancel(&active.id).await.unwrap();
    h.jobs.cancel(&still_queued.id).await.unwrap();
    h.wait_terminal(&active.id).await;
}

/// yt-dlp exits, but something it started keeps its output open: the job must not wait for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_process_left_behind_does_not_hold_the_job() {
    let h = harness(1);
    let started = Instant::now();
    let job = h
        .jobs
        .enqueue(req("fake://orphan", "mp4-1080"))
        .await
        .unwrap();
    let job = h.wait_terminal(&job.id).await;
    let waited = started.elapsed();
    let pid = std::fs::read_to_string(h.root.join("Videos").join("orphan.pid")).unwrap();
    let pid: u32 = pid.parse().unwrap();
    assert!(waited >= PIPE_GRACE, "nothing was left behind");
    // On Windows it ends with the download: nobody would know that it goes on.
    if cfg!(windows) {
        wait_gone(&[pid]).await;
    } else {
        assert!(is_alive(pid));
        kill(pid);
    }
    assert!(waited < Duration::from_secs(20), "waited {waited:?} for it");
    assert_eq!(job.stage, JobStage::Done, "{:?}", job.error);
    assert!(Path::new(&job.filepath.unwrap()).is_file());
}

/// The keychain can wait for the user to unlock it: the tasks that move downloads along must go
/// on meanwhile. One worker thread, so a call that held it would stop the ticker.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_slow_keychain_does_not_stop_other_tasks() {
    let h = harness(1);
    *h.env.slow_auth.lock().unwrap() = Some(Duration::from_millis(500));
    let ticks = Arc::new(Mutex::new(Vec::new()));
    let ticker = tokio::spawn({
        let ticks = ticks.clone();
        async move {
            loop {
                tokio::time::sleep(Duration::from_millis(10)).await;
                ticks.lock().unwrap().push(Instant::now());
            }
        }
    });
    let job = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    assert_eq!(h.wait_terminal(&job.id).await.stage, JobStage::Done);
    ticker.abort();
    let (from, to) = h.env.auth_call.lock().unwrap().expect("auth_args ran");
    let ticks = ticks.lock().unwrap();
    let during = ticks.iter().filter(|t| (from..to).contains(*t)).count();
    assert!(during >= 5, "only {during} ticks in {:?}", to - from);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_panic_in_a_job_fails_it_and_frees_the_slot() {
    let h = harness(1);
    let crashed = h
        .jobs
        .enqueue(req("fake://panic", "mp4-1080"))
        .await
        .unwrap();
    let next = h
        .jobs
        .enqueue(req("fake://success", "mp4-1080"))
        .await
        .unwrap();
    let job = h.wait_terminal(&crashed.id).await;
    assert_eq!(job.stage, JobStage::Error);
    let err = job.error.unwrap();
    assert_eq!(err.code, ErrorCode::Unknown);
    assert!(err.detail.starts_with("internal error"), "{}", err.detail);
    // The slot was released (concurrency 1): the next job runs to the end.
    assert_eq!(h.wait_terminal(&next.id).await.stage, JobStage::Done);
    wait_no_pending(&h.env.history).await;
    assert!(!h.root.join("tmp").join(crashed.id.to_string()).exists());
    assert_eq!(h.jobs.active_count(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn periodic_tmp_sweep_keeps_active_and_pending_dirs() {
    let h = harness(1);
    let running = h
        .jobs
        .enqueue(req("fake://hang", "mp4-1080"))
        .await
        .unwrap();
    let tmp = h.root.join("tmp");
    hang_pids(&tmp.join(running.id.to_string())).await;
    let orphan = tmp.join(uuid::Uuid::new_v4().to_string());
    let resumable = JobId::new_v4();
    for d in [&orphan, &tmp.join(resumable.to_string())] {
        std::fs::create_dir_all(d).unwrap();
        std::fs::write(d.join("a.part"), b"x").unwrap();
    }
    let removed = h.jobs.sweep_tmp(|| [resumable].into());
    assert_eq!(removed, 1);
    assert!(!orphan.exists());
    assert!(tmp.join(resumable.to_string()).exists());
    assert!(
        tmp.join(running.id.to_string()).exists(),
        "a running job keeps its dir"
    );
    assert!(h.jobs.leftover_dirs().is_empty());
    h.jobs.cancel(&running.id).await.unwrap();
    h.wait_terminal(&running.id).await;
}

// ───────────── What the window is told ─────────────

/// Does something in another thread while an announcement is going out, and gives it a moment:
/// what needs the queue has to wait until the announcement is out.
fn meanwhile(act: impl FnOnce() + Send + 'static) {
    let runtime = tokio::runtime::Handle::current();
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _runtime = runtime.enter();
        act();
        let _ = done.send(());
    });
    let _ = wait.recv_timeout(Duration::from_millis(200));
}

impl Harness {
    /// Calls `told` with the queue just before each announcement.
    fn on_announcing(&self, told: impl Fn(&Arc<JobManager>, Option<&Job>) + Send + Sync + 'static) {
        let jobs = Arc::downgrade(&self.jobs);
        *self.env.announcing.lock().unwrap() = Some(Arc::new(move |job| {
            if let Some(jobs) = jobs.upgrade() {
                told(&jobs, job);
            }
        }));
    }

    /// The stages a job was announced in, without the repeated ones.
    fn stages_of(&self, id: &JobId) -> Vec<JobStage> {
        let mut stages: Vec<_> = self.events_of(id).iter().map(|(_, j)| j.stage).collect();
        stages.dedup();
        stages
    }
}

/// «Clear finished» right when a download ends, however it ends.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_removed_row_never_comes_back() {
    let h = harness(1);
    let cleared = Arc::new(Mutex::new(Vec::new()));
    let (env, log) = (Arc::downgrade(&h.env), Arc::clone(&cleared));
    h.on_announcing(move |jobs, job| {
        if !job.is_some_and(|j| j.stage.is_terminal()) {
            return;
        }
        let (jobs, env, log) = (Arc::clone(jobs), env.upgrade().unwrap(), Arc::clone(&log));
        meanwhile(move || {
            for id in jobs.clear_finished() {
                let events = env.events.lock().unwrap();
                let told = events.iter().filter(|(_, j)| j.id == id).count();
                log.lock().unwrap().push((id, told));
            }
        });
    });
    let running = h.start("fake://hang", "mp4-1080").await;
    let waiting = h.start("fake://success", "mp4-1080").await;
    hang_pids(&h.tmp_of(&running.id)).await;
    h.jobs.cancel(&waiting.id).await.unwrap();
    h.jobs.cancel(&running.id).await.unwrap();
    let done = h.start("fake://success", "mp4-1080").await;

    let ended = [waiting.id, running.id, done.id];
    h.wait("all announced and cleared", |jobs| {
        let told = |id: &JobId| h.stages_of(id).last().is_some_and(|s| s.is_terminal());
        // The row goes before it is written down that it went.
        let noted = cleared.lock().unwrap().len() >= ended.len();
        jobs.is_empty() && noted && ended.iter().all(told)
    })
    .await;
    let cleared = cleared.lock().unwrap();
    assert_eq!(cleared.len(), 3);
    for (id, told) in cleared.iter() {
        assert_eq!(h.events_of(id).len(), *told, "announced after its row went");
    }
}

/// Something looks for a download to start right when one is added or resumed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_download_is_announced_as_waiting_before_it_starts() {
    use JobStage::{Downloading, Paused, Queued};
    let h = harness(1);
    h.on_announcing(|jobs, job| {
        if job.is_some_and(|j| j.stage == Queued) {
            let jobs = Arc::clone(jobs);
            meanwhile(move || jobs.set_concurrency(1));
        }
    });
    let job = h.start("fake://hang-once", "mp4-1080").await;
    hang_pids(&h.tmp_of(&job.id)).await;
    h.jobs.pause(&[job.id]);
    h.wait_stage(&job.id, Paused).await;
    h.jobs.unpause(&[job.id]);
    assert_eq!(h.wait_terminal(&job.id).await.stage, JobStage::Done);
    assert_eq!(
        h.stages_of(&job.id)[..5],
        [Queued, Downloading, Paused, Queued, Downloading]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pause_undone_at_once_is_announced_first() {
    use JobStage::{Paused, Queued};
    let h = harness(1);
    h.jobs.set_start_at(Some(in_ms(60 * 60 * 1000)));
    let job = h.start("fake://success", "mp4-1080").await;
    h.on_announcing(|jobs, job| {
        if let Some(id) = job.filter(|j| j.stage == Paused).map(|j| j.id) {
            let jobs = Arc::clone(jobs);
            meanwhile(move || drop(jobs.unpause(&[id])));
        }
    });
    h.jobs.pause(&[job.id]);
    h.wait("the last announcement", |_| h.events_of(&job.id).len() == 3)
        .await;
    assert_eq!(h.stages_of(&job.id), [Queued, Paused, Queued]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_schedule_cleared_at_once_is_announced_first() {
    let h = harness(1);
    let first = std::sync::Once::new();
    h.on_announcing(move |jobs, _| {
        let jobs = Arc::clone(jobs);
        first.call_once(|| meanwhile(move || jobs.set_start_at(None)));
    });
    h.jobs.set_start_at(Some(in_ms(60 * 60 * 1000)));
    let schedules = || h.env.schedules.lock().unwrap().clone();
    h.wait("both announcements", |_| schedules().len() == 2)
        .await;
    assert_eq!((h.jobs.start_at(), &schedules()[1]), (None, &None));
}

// ───────────── time range (clip) ─────────────

fn clip(start: f64, end: f64) -> Option<Clip> {
    Some(Clip { start, end })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn clip_is_validated_at_enqueue() {
    let h = harness(1);
    let bad = [
        (clip(10.0, 3.0), None),
        (clip(5.0, 5.0), None),
        (clip(-1.0, 5.0), None),
        (clip(f64::NAN, 5.0), None),
        (clip(0.0, f64::INFINITY), None),
        (clip(0.0, 5.0), Some(vec![])),
        (clip(0.0, 5.0), Some(vec![1, 2])),
    ];
    for (c, items) in bad {
        let mut r = req("fake://success", "mp4-1080");
        r.clip = c;
        r.playlist_items = items.clone();
        let err = h.jobs.enqueue(r).await.unwrap_err();
        let ce: CommandError = err.downcast().unwrap();
        assert_eq!(ce.code, ErrorCode::Unknown);
        if items.is_some() {
            assert!(ce.detail.contains("playlist"), "{}", ce.detail);
        } else {
            assert!(ce.detail.contains("invalid time range"), "{}", ce.detail);
        }
    }
    assert!(h.jobs.list().is_empty());
    assert!(h.env.history.pending_list().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn clip_reaches_yt_dlp_and_the_file_name() {
    let h = harness(2);
    let mut v = req("fake://success", "mp4-1080");
    v.clip = clip(3.0, 10.0);
    let mut a = req("fake://success", "mp3-320");
    a.clip = clip(90.0, 165.5);
    let v = h.jobs.enqueue(v).await.unwrap();
    let a = h.jobs.enqueue(a).await.unwrap();
    assert_eq!(v.clip, clip(3.0, 10.0));
    for (job, suffix) in [(v, " [0.03-0.10]."), (a, " [1.30-2.45].")] {
        let done = h.wait_terminal(&job.id).await;
        assert_eq!(done.stage, JobStage::Done, "{done:#?}");
        assert_eq!(done.clip, job.clip);
        let file = done.filepath.unwrap();
        assert!(file.contains(suffix), "{file}");
        assert!(Path::new(&file).exists());
    }
}

/// What each file of the videos folder holds, by name.
fn videos(h: &Harness) -> Vec<(String, String)> {
    let mut files: Vec<_> = std::fs::read_dir(h.root.join("Videos"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(&p).unwrap())
        })
        .collect();
    files.sort();
    files
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_videos_with_the_same_title_are_both_kept() {
    let h = harness(3);
    h.env.settings.lock().unwrap().filename_template = "%(title)s.%(ext)s".into();
    let mut ids = vec![];
    // At the same time, and with the name already taken.
    for round in [["one", "two"], ["three", "four"]] {
        for id in round {
            let url = format!("fake://success/{id}");
            ids.push(h.jobs.enqueue(req(&url, "mp4-1080")).await.unwrap().id);
        }
        for id in &ids {
            assert_eq!(h.wait_terminal(id).await.stage, JobStage::Done);
        }
    }
    let files = videos(&h);
    assert_eq!(files.len(), 4, "{files:?}");
    assert_eq!(
        files.iter().filter(|(n, _)| n == "Fake Video.mp4").count(),
        1
    );
    for id in ["one", "two", "three", "four"] {
        let own = format!("fake media for {id}\n");
        assert_eq!(files.iter().filter(|(_, c)| *c == own).count(), 1, "{id}");
    }
    // The catalog and the list know each one by its final name.
    let catalog = h.catalog();
    assert_eq!(catalog.len(), 4);
    assert!(catalog.iter().all(|i| i.exists), "{catalog:#?}");
    for id in &ids {
        let file = h.job(id).await.filepath.unwrap();
        assert!(catalog.iter().any(|i| i.filepath == file), "{file}");
    }
}

/// The formats that the bot of Telegram asks for, with the real yt-dlp: of the same video, each one
/// is a file of its own, though there are others and the archive has it. Run like the next one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs YMD_TEST_YTDLP"]
async fn real_ytdlp_makes_a_file_of_each_format() {
    let Some(ytdlp) = std::env::var_os("YMD_TEST_YTDLP").map(PathBuf::from) else {
        return;
    };
    let bin = ytdlp.parent().unwrap().to_path_buf();
    let tools = Tools {
        ytdlp: Some(ytdlp),
        ffmpeg_dir: Some(bin.clone()),
        ..Tools::default()
    };
    let h = harness_of(1, tools);
    {
        let mut settings = h.env.settings.lock().unwrap();
        settings.filename_template = String::new();
        settings.use_download_archive = true;
        let mut own = ymd_core::settings::builtin_presets().remove(3);
        (own.id, own.name, own.builtin) = ("custom-1".into(), "Ligera".into(), false);
        own.audio.quality = "96K".into();
        let mut tele = ymd_core::settings::builtin_presets().remove(0);
        (tele.id, tele.name, tele.builtin) = ("custom-2".into(), "Para la tele".into(), false);
        (tele.video.max_height, tele.video.container) = (Some(144), VideoContainer::Mkv);
        settings.presets = ymd_core::settings::builtin_presets();
        settings.presets.extend([own, tele]);
    }
    let server = httpmock::MockServer::start_async().await;
    // A list of qualities, as the sites have them: with their height.
    let mut list = String::from("#EXTM3U\n");
    for (height, rate) in [(144, 200_000), (240, 400_000)] {
        let media = h.root.join(format!("{height}.ts"));
        let made = std::process::Command::new(bin.join("ffmpeg"))
            .args(["-v", "error", "-f", "lavfi", "-i"])
            .arg(format!("testsrc=size={}x{height}:duration=2", height * 2))
            .args([
                "-f",
                "lavfi",
                "-i",
                "sine=duration=2",
                "-pix_fmt",
                "yuv420p",
            ])
            .args(["-c:v", "libx264", "-c:a", "aac", "-shortest"])
            .arg(&media)
            .status()
            .unwrap();
        assert!(made.success());
        let media = std::fs::read(media).unwrap();
        server.mock(|when, then| {
            when.path(format!("/{height}.ts"));
            then.header("content-type", "video/mp2t").body(media);
        });
        let part =
            format!("#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2,\n/{height}.ts\n#EXT-X-ENDLIST\n");
        server.mock(|when, then| {
            when.path(format!("/{height}.m3u8"));
            then.header("content-type", "application/vnd.apple.mpegurl")
                .body(part);
        });
        let size = format!("{}x{height}", height * 2);
        list += &format!(
            "#EXT-X-STREAM-INF:BANDWIDTH={rate},RESOLUTION={size},CODECS=\"avc1.64001e,mp4a.40.2\"\n\
             /{height}.m3u8\n"
        );
    }
    server.mock(|when, then| {
        when.path("/song.m3u8");
        then.header("content-type", "application/vnd.apple.mpegurl")
            .body(list);
    });
    let url = server.url("/song.m3u8");
    let probed = |file: &str, what: &str| {
        let probe = std::process::Command::new(bin.join("ffprobe"))
            .args(["-v", "error", "-show_entries", what, "-of", "csv=p=0"])
            .arg(file)
            .output()
            .unwrap();
        String::from_utf8_lossy(&probe.stdout).trim().to_owned()
    };
    let mut names = vec![];
    for (preset, height, rate) in [
        ("m4a", None, None),
        ("other-mp3-320", None, Some(320)),
        ("other-custom-1", None, Some(96)),
        ("fit-240", Some(240), None),
        ("fit-144", Some(144), None),
        ("other-custom-2", Some(144), None),
    ] {
        let id = h.jobs.enqueue(req(&url, preset)).await.unwrap().id;
        let job = h.wait_terminal(&id).await;
        assert_eq!(job.stage, JobStage::Done, "{job:#?}");
        let file = job.filepath.expect(preset);
        let name = Path::new(&file).file_name().unwrap();
        names.push(name.to_string_lossy().into_owned());
        if let Some(height) = height {
            let tall = probed(&file, "stream=height");
            assert!(tall.contains(&height.to_string()), "{file}: {tall}");
        }
        if let Some(rate) = rate {
            let bits: f64 = probed(&file, "format=bit_rate").parse().unwrap();
            let rate = f64::from(rate) * 1000.0;
            assert!((bits / rate - 1.0).abs() < 0.25, "{file}: {bits}");
        }
    }
    println!("{names:#?}");
    let ends = [
        ".m4a",
        " (MP3 320k).mp3",
        " (Ligera, MP3 96k).mp3",
        " (240p).mp4",
        " (144p).mp4",
        // This site has it whole, so it stays in MP4.
        " (Para la tele, 144p).mp4",
    ];
    for (name, end) in names.iter().zip(ends) {
        assert!(name.ends_with(end), "{names:?}");
    }
    assert_eq!(h.catalog().len(), ends.len());
}

/// The same with the real yt-dlp, which is the one that takes the second for downloaded. Run with:
/// `YMD_TEST_YTDLP=/path/to/yt-dlp cargo test -p ymd-core --features test-support --test jobs_queue -- --ignored`
/// ffmpeg and ffprobe must be next to it. The videos and their pages are made here.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs YMD_TEST_YTDLP"]
async fn real_ytdlp_keeps_two_videos_with_the_same_title() {
    let Some(ytdlp) = std::env::var_os("YMD_TEST_YTDLP").map(PathBuf::from) else {
        return;
    };
    let bin = ytdlp.parent().unwrap().to_path_buf();
    let h = harness_of(
        2,
        Tools {
            ytdlp: Some(ytdlp),
            ffmpeg_dir: Some(bin.clone()),
            ..Tools::default()
        },
    );
    {
        let mut settings = h.env.settings.lock().unwrap();
        settings.filename_template = String::new();
        // These pages don't say the height or the codecs of their videos.
        settings.presets[0].video.max_height = None;
        settings.presets[0].video.container = VideoContainer::Any;
    }
    let server = httpmock::MockServer::start_async().await;
    let mut ids = vec![];
    for round in [[160, 320], [480, 640]] {
        for width in round {
            let media = h.root.join(format!("{width}.mp4"));
            let made = std::process::Command::new(bin.join("ffmpeg"))
                .args(["-v", "error", "-f", "lavfi", "-i"])
                .arg(format!("testsrc=size={width}x120:duration=1"))
                .arg(&media)
                .status()
                .unwrap();
            assert!(made.success());
            let media = std::fs::read(media).unwrap();
            let page = format!(
                r#"<html><head><meta property="og:title" content="Canción: ¿la misma?"></head>
                <body><video src="/media/{width}.mp4"></video></body></html>"#
            );
            server.mock(|when, then| {
                when.path(format!("/watch/{width}"));
                then.header("content-type", "text/html; charset=utf-8")
                    .body(page);
            });
            server.mock(|when, then| {
                when.path(format!("/media/{width}.mp4"));
                then.header("content-type", "video/mp4").body(media);
            });
            let url = server.url(format!("/watch/{width}"));
            ids.push((
                width,
                h.jobs.enqueue(req(&url, "mp4-1080")).await.unwrap().id,
            ));
        }
        for (_, id) in &ids {
            let job = h.wait_terminal(id).await;
            assert_eq!(job.stage, JobStage::Done, "{job:#?}");
        }
    }
    let mut plain = 0;
    for (width, id) in &ids {
        let file = PathBuf::from(h.job(id).await.filepath.unwrap());
        let probe = std::process::Command::new(bin.join("ffprobe"))
            .args(["-v", "error", "-show_entries", "stream=width"])
            .args(["-of", "csv=p=0"])
            .arg(&file)
            .output()
            .unwrap();
        let name = file.file_name().unwrap().to_string_lossy();
        println!("{width}: {name}");
        assert!(String::from_utf8_lossy(&probe.stdout).contains(&width.to_string()));
        plain += usize::from(!name.contains(&format!("[{width}-1]")));
    }
    assert_eq!(plain, 1, "only the first one has the name to itself");
    assert!(h.catalog().iter().all(|i| i.exists));
    assert_eq!(h.catalog().len(), ids.len());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_an_id_that_ymd_added_comes_off() {
    let h = harness(1);
    // The user's template asks for it.
    let first = h.jobs.enqueue(req("fake://success", "mp4-1080")).await;
    h.wait_terminal(&first.unwrap().id).await;
    let named = [(
        "Fake Video [dQw4w9WgXcQ].mp4".to_string(),
        "fake media for dQw4w9WgXcQ\n".to_string(),
    )];
    assert_eq!(videos(&h), named);

    // With the new template, yt-dlp finds that file of before: it keeps its name and its entry.
    h.env.settings.lock().unwrap().filename_template = "%(title)s.%(ext)s".into();
    let again = h.jobs.enqueue(req("fake://success", "mp4-1080")).await;
    let again = h.wait_terminal(&again.unwrap().id).await;
    assert_eq!(videos(&h), named);
    let catalog = h.catalog();
    assert_eq!(catalog.len(), 1);
    assert_eq!(Some(&catalog[0].filepath), again.filepath.as_ref());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_clip_and_a_playlist_lose_the_id_too() {
    let h = harness(2);
    h.env.settings.lock().unwrap().filename_template = "%(title)s.%(ext)s".into();
    let mut section = req("fake://success", "mp4-1080");
    section.clip = clip(90.0, 165.0);
    let section = h.jobs.enqueue(section).await.unwrap();
    let mut list = req("fake://playlist", "mp3-320");
    list.playlist_items = Some(vec![]);
    let list = h.jobs.enqueue(list).await.unwrap();
    let file = h.wait_terminal(&section.id).await.filepath.unwrap();
    assert!(file.ends_with("Fake Video [1.30-2.45].mp4"), "{file}");
    assert_eq!(h.wait_terminal(&list.id).await.stage, JobStage::Done);
    let songs: Vec<_> = h
        .catalog()
        .into_iter()
        .filter(|i| i.filepath.ends_with(".mp3"))
        .collect();
    assert_eq!(songs.len(), 3);
    for song in songs {
        assert!(
            song.exists && !song.filepath.contains(" [fakeid"),
            "{song:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resumed_job_keeps_its_clip() {
    let h = harness(1);
    let mut r = req("fake://hang", "mp4-1080");
    r.clip = clip(1.5, 7.25);
    let first = h.jobs.enqueue(r).await.unwrap();
    let tmp = h.root.join("tmp").join(first.id.to_string());
    hang_pids(&tmp).await;
    h.jobs.shutdown().await;

    let mut rows = h.env.history.pending_list().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].clip, clip(1.5, 7.25));
    rows[0].url = "fake://success".into();
    let fresh = JobManager::new(h.env.clone());
    let resumed = fresh.resume(rows).await;
    assert_eq!(resumed[0].clip, clip(1.5, 7.25));
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let j = fresh.list().into_iter().find(|j| j.id == first.id).unwrap();
        if j.stage.is_terminal() {
            assert_eq!(j.stage, JobStage::Done, "{j:#?}");
            assert!(j.filepath.unwrap().contains(" [0.01-0.07]."));
            break;
        }
        assert!(Instant::now() < deadline);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// ───────────── The album of a download ─────────────

fn named(name: &str) -> Option<AlbumChoice> {
    Some(AlbumChoice::Name(name.into()))
}

/// A whole playlist for an album.
fn list(url: &str, album: Option<AlbumChoice>) -> EnqueueRequest {
    EnqueueRequest {
        playlist_items: Some(vec![]),
        album,
        ..req(url, "mp3-320")
    }
}

impl Harness {
    fn new_album(&self, name: &str) -> i64 {
        let name = AlbumName::new(name).unwrap();
        self.env.history.create_album(&name).unwrap().id
    }

    /// `(name, how many entries)`.
    fn albums(&self) -> Vec<(String, u64)> {
        let albums = self.env.history.albums().unwrap().into_iter();
        albums.map(|album| (album.name, album.count)).collect()
    }

    /// What the row of the only unfinished download has.
    fn waiting_album(&self) -> Option<AlbumChoice> {
        let mut rows = self.env.history.pending_list().unwrap();
        assert_eq!(rows.len(), 1, "{rows:#?}");
        rows.remove(0).album
    }

    /// Until `n` files are in the catalog.
    async fn filed(&self, n: usize) {
        self.wait("the files", |_| self.catalog().len() == n).await;
    }

    async fn ends(&self, id: &JobId, stage: JobStage) -> Job {
        let ended = self.wait_terminal(id).await;
        assert_eq!(ended.stage, stage, "{ended:#?}");
        ended
    }
}

/// `[("Familia", 2)]`, as `Harness::albums` has it.
fn albums(albums: &[(&str, u64)]) -> Vec<(String, u64)> {
    let albums = albums.iter();
    albums.map(|(name, n)| (name.to_string(), *n)).collect()
}

/// F7.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_download_goes_in_its_album() {
    let h = harness(1);
    let family = h.new_album("Familia");
    let trips = h.new_album("Viajes");
    let into = |album| EnqueueRequest {
        album,
        ..req("fake://success", "mp4-1080")
    };
    let job = h.jobs.enqueue(into(Some(AlbumChoice::Id(family)))).await;
    h.ends(&job.unwrap().id, JobStage::Done).await;
    assert_eq!(h.catalog()[0].albums, [family]);

    // Downloaded again, it is one entry in the albums it had and in the new one.
    let job = h.jobs.enqueue(into(named("viajes"))).await.unwrap();
    h.ends(&job.id, JobStage::Done).await;
    let catalog = h.catalog();
    assert_eq!(
        (catalog.len(), &*catalog[0].albums),
        (1, &[family, trips][..])
    );

    // Without an album nothing changes, and what goes in one that is gone is in the catalog.
    let job = h.jobs.enqueue(into(None)).await.unwrap();
    h.ends(&job.id, JobStage::Done).await;
    assert_eq!(h.catalog()[0].albums, [family, trips]);
    h.env.history.delete_album(trips).unwrap();
    let job = h.jobs.enqueue(into(Some(AlbumChoice::Id(trips)))).await;
    let done = h.ends(&job.unwrap().id, JobStage::Done).await;
    assert!(!done.not_filed && !done.no_album, "{done:#?}");
    assert_eq!(h.catalog()[0].albums, [family]);
    assert_eq!(h.albums(), albums(&[("Familia", 1)]));
}

/// F8.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_makes_its_album_with_the_first_file() {
    let h = harness(1);
    // Nothing was saved, so there is no album.
    for url in ["fake://error-bot", "fake://hang"] {
        let job = h.jobs.enqueue(list(url, named("Mix"))).await.unwrap();
        if url == "fake://hang" {
            hang_pids(&h.tmp_of(&job.id)).await;
            h.jobs.cancel(&job.id).await.unwrap();
        }
        h.wait_terminal(&job.id).await;
        wait_no_pending(&h.env.history).await;
        assert_eq!(h.albums(), []);
    }

    let job = list("fake://playlist-hang", named("Mix"));
    let job = h.jobs.enqueue(job).await.unwrap();
    assert_eq!((h.albums(), h.waiting_album()), (vec![], named("Mix")));
    h.second_item(&job.id).await;
    h.filed(1).await;
    assert_eq!(h.albums(), albums(&[("Mix", 1)]));
    let id = h.env.history.albums().unwrap()[0].id;
    assert_eq!(h.waiting_album(), Some(AlbumChoice::Id(id)));
    h.jobs.pause(&[job.id]);
    h.wait_stage(&job.id, JobStage::Paused).await;
    h.jobs.unpause(&[job.id]);
    h.ends(&job.id, JobStage::Done).await;
    assert_eq!(h.albums(), albums(&[("Mix", 3)]));
}

/// F8: whoever is second finds the album there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lists_with_the_same_name_share_an_album() {
    let h = harness(4);
    let mut jobs = Vec::new();
    for (folder, name) in ["Mix", "mix", " MIX ", "Mix\u{202e}"].iter().enumerate() {
        let folder = h.root.join(folder.to_string());
        let job = EnqueueRequest {
            output_dir: Some(folder.to_string_lossy().into_owned()),
            ..list("fake://playlist/1", named(name))
        };
        jobs.push(h.jobs.enqueue(job).await.unwrap().id);
    }
    for id in &jobs {
        let done = h.ends(id, JobStage::Done).await;
        assert!(!done.not_filed, "{done:#?}");
    }
    let made = h.albums();
    assert_eq!((made.len(), made[0].1), (1, 12), "{made:?}");
}

/// F9.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_album_waits_with_the_download() {
    let h = harness(1);
    // ymd closes before the first file: what waits is the name.
    let early = list("fake://hang-once", named("Antes"));
    let early = h.jobs.enqueue(early).await.unwrap();
    hang_pids(&h.tmp_of(&early.id)).await;
    h.jobs.shutdown().await;
    assert_eq!((h.albums(), h.waiting_album()), (vec![], named("Antes")));
    let h = h.reopened();
    h.jobs.resume(h.env.history.pending_list().unwrap()).await;
    h.ends(&early.id, JobStage::Done).await;
    wait_no_pending(&h.env.history).await;
    assert_eq!(h.albums(), albums(&[("Antes", 1)]));

    // After it, what waits is the album, whatever its name is now.
    let job = list("fake://playlist-hang", named("Mix"));
    let job = h.jobs.enqueue(job).await.unwrap();
    h.second_item(&job.id).await;
    h.filed(2).await;
    let mix = h.env.history.albums().unwrap();
    let mix = mix.iter().find(|a| a.name == "Mix").unwrap().id;
    let study = AlbumName::new("Estudio").unwrap();
    h.env.history.rename_album(mix, &study).unwrap();
    h.jobs.shutdown().await;
    let h = h.reopened();
    h.jobs.resume(h.env.history.pending_list().unwrap()).await;
    h.ends(&job.id, JobStage::Done).await;
    assert_eq!(h.albums(), albums(&[("Antes", 1), ("Estudio", 3)]));
}

/// F9: a retry is another download, and it goes on in the same album.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_retry_goes_on_in_the_same_album() {
    let h = harness(1);
    // The second one is not available.
    let job = list("fake://playlist-fail", named("Mix"));
    let job = h.jobs.enqueue(job).await.unwrap();
    h.ends(&job.id, JobStage::Error).await;
    assert_eq!(h.albums(), albums(&[("Mix", 2)]));
    let mix = h.env.history.albums().unwrap()[0].id;
    let study = AlbumName::new("Estudio").unwrap();
    h.env.history.rename_album(mix, &study).unwrap();
    let again = h.jobs.retry(&job.id).await.unwrap();
    h.ends(&again.id, JobStage::Error).await;
    assert_eq!(h.albums(), albums(&[("Estudio", 2)]));
    // Without the album, nor does a retry bring it back.
    h.env.history.delete_album(mix).unwrap();
    let again = h.jobs.retry(&again.id).await.unwrap();
    h.ends(&again.id, JobStage::Error).await;
    assert_eq!((h.albums(), h.catalog().len()), (vec![], 2));

    // One that saved nothing still has the name to make.
    let job = list("fake://error-bot", named("Otra"));
    let job = h.jobs.enqueue(job).await.unwrap();
    h.ends(&job.id, JobStage::Error).await;
    wait_no_pending(&h.env.history).await;
    h.jobs
        .set_start_at(Some(chrono::Utc::now() + chrono::Duration::hours(1)));
    h.jobs.retry(&job.id).await.unwrap();
    assert_eq!(h.waiting_album(), named("Otra"));
}

/// F9.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_deleted_album_does_not_come_back() {
    // Goes on in this session, or in the next one.
    for closes in [false, true] {
        let mut h = harness(1);
        let job = list("fake://playlist-hang", named("Mix"));
        let job = h.jobs.enqueue(job).await.unwrap();
        h.second_item(&job.id).await;
        h.filed(1).await;
        let mix = h.env.history.albums().unwrap()[0].id;
        h.env.history.delete_album(mix).unwrap();
        // Not even in another one with that name.
        h.new_album("Mix");
        if closes {
            h.jobs.shutdown().await;
            h = h.reopened();
            h.jobs.resume(h.env.history.pending_list().unwrap()).await;
        } else {
            h.jobs.pause(&[job.id]);
            h.wait_stage(&job.id, JobStage::Paused).await;
            h.jobs.unpause(&[job.id]);
        }
        let done = h.ends(&job.id, JobStage::Done).await;
        assert!(!done.no_album, "it is not for lack of room");
        assert_eq!(h.albums(), albums(&[("Mix", 0)]));
        let catalog = h.catalog();
        assert_eq!(catalog.len(), 3);
        assert!(catalog.iter().all(|item| item.albums.is_empty()));
    }
}

/// A file that the catalog could not store makes no album. The next one does.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_album_is_made_with_the_first_file_that_is_noted() {
    let h = harness(1);
    *h.env.catalog_full.lock().unwrap() = true;
    let job = list("fake://playlist-hang", named("Mix"));
    let job = h.jobs.enqueue(job).await.unwrap();
    h.wait("the file with no entry", |jobs| jobs[0].not_filed)
        .await;
    assert_eq!((h.albums(), h.waiting_album()), (vec![], named("Mix")));
    *h.env.catalog_full.lock().unwrap() = false;
    h.second_item(&job.id).await;
    h.jobs.pause(&[job.id]);
    h.wait_stage(&job.id, JobStage::Paused).await;
    h.jobs.unpause(&[job.id]);
    h.ends(&job.id, JobStage::Done).await;
    assert_eq!(h.albums(), albums(&[("Mix", 3)]));
}

/// S3: there are 500, and a list wants one more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_room_for_its_album_a_list_is_only_in_the_catalog() {
    let h = harness(1);
    for n in 0..500 {
        h.new_album(&format!("Álbum {n}"));
    }
    let job = list("fake://playlist-hang", named("Mix"));
    let job = h.jobs.enqueue(job).await.unwrap();
    h.second_item(&job.id).await;
    h.filed(1).await;
    h.wait("to be told", |jobs| jobs[0].no_album).await;
    assert_eq!(h.waiting_album(), None);
    // Half a list in an album helps nobody: it was decided with the first file.
    let first = h.env.history.albums().unwrap()[0].id;
    h.env.history.delete_album(first).unwrap();
    h.jobs.pause(&[job.id]);
    h.wait_stage(&job.id, JobStage::Paused).await;
    h.jobs.unpause(&[job.id]);
    let done = h.ends(&job.id, JobStage::Done).await;
    assert!(done.no_album && !done.not_filed, "{done:#?}");
    assert_eq!((h.catalog().len(), h.albums().len()), (3, 499));
    let told = h.events_of(&job.id);
    let told = told
        .windows(2)
        .filter(|e| !e[0].1.no_album && e[1].1.no_album);
    assert_eq!(told.count(), 1);

    // One that is there takes the files, whether there is room or not.
    h.new_album("Mix");
    let job = list("fake://playlist/1", named("mix"));
    let job = h.jobs.enqueue(job).await.unwrap();
    let done = h.ends(&job.id, JobStage::Done).await;
    assert!(!done.no_album, "{done:#?}");
    assert!(h.albums().contains(&("Mix".into(), 3)));
}

/// S1: a stranger names the playlist.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_queue_cleans_the_name_of_an_album() {
    let h = harness(1);
    h.jobs
        .set_start_at(Some(chrono::Utc::now() + chrono::Duration::hours(1)));
    let endless = "lista ".repeat(1000);
    for (odd, clean) in [
        (r"..\..\x --exec", r"..\..\x --exec"),
        (
            "Mix\u{202e}\u{0}\r\n de\u{feff} Ana\u{1b}[31m",
            "Mix de Ana [31m",
        ),
        (&*endless, endless[..60].trim_end()),
    ] {
        let job = h.jobs.enqueue(list("fake://playlist", named(odd))).await;
        assert_eq!(h.waiting_album(), named(clean));
        h.jobs.cancel(&job.unwrap().id).await.unwrap();
    }
    for nothing in ["", " \n\t ", "\u{202e}\u{200b}"] {
        let refused = h.jobs.enqueue(list("fake://playlist", named(nothing)));
        let refused = CommandError::from(refused.await.unwrap_err());
        assert_eq!(refused.code, ErrorCode::AlbumNameInvalid);
        assert!(h.pending_ids().is_empty());
    }
}
