//! ymd whole and without a window: `App` on a folder of its own, with a fake [`Shell`], fake
//! accounts and `fake-ytdlp` as the tool it finds in its folder.
#![cfg(feature = "test-support")]

use pretty_assertions::assert_eq;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ymd_core::app::{App, Event, Folders, Shell};
use ymd_core::auth::keychain::SecretStore;
use ymd_core::history::{History, PENDING_MAX_AGE_DAYS};
use ymd_core::model::{
    CookieSource, DepId, DepState, EnqueueRequest, Job, JobId, JobStage, Language, OpenTarget,
    PendingJob, SeparateRequest, SeparationOutput, SeparationQuality, SeparationStage, Settings,
    SiteCredential,
};
use ymd_core::paths::exe_name;
use ymd_core::ytdlp::progress::SavedFile;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-ytdlp");

/// What the window was told, in order.
#[derive(Default)]
struct FakeShell {
    told: Mutex<Vec<(&'static str, Value)>>,
}

impl Shell for FakeShell {
    fn emit(&self, event: Event<'_>) {
        let payload = serde_json::to_value(event).unwrap();
        self.told.lock().unwrap().push((event.name(), payload));
    }
    fn locale(&self) -> Option<String> {
        Some("es-HN".into())
    }
    fn clipboard(&self) -> Option<String> {
        None
    }
    fn clear_clipboard(&self) {}
}

struct NoAccounts;

impl SecretStore for NoAccounts {
    fn get(&self, _: &str) -> anyhow::Result<Option<(String, String)>> {
        Ok(None)
    }
    fn set(&self, _: &str, _: &str, _: &str) -> anyhow::Result<()> {
        anyhow::bail!("there is no keychain here")
    }
    fn delete(&self, _: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn list(&self) -> anyhow::Result<Vec<SiteCredential>> {
        Ok(vec![])
    }
}

/// The folders ymd opens on.
struct Home {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Home {
    /// The tools are always in a folder of the test: without `bin_dir` it would be the one of the
    /// person who runs it.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        for name in ["data/tmp", "config", "bin", "Videos", "Music"] {
            std::fs::create_dir_all(root.join(name)).unwrap();
        }
        std::fs::copy(FAKE, root.join("bin").join(exe_name("yt-dlp"))).unwrap();
        let mut settings = ymd_core::settings::defaults(&root.join("Videos"), &root.join("Music"));
        settings.bin_dir = Some(root.join("bin").to_string_lossy().into_owned());
        settings.auto_update = false;
        let home = Self { _dir: dir, root };
        ymd_core::settings::save(&home.settings_file(), &settings).unwrap();
        home
    }

    fn settings_file(&self) -> PathBuf {
        self.root.join("config").join("settings.json")
    }

    fn stored(&self) -> Settings {
        let defaults = ymd_core::settings::defaults(Path::new("/v"), Path::new("/m"));
        ymd_core::settings::load(&self.settings_file(), defaults)
    }

    fn tmp(&self, name: &str) -> PathBuf {
        self.root.join("data").join("tmp").join(name)
    }

    fn history(&self) -> History {
        History::open(&self.root.join("data").join("history.sqlite3")).unwrap()
    }

    /// A download that did not get to its end, with what it had downloaded.
    fn left_unfinished(&self, days_ago: i64) -> JobId {
        let id = JobId::new_v4();
        let since = chrono::Utc::now() - chrono::Duration::days(days_ago);
        let pending: PendingJob = serde_json::from_value(json!({
            "id": id, "seq": 7, "url": "fake://success", "presetId": "mp3-320",
            "playlistItems": null, "outputDir": self.root.join("Music"), "title": "Una",
            "thumbnail": null, "kind": "audio", "createdAt": since.to_rfc3339(),
            "needsSecret": false,
        }))
        .unwrap();
        self.history().pending_save(&pending).unwrap();
        std::fs::create_dir(self.tmp(&id.to_string())).unwrap();
        id
    }

    fn open(&self) -> (Arc<App>, Arc<FakeShell>) {
        let folders = Folders {
            data: self.root.join("data"),
            config: self.root.join("config"),
            videos: self.root.join("Videos"),
            music: self.root.join("Music"),
        };
        let shell = Arc::new(FakeShell::default());
        let app = App::open(folders, shell.clone(), Arc::new(NoAccounts)).unwrap();
        (app, shell)
    }
}

impl FakeShell {
    fn names(&self) -> Vec<&'static str> {
        self.told.lock().unwrap().iter().map(|t| t.0).collect()
    }

    fn payloads(&self, name: &str) -> Vec<Value> {
        let told = self.told.lock().unwrap();
        let mine = told.iter().filter(|t| t.0 == name);
        mine.map(|t| t.1.clone()).collect()
    }
}

fn request(url: &str) -> EnqueueRequest {
    EnqueueRequest {
        url: url.into(),
        preset_id: "mp3-320".into(),
        playlist_items: None,
        output_dir: None,
        video_password: None,
        twofactor: None,
        title: None,
        thumbnail: None,
        clip: None,
    }
}

async fn until(app: &App, id: &JobId, stage: JobStage) {
    let started = Instant::now();
    loop {
        let jobs = app.jobs.list();
        let job = jobs.iter().find(|j| j.id == *id).expect("in the list");
        if job.stage == stage {
            return;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "{job:?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Puts a file in the catalog.
fn file_in(app: &App, home: &Home, name: &str) -> i64 {
    let path = home.root.join("Music").join(name);
    std::fs::write(&path, "100.02 s\n").unwrap();
    let job: Job = serde_json::from_value(json!({
        "id": JobId::new_v4(), "seq": 1, "url": "https://example.com/a", "title": "Una",
        "thumbnail": null, "presetId": "mp3-320", "kind": "audio", "stage": "done",
        "progress": 1.0, "downloadedBytes": null, "totalBytes": null, "speed": null,
        "eta": null, "outputDir": home.root, "filepath": path, "error": null,
        "playlistIndex": null, "playlistCount": null, "createdAt": "2026-12-28T10:00:00Z",
        "finishedAt": null,
    }))
    .unwrap();
    let file = SavedFile {
        path: path.to_string_lossy().into_owned(),
        site: None,
        video_id: None,
        title: None,
        url: None,
        thumbnail: None,
    };
    let preset = &app.core.settings().presets[0];
    app.core.history.record(&job, preset, &file).unwrap();
    let all = serde_json::from_value(json!({
        "search": null, "kind": null, "limit": 10, "offset": 0,
    }))
    .unwrap();
    let items = app.core.history.query(&all).unwrap().items;
    let item = items.iter().find(|i| i.filepath == file.path);
    item.expect("just recorded").id
}

// ───────────────────────────── Opening ─────────────────────────────

#[tokio::test]
async fn opening_cleans_up_what_a_crash_left() {
    let home = Home::new();
    let recent = home.left_unfinished(1);
    let old = home.left_unfinished(PENDING_MAX_AGE_DAYS + 1);
    let orphan = JobId::new_v4();
    std::fs::create_dir(home.tmp(&orphan.to_string())).unwrap();
    let cookies = home.tmp(&format!("cookies-{}.txt", JobId::new_v4().simple()));
    std::fs::write(&cookies, "plain").unwrap();

    let (app, shell) = home.open();
    assert!(!cookies.exists());
    assert!(!home.tmp(&orphan.to_string()).exists());
    assert!(!home.tmp(&old.to_string()).exists());
    assert!(home.tmp(&recent.to_string()).is_dir());
    let pending = app.pending().await.unwrap();
    assert_eq!(pending.iter().map(|p| p.id).collect::<Vec<_>>(), [recent]);
    // Nothing starts by itself.
    assert!(app.jobs.list().is_empty());
    assert!(shell.names().is_empty());
}

/// It can be on a drive that isn't there now: another one can be chosen.
#[tokio::test]
async fn it_opens_without_the_folder_of_the_tools() {
    let home = Home::new();
    let taken = home.root.join("taken");
    std::fs::write(&taken, "a file").unwrap();
    let mut settings = home.stored();
    settings.bin_dir = Some(taken.join("bin").to_string_lossy().into_owned());
    ymd_core::settings::save(&home.settings_file(), &settings).unwrap();
    let (app, _) = home.open();
    assert_eq!(app.core.paths().bin_dir, taken.join("bin"));
}

#[tokio::test]
async fn the_sweep_leaves_what_is_in_use() {
    let home = Home::new();
    let kept = home.left_unfinished(1);
    let (app, _) = home.open();
    let orphan = home.tmp(&JobId::new_v4().to_string());
    std::fs::create_dir(&orphan).unwrap();
    // A probe may be reading it.
    let cookies = home.tmp(&format!("cookies-{}.txt", JobId::new_v4().simple()));
    std::fs::write(&cookies, "plain").unwrap();
    assert_eq!(app.sweep_temporaries(), (1, 0));
    assert!(!orphan.exists() && cookies.exists());
    assert!(home.tmp(&kept.to_string()).is_dir());
}

// ───────────────────────────── Settings ─────────────────────────────

#[tokio::test]
async fn saving_the_settings_applies_them() {
    let home = Home::new();
    let (app, _) = home.open();
    app.remember_tray_notice().await;
    assert!(home.stored().tray_hint_shown);

    let mut new = Settings::clone(&app.core.settings());
    let other = home.root.join("other");
    new.bin_dir = Some(other.to_string_lossy().into_owned());
    new.language = Language::En;
    // The window does not decide this one.
    new.tray_hint_shown = false;
    let saved = app.save_settings(new).await.unwrap();
    assert!(saved.language_changed);
    assert!(saved.settings.tray_hint_shown);
    assert_eq!(app.core.settings(), saved.settings);
    assert_eq!(home.stored(), *saved.settings);
    assert_eq!(app.core.paths().bin_dir, other);
    // The manager looks there too.
    assert!(app
        .core
        .tools()
        .await
        .ytdlp
        .is_none_or(|exe| !exe.starts_with(&home.root)));

    let again = app.save_settings(Settings::clone(&saved.settings)).await;
    assert!(!again.unwrap().language_changed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn saves_at_the_same_time_do_not_mix() {
    let home = Home::new();
    let (app, _) = home.open();
    let saves = (0..12u32).map(|n| {
        let app = Arc::clone(&app);
        tokio::spawn(async move {
            let mut new = Settings::clone(&app.core.settings());
            new.concurrency = 1 + n % 4;
            new.filename_template = format!("%(title)s {n}.%(ext)s");
            app.save_settings(new).await.unwrap();
        })
    });
    for save in saves.collect::<Vec<_>>() {
        save.await.unwrap();
    }
    assert_eq!(home.stored(), *app.core.settings());
}

// ───────────────────────────── The queue ─────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_window_is_told_what_happens_to_a_download() {
    let home = Home::new();
    let (app, shell) = home.open();
    let first = app.jobs.enqueue(request("fake://success")).await.unwrap();
    until(&app, &first.id, JobStage::Done).await;
    app.remove_job(&first.id).await.unwrap();
    let second = app.jobs.enqueue(request("fake://success")).await.unwrap();
    until(&app, &second.id, JobStage::Done).await;
    assert_eq!(app.clear_finished(), [second.id]);
    let gone = [json!(first.id), json!(second.id)];
    assert_eq!(shell.payloads("job://removed"), gone);
    let last = shell.payloads("job://update").pop().unwrap();
    assert_eq!(
        (&last["id"], &last["stage"]),
        (&json!(second.id), &json!("done"))
    );
    assert!(app.jobs.list().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_was_left_unfinished_goes_on_or_is_forgotten() {
    let home = Home::new();
    let (kept, thrown) = (home.left_unfinished(1), home.left_unfinished(2));
    let (app, _) = home.open();
    let resumed = app.resume(&[kept]).await.unwrap();
    assert_eq!(resumed.iter().map(|j| j.id).collect::<Vec<_>>(), [kept]);
    // The one that is back in the list is not offered again, nor can be thrown away from here.
    let pending = app.pending().await.unwrap();
    assert_eq!(pending.iter().map(|p| p.id).collect::<Vec<_>>(), [thrown]);
    app.discard_pending(vec![kept, thrown]).await.unwrap();
    assert!(app.pending().await.unwrap().is_empty());
    assert!(!home.tmp(&thrown.to_string()).exists());
    until(&app, &kept, JobStage::Done).await;
}

#[tokio::test]
async fn the_queue_waits_for_its_time() {
    let home = Home::new();
    let (app, shell) = home.open();
    assert!(app.schedule(Some("mañana")).is_err());
    assert_eq!(app.scheduled(), None);
    let later = "2099-01-01T06:00:00+06:00";
    let stored = Some("2099-01-01T00:00:00Z".to_owned());
    assert_eq!(app.schedule(Some(later)).unwrap(), stored);
    assert_eq!(app.scheduled(), stored);
    let told = shell.payloads("queue://schedule");
    assert_eq!(told, [json!({ "startAt": "2099-01-01T00:00:00Z" })]);
    assert_eq!(app.schedule(Some("  ")).unwrap(), None);
    // One that has passed is no wait.
    assert_eq!(app.schedule(Some("2020-01-01T00:00:00Z")).unwrap(), None);
}

// ───────────────────────────── The tools ─────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tool_in_use_is_not_changed() {
    let home = Home::new();
    let (app, shell) = home.open();
    let job = app.jobs.enqueue(request("fake://sleep")).await.unwrap();
    until(&app, &job.id, JobStage::Downloading).await;
    for refused in [
        app.install_tool(DepId::Ytdlp).await,
        app.remove_tool(DepId::Ytdlp).await,
    ] {
        let why = refused.expect_err("it is in use").detail;
        assert!(why.contains("while downloads are running"), "{why}");
    }
    assert!(home.root.join("bin").join(exe_name("yt-dlp")).is_file());
    assert!(shell.payloads("deps://changed").is_empty());

    app.jobs.cancel(&job.id).await.unwrap();
    until(&app, &job.id, JobStage::Canceled).await;
    let report = app.remove_tool(DepId::Ytdlp).await.unwrap();
    let ytdlp = report.deps.iter().find(|d| d.id == DepId::Ytdlp).unwrap();
    assert_ne!(ytdlp.state, DepState::Installed);
    assert_eq!(shell.payloads("deps://changed").len(), 1);
}

#[tokio::test]
async fn it_installs_only_for_a_run_that_waits_for_it() {
    let home = Home::new();
    let (app, _) = home.open();
    let nobody = JobId::new_v4();
    assert!(app.install_translator_for(&nobody).await.is_err());
    assert!(app.install_separator_for(&nobody).await.is_err());
}

#[tokio::test]
async fn it_does_not_update_by_itself_when_told_not_to() {
    let home = Home::new();
    let (app, shell) = home.open();
    app.auto_update().await;
    assert!(shell.names().is_empty());
}

// ───────────────────────────── The catalog ─────────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_is_made_from_an_entry_goes_with_it() {
    let home = Home::new();
    let (app, shell) = home.open();
    let item_id = file_in(&app, &home, "a.mp3");
    let run = app.separations.start(SeparateRequest {
        item_id,
        outputs: vec![SeparationOutput::Vocals],
        quality: SeparationQuality::Fast,
    });
    let run = run.await.unwrap();
    // Without the separator it stays there to say so.
    let started = Instant::now();
    while app.separations.list()[0].stage != SeparationStage::Error {
        assert!(started.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    app.forget(move |h| h.delete(item_id)).await.unwrap();
    assert!(app.separations.list().is_empty());
    let last = shell.payloads("separation://update").pop().unwrap();
    assert_eq!(
        (&last["runId"], &last["stage"]),
        (&json!(run.run_id), &json!("canceled"))
    );
}

#[tokio::test]
async fn only_what_ymd_knows_can_be_opened() {
    let home = Home::new();
    let (app, _) = home.open();
    let id = file_in(&app, &home, "a.mp3");
    let path = |target| app.path_of(&target).unwrap().map(PathBuf::from);
    let song = home.root.join("Music").join("a.mp3");
    assert_eq!(path(OpenTarget::History { id }), Some(song));
    assert_eq!(path(OpenTarget::BinDir), Some(home.root.join("bin")));
    assert_eq!(path(OpenTarget::DataDir), Some(home.root.join("data")));
    let voice = |folder| OpenTarget::Separation {
        id,
        output: SeparationOutput::Vocals,
        folder,
    };
    for unknown in [
        OpenTarget::Job {
            id: JobId::new_v4(),
        },
        OpenTarget::History { id: id + 1 },
        OpenTarget::Transcript { id },
        voice(false),
        voice(true),
    ] {
        assert_eq!(path(unknown), None);
    }
}

// ───────────────────────────── The rest ─────────────────────────────

#[tokio::test]
async fn the_diagnostics_say_nothing_of_the_person() {
    let home = Home::new();
    let (app, _) = home.open();
    file_in(&app, &home, "Un título.mp3");
    let out = home.root.join("informe");
    let made = app.export_diagnostics(out, "11".into()).await.unwrap();
    assert_eq!(made, home.root.join("informe.zip"));
    let mut zip = zip::ZipArchive::new(std::fs::File::open(made).unwrap()).unwrap();
    let info = std::io::read_to_string(zip.by_name("info.txt").unwrap()).unwrap();
    assert!(
        info.contains(env!("CARGO_PKG_VERSION")) && info.contains("es-HN"),
        "{info}"
    );
    for private in ["Un título", &*home.root.to_string_lossy()] {
        assert!(!info.contains(private), "{info}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cookie_source_is_tested_without_saving_it() {
    let home = Home::new();
    let (app, _) = home.open();
    let before = home.stored();
    let tested = app.test_cookies(CookieSource::Extension).await.unwrap();
    assert!(tested.ok, "{:?}", tested.error);
    assert_eq!(home.stored(), before);
    let left = std::fs::read_dir(home.root.join("data").join("tmp")).unwrap();
    assert_eq!(left.count(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_keeps_what_can_go_on() {
    let home = Home::new();
    let (app, _) = home.open();
    let job = app.jobs.enqueue(request("fake://sleep")).await.unwrap();
    until(&app, &job.id, JobStage::Downloading).await;
    app.shutdown().await;
    drop(app);
    let (app, _) = home.open();
    let pending = app.pending().await.unwrap();
    assert_eq!(pending.iter().map(|p| p.id).collect::<Vec<_>>(), [job.id]);
}
