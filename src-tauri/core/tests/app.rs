//! ymd whole and without a window: `App` on a folder of its own, with a fake [`Shell`], fake
//! accounts and `fake-ytdlp` as the tool it finds in its folder.
#![cfg(feature = "test-support")]

use pretty_assertions::assert_eq;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ymd_core::app::catalog::Shown;
use ymd_core::app::own::MOST;
use ymd_core::app::remove_all::Places;
use ymd_core::app::{App, Event, Folders, Shell};
use ymd_core::auth::jar;
use ymd_core::auth::keychain::{OsKeychain, SecretStore};
use ymd_core::auth::vault::{MemoryVault, Vault, SERVICE};
use ymd_core::deps::catalog::Platform;
use ymd_core::deps::manifest::{Entry, Manifest};
use ymd_core::deps::{former, karaoke, separator};
use ymd_core::history::albums::AlbumName;
use ymd_core::history::songs::{Lyrics, Song};
use ymd_core::history::{History, PENDING_MAX_AGE_DAYS};
use ymd_core::karaoke::skins::program::LIMIT;
use ymd_core::model::{
    AlbumChoice, AlbumItemsChange, CmdResult, CookieSource, DepId, DepState, EnqueueRequest,
    ErrorCode, FilesAdded, HistoryItem, IncludedArt, Job, JobId, JobStage, KaraokeLyricsFrom,
    KaraokePrepRequest, KaraokeStage, Language, LyricLine, LyricsMarks, LyricsSource, MediaKind,
    OpenTarget, PendingJob, SeparateRequest, SeparationOutput, SeparationQuality, SeparationStage,
    Settings, SiteCredential, TranscribeRequest, TranscriptStage,
};
use ymd_core::paths::exe_name;
use ymd_core::rooms::{cloud, RoomsEnv};
use ymd_core::telegram::key::Secret;
use ymd_core::ytdlp::progress::SavedFile;

#[path = "support/child.rs"]
mod child;
#[path = "support/fake.rs"]
mod fake;
#[path = "support/folder.rs"]
mod folder;

/// What the window was told, in order.
#[derive(Default)]
struct FakeShell {
    told: Mutex<Vec<(&'static str, Value)>>,
    /// The pages, folders and files that were opened.
    opened: Mutex<Vec<String>>,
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
    fn open_page(&self, page: &str) -> CmdResult<()> {
        self.opened.lock().unwrap().push(page.into());
        Ok(())
    }
    fn open_folder(&self, folder: &Path) -> CmdResult<()> {
        let folder = folder.to_string_lossy().into_owned();
        self.opened.lock().unwrap().push(folder);
        Ok(())
    }
    fn show_file(&self, file: &Path) -> CmdResult<()> {
        self.open_folder(file)
    }
}

/// The site, the user and the password of each one.
#[derive(Default)]
struct Accounts(Mutex<Vec<[String; 3]>>);

impl SecretStore for Accounts {
    fn get(&self, _: &str) -> anyhow::Result<Option<(String, String)>> {
        Ok(None)
    }
    fn set(&self, site: &str, user: &str, password: &str) -> anyhow::Result<()> {
        let account = [site, user, password].map(String::from);
        self.0.lock().unwrap().push(account);
        Ok(())
    }
    fn delete(&self, site: &str) -> anyhow::Result<()> {
        self.0.lock().unwrap().retain(|account| account[0] != site);
        Ok(())
    }
    fn list(&self) -> anyhow::Result<Vec<SiteCredential>> {
        let accounts = self.0.lock().unwrap();
        let accounts = accounts.iter().map(|[site, user, _]| SiteCredential {
            extractor: site.clone(),
            username: user.clone(),
        });
        Ok(accounts.collect())
    }
}

/// The folders ymd opens on.
struct Home {
    root: PathBuf,
}

impl Home {
    /// The tools are always in a folder of the test: without `bin_dir` it would be the one of the
    /// person who runs it.
    fn new() -> Self {
        let root = folder::new();
        for name in ["data/tmp", "config", "bin", "Videos", "Music"] {
            std::fs::create_dir_all(root.join(name)).unwrap();
        }
        fake::put(&root.join("bin").join(exe_name("yt-dlp")));
        let mut settings = ymd_core::settings::defaults(&root.join("Videos"), &root.join("Music"));
        settings.bin_dir = Some(root.join("bin").to_string_lossy().into_owned());
        settings.auto_update = false;
        let home = Self { root };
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

    /// Notes the program of Karaoke that is there as one that ymd installed.
    fn note_karaoke(&self) {
        let entry = Entry {
            tag: karaoke::VERSION.into(),
            revision: karaoke::VERSION.into(),
            asset: "program.tar.gz".into(),
            verified: true,
            installed_at: "2026-12-29T10:00:00Z".into(),
            files: vec![exe_name("ymd-karaoke")],
        };
        let manifest = Manifest {
            deps: [("karaoke".into(), entry)].into(),
            ..Manifest::default()
        };
        manifest.save(&self.root.join("bin")).unwrap();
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
        self.open_with(Arc::default())
    }

    fn open_with(&self, accounts: Arc<Accounts>) -> (Arc<App>, Arc<FakeShell>) {
        let folders = Folders {
            data: self.root.join("data"),
            config: self.root.join("config"),
            videos: self.root.join("Videos"),
            music: self.root.join("Music"),
        };
        let shell = Arc::new(FakeShell::default());
        let vault = Arc::new(MemoryVault::default());
        let app = App::open(folders, shell.clone(), accounts, vault).unwrap();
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
        album: None,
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
    file_from(app, home, name, "https://example.com/a")
}

fn file_from(app: &App, home: &Home, name: &str, url: &str) -> i64 {
    let path = home.root.join("Music").join(name);
    std::fs::write(&path, "100.02 s\n").unwrap();
    let job: Job = serde_json::from_value(json!({
        "id": JobId::new_v4(), "seq": 1, "url": url, "title": "Una",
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

/// Asks for the voice of a file. There is no separator: the run fails, and stays to say so.
async fn separation_that_fails(app: &App, item_id: i64) -> JobId {
    let run = app.separations.start(SeparateRequest {
        item_id,
        outputs: vec![SeparationOutput::Vocals],
        quality: SeparationQuality::Fast,
    });
    let run_id = run.await.unwrap().run_id;
    wait_for("the separation", || {
        app.separations.list()[0].stage == SeparationStage::Error
    })
    .await;
    run_id
}

/// The same of its text, without looking for captions.
async fn transcript_that_fails(app: &App, item_id: i64) -> JobId {
    let run = app.transcripts.start(TranscribeRequest {
        item_id,
        language: None,
        use_captions: false,
        translate_to: None,
        video: false,
    });
    let run_id = run.await.unwrap().run_id;
    wait_for("the transcript", || {
        app.transcripts.list()[0].stage == TranscriptStage::Error
    })
    .await;
    run_id
}

async fn wait_for(what: &str, there: impl Fn() -> bool) {
    let started = Instant::now();
    while !there() {
        assert!(started.elapsed() < Duration::from_secs(20), "{what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

// ───────────────────────────── Opening ─────────────────────────────

/// What people have in their keychain since the version that first wrote it. With another name, or
/// read in another way, they would lose their accounts, their cookies, their bot or their server.
#[test]
fn the_entries_keep_their_names() {
    assert_eq!(SERVICE, "ymd");
    assert_eq!(Secret::Bot.entry(), "telegram bot");
    assert_eq!(Secret::App.entry(), "telegram app");
    assert_eq!(cloud::ENTRY, "room server");

    let vault = Arc::new(MemoryVault::default());
    let account = r#"{"username":"me","password":"p\"w"}"#;
    vault.set("vimeo", account).unwrap();
    vault.set("cookie-jar-key", &"07".repeat(32)).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let accounts = OsKeychain {
        vault: vault.clone(),
        index_file: dir.path().join("accounts.json"),
    };
    let found = accounts.get("Vimeo").unwrap();
    assert_eq!(found, Some(("me".into(), "p\"w".into())));
    assert_eq!(jar::key_in(&*vault), Some([7; 32]));

    // And they are written the same.
    accounts.set("Dropout", "me", "p\"w").unwrap();
    assert_eq!(vault.has("dropout").as_deref(), Some(account));
    accounts.delete("vimeo").unwrap();
    assert_eq!(vault.list().unwrap(), ["cookie-jar-key", "dropout"]);
}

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
    // Those of the add-ons, that are in no table.
    let item = file_in(&app, &home, "a.mp3");
    let runs = [
        separation_that_fails(&app, item).await,
        transcript_that_fails(&app, item).await,
    ];
    for run in runs {
        std::fs::create_dir(home.tmp(&run.to_string())).unwrap();
    }
    // A probe may be reading it.
    let cookies = home.tmp(&format!("cookies-{}.txt", JobId::new_v4().simple()));
    std::fs::write(&cookies, "plain").unwrap();
    assert_eq!(app.sweep_temporaries(), (1, 0));
    assert!(!orphan.exists() && cookies.exists());
    for used in [kept, runs[0], runs[1]] {
        assert!(home.tmp(&used.to_string()).is_dir());
    }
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
    // What ymd downloaded to the one before is still there, for whoever removes ymd.
    let config = home.root.join("config");
    assert_eq!(former::read(&config).unwrap(), [home.root.join("bin")]);
    // The manager looks there too.
    assert!(app
        .core
        .tools()
        .await
        .ytdlp
        .is_none_or(|exe| !exe.starts_with(&home.root)));

    let again = app.save_settings(Settings::clone(&saved.settings)).await;
    assert!(!again.unwrap().language_changed);
    assert_eq!(former::read(&config).unwrap(), [home.root.join("bin")]);
}

// ───────────────────────────── Removing ymd ─────────────────────────────

#[tokio::test]
async fn it_says_what_goes_and_what_stays() {
    let home = Home::new();
    let file = |name: &str, bytes: usize| {
        let file = home.root.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, vec![1; bytes]).unwrap();
        file
    };
    home.note_karaoke();
    let (app, _) = home.open();
    for name in ["here.mp4", "gone.mp4"] {
        file_in(&app, &home, name);
    }
    std::fs::remove_file(home.root.join("Music/gone.mp4")).unwrap();
    file(&format!("bin/{}.old", exe_name("ymd-karaoke")), 1_000);
    file("data/karaoke/1/vocals.ogg", 2_000);
    file("data/characters/xolo/body.png", 3_000);
    file("cache/EBWebView/History", 4_000);

    let places = Places {
        data: home.root.join("data"),
        config: home.root.join("config"),
        tools: home.root.join("own tools"),
        window: vec![home.root.join("cache/EBWebView")],
        temp: None,
    };
    let preview = app.removal_preview(places, true).await.unwrap();
    assert!(preview.tools_bytes >= 1_000);
    assert_eq!(preview.songs_bytes, 5_000);
    assert!(preview.data_bytes > 4_000);
    assert_eq!(preview.downloads, 1);
    assert!(!preview.room_server && !preview.telegram_bot && preview.uninstaller);
    // It only looks.
    assert!(home.root.join("data/karaoke/1/vocals.ogg").exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn more_downloads_at_once_start_at_once() {
    let home = Home::new();
    let mut one = home.stored();
    one.concurrency = 1;
    ymd_core::settings::save(&home.settings_file(), &one).unwrap();
    let (app, _) = home.open();
    let first = app.jobs.enqueue(request("fake://sleep")).await.unwrap();
    until(&app, &first.id, JobStage::Downloading).await;
    let second = app.jobs.enqueue(request("fake://sleep")).await.unwrap();
    until(&app, &second.id, JobStage::Queued).await;
    one.concurrency = 2;
    app.save_settings(one).await.unwrap();
    until(&app, &second.id, JobStage::Downloading).await;
    app.shutdown().await;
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

/// What a room asks for is only its sound, and it comes even if it was downloaded and deleted once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_song_of_a_room_is_a_download_like_any_other() {
    let home = Home::new();
    let (app, shell) = home.open();
    for (usual, archive, preset) in [
        ("best", false, "m4a"),
        ("mp3-320", false, "mp3-320"),
        ("best", true, "other-m4a"),
    ] {
        app.core.update_settings(|settings| {
            settings.default_preset_id = usual.into();
            settings.use_download_archive = archive;
        });
        let id = app.core.download("fake://success").await.unwrap();
        until(&app, &id, JobStage::Done).await;
        assert_eq!(app.jobs.job(&id).unwrap().preset_id, preset);
    }
    assert!(shell.names().contains(&"job://update"));
    assert!(app.rooms.room().is_none());
    // Until nobody has the database open, Windows does not delete it.
    app.shutdown().await;
    let core = Arc::downgrade(&app.core);
    drop(app);
    wait_for("everything to close", || core.strong_count() == 0).await;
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

/// Neither what it is using, nor what it will need further on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_tools_of_a_transcript_stay_while_it_works() {
    let home = Home::new();
    for tool in ["ffmpeg", "ffprobe"] {
        fake::put(&home.root.join("bin").join(exe_name(tool)));
    }
    let (app, _) = home.open();
    // The site never says which captions it has.
    let item_id = file_from(&app, &home, "a.mp3", "fake://sleep");
    let run = app.transcripts.start(TranscribeRequest {
        item_id,
        language: None,
        use_captions: true,
        translate_to: Some("en".into()),
        video: false,
    });
    let run_id = run.await.unwrap().run_id;
    wait_for("the captions", || {
        app.transcripts.list()[0].stage == TranscriptStage::Captions
    })
    .await;
    for (tool, whose) in [
        (DepId::Transcriber, "transcrib"),
        (DepId::Translator, "translat"),
    ] {
        let why = app.remove_tool(tool).await.expect_err("in use").detail;
        assert!(why.contains(whose), "{why}");
    }
    app.transcripts.cancel(&run_id);
    for tool in [DepId::Transcriber, DepId::Translator] {
        app.remove_tool(tool).await.unwrap();
    }
}

#[tokio::test]
async fn it_installs_only_for_a_run_that_waits_for_it() {
    let home = Home::new();
    let (app, _) = home.open();
    let nobody = JobId::new_v4();
    for refused in [
        app.install_translator_for(&nobody).await,
        app.install_separator_for(&nobody).await,
        app.install_karaoke_for(&nobody).await,
    ] {
        let why = refused.expect_err("nobody waits for it").detail;
        assert!(why.contains("is not waiting for"), "{why}");
    }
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
    let separation = separation_that_fails(&app, item_id).await;
    let transcript = transcript_that_fails(&app, item_id).await;
    app.forget(move |h| h.delete(item_id)).await.unwrap();
    assert!(app.separations.list().is_empty() && app.transcripts.list().is_empty());
    for (event, run_id) in [
        ("separation://update", separation),
        ("transcript://update", transcript),
    ] {
        let last = shell.payloads(event).pop().unwrap();
        assert_eq!(
            (&last["runId"], &last["stage"]),
            (&json!(run_id), &json!("canceled"))
        );
    }
}

fn song_in(folder: JobId) -> Song {
    Song {
        folder,
        ms: 1000,
        has_voice: true,
        lyrics: Lyrics {
            source: LyricsSource::Pasted,
            marks: LyricsMarks::Lines,
            reviewed: true,
            lines: vec![LyricLine {
                start: 0,
                end: 900,
                words: vec![],
                sure: true,
            }],
        },
    }
}

/// F11, with what is left of a song that nothing had time to delete.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_song_of_karaoke_goes_with_its_entry() {
    let home = Home::new();
    let folder = |song: &Song| home.root.join("data/karaoke").join(song.folder.to_string());
    let song = || {
        let song = song_in(JobId::new_v4());
        std::fs::create_dir_all(folder(&song)).unwrap();
        song
    };
    let (kept, left) = (song(), song());
    let (app, shell) = home.open();
    // Nobody had put them in the catalog.
    assert!(!folder(&kept).exists() && !folder(&left).exists());
    for song in [&kept, &left] {
        std::fs::create_dir_all(folder(song)).unwrap();
    }
    let item_id = file_in(&app, &home, "a.mp3");
    assert!(app.core.history.save_song(item_id, &kept).unwrap());
    app.sweep_temporaries();
    assert!(folder(&kept).exists() && !folder(&left).exists());
    assert_eq!(app.karaoke.songs().await.unwrap()[0].item_id, item_id);

    app.forget(move |h| h.delete(item_id)).await.unwrap();
    assert!(!folder(&kept).exists());
    assert!(app.karaoke.songs().await.unwrap().is_empty());
    assert_eq!(shell.payloads("karaoke://songs").len(), 1);
}

/// F12: who changes the albums in the catalog sees it in Karaoke, that hears of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn karaoke_hears_that_the_albums_change() {
    let home = Home::new();
    let (app, shell) = home.open();
    let item_id = file_in(&app, &home, "a.mp3");
    let history = &app.core.history;
    let song = song_in(JobId::new_v4());
    assert!(history.save_song(item_id, &song).unwrap());
    let name = AlbumName::new("Para cantar").unwrap();
    let album = history.create_album(&name).unwrap().id;
    let change = |add: i64| AlbumItemsChange {
        item_ids: vec![item_id],
        add: vec![add],
        remove: vec![],
    };
    let told = || shell.payloads("karaoke://songs").len();
    let albums = || async { app.karaoke.songs().await.unwrap().remove(0).albums };

    let into = change(album);
    let changed = app.change_albums(move |h| h.change_album_items(&into));
    changed.await.unwrap();
    assert_eq!((told(), albums().await), (1, vec![album]));
    // What could not be done changes nothing.
    let nowhere = change(99);
    let failed = app.change_albums(move |h| h.change_album_items(&nowhere));
    assert_eq!(failed.await.unwrap_err().code, ErrorCode::AlbumGone);
    assert_eq!(told(), 1);
    let deleted = app.change_albums(move |h| h.delete_album(album));
    deleted.await.unwrap();
    assert_eq!((told(), albums().await), (2, vec![]));
}

/// Adding to an album what was already in the catalog changes the albums of a song, too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn karaoke_hears_of_a_song_that_is_added_to_an_album() {
    let home = home_with_ffmpeg();
    let (app, shell) = home.open();
    let file = theirs(&home, "tema.mp3", "60.0");
    let name = AlbumName::new("Para cantar").unwrap();
    let album = app.core.history.create_album(&name).unwrap().id;
    let add = |album: Option<i64>| app.add_files(vec![file.clone()], album);
    let told = || shell.payloads("karaoke://songs").len();

    let item_id = add(None).await.unwrap().items[0].id;
    let song = song_in(JobId::new_v4());
    assert!(app.core.history.save_song(item_id, &song).unwrap());
    assert_eq!(add(None).await.unwrap().already.len(), 1);
    assert_eq!(told(), 0);
    assert_eq!(add(Some(album)).await.unwrap().already.len(), 1);
    assert_eq!(told(), 1);
    assert_eq!(app.karaoke.songs().await.unwrap()[0].albums, [album]);
}

/// The files of the add-on go; what was prepared with it stays for when it is installed again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn removing_karaoke_leaves_the_songs() {
    let (home, id) = (Home::new(), JobId::new_v4());
    let program = home.root.join("bin").join(exe_name("ymd-karaoke"));
    std::fs::write(&program, "program").unwrap();
    let folder = home.root.join("data/karaoke").join(id.to_string());
    let lyrics = {
        let (app, _) = home.open();
        let item_id = file_in(&app, &home, "a.mp3");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("voice.opus"), "sound").unwrap();
        let song = song_in(id);
        assert!(app.core.history.save_song(item_id, &song).unwrap());
        home.note_karaoke();
        app.remove_tool(DepId::Karaoke).await.unwrap();
        assert!(!program.exists());
        app.sweep_temporaries();
        assert_eq!(app.karaoke.songs().await.unwrap().len(), 1);
        app.karaoke.lyrics(item_id).await.unwrap()
    };
    let (app, _) = home.open();
    let songs = app.karaoke.songs().await.unwrap();
    assert_eq!(app.karaoke.lyrics(songs[0].item_id).await.unwrap(), lyrics);
    assert!(folder.join("voice.opus").is_file());
}

/// Somebody draws a character. While the program reads it nothing takes that program nor its work
/// away, and what has to be opened goes to the window.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_character_is_read_and_sent() {
    if karaoke::program(Platform::current()).is_none() {
        return;
    }
    let home = Home::new();
    let bin = home.root.join("bin");
    let program = bin.join(exe_name("ymd-karaoke"));
    fake::put(&program);
    home.note_karaoke();
    let half = home.root.join("data/characters/xolo-1.png.new");
    std::fs::create_dir_all(half.parent().unwrap()).unwrap();
    std::fs::write(&half, "half a sheet").unwrap();
    let (app, shell) = home.open();
    // What a crash left.
    assert!(!half.exists());
    app.characters.never_hurry();

    let place = home.root.join("Videos");
    let folder = app.characters.template(place.clone()).await.unwrap();
    // The language of the system.
    assert_eq!(folder, place.join("Mi personaje"));
    app.characters.try_out(folder.clone()).await.unwrap();
    app.characters.send().await.unwrap();
    let opened = std::mem::take(&mut *shell.opened.lock().unwrap());
    assert_eq!(opened.len(), 3, "{opened:?}");
    assert_eq!(opened[0], folder.to_string_lossy());
    assert!(opened[1].starts_with("https://github.com/Sakuori/ymd-skins/issues/new?"));
    assert_eq!(opened[2], folder.join("sheet.png").to_string_lossy());

    let script = "{\"type\":\"ready\",\"protocol\":1}\nhang";
    std::fs::write(bin.join("character"), script).unwrap();
    let characters = Arc::clone(&app.characters);
    let trial = tokio::spawn(async move { characters.try_out(folder).await });
    let works = || app.characters.ids().into_iter().next();
    wait_for("the program", || {
        works().is_some_and(|id| home.tmp(&id.to_string()).exists())
    })
    .await;
    let work = home.tmp(&works().unwrap().to_string());
    std::fs::write(&half, "half a sheet").unwrap();
    app.sweep_temporaries();
    assert!(work.exists() && !half.exists());
    let refused = app.remove_tool(DepId::Karaoke).await;
    let why = refused.expect_err("it is in use").detail;
    assert!(why.contains("while it is in use"), "{why}");
    app.shutdown().await;
    assert!(trial.await.unwrap().is_err() && !work.exists());
}

/// Its tests say themselves when its time is up, so here it is waited for.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn who_reads_a_character_has_ten_seconds() {
    if karaoke::program(Platform::current()).is_none() {
        return;
    }
    let home = Home::new();
    let bin = home.root.join("bin");
    fake::put(&bin.join(exe_name("ymd-karaoke")));
    home.note_karaoke();
    let script = "{\"type\":\"ready\",\"protocol\":1}\nhang";
    std::fs::write(bin.join("template"), script).unwrap();
    let (app, _) = home.open();
    let started = Instant::now();
    let failed = app.characters.template(home.root.join("Videos")).await;
    let failed = failed.unwrap_err();
    assert_eq!(failed.code, ErrorCode::CharacterFailed);
    assert!(failed.detail.contains("took too long"), "{}", failed.detail);
    assert_eq!(LIMIT, Duration::from_secs(10));
    assert!(started.elapsed() >= LIMIT);
}

/// The same with a stage.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stage_is_read_and_sent() {
    if karaoke::program(Platform::current()).is_none() {
        return;
    }
    let home = Home::new();
    let bin = home.root.join("bin");
    let program = bin.join(exe_name("ymd-karaoke"));
    fake::put(&program);
    home.note_karaoke();
    let half = home.root.join("data/venues/patio-1.png.new");
    std::fs::create_dir_all(half.parent().unwrap()).unwrap();
    std::fs::write(&half, "half a sheet").unwrap();
    let (app, shell) = home.open();
    // What a crash left.
    assert!(!half.exists());
    app.venues.never_hurry();

    let place = home.root.join("Videos");
    let folder = app.venues.template(place.clone()).await.unwrap();
    // The language of the system.
    assert_eq!(folder, place.join("Mi escenario"));
    app.venues.try_out(folder.clone()).await.unwrap();
    app.venues.send().await.unwrap();
    let opened = std::mem::take(&mut *shell.opened.lock().unwrap());
    assert_eq!(opened.len(), 3, "{opened:?}");
    assert_eq!(opened[0], folder.to_string_lossy());
    assert!(opened[1].starts_with("https://github.com/Sakuori/ymd-skins/issues/new?"));
    assert_eq!(opened[2], folder.join("sheet.png").to_string_lossy());

    let script = "{\"type\":\"ready\",\"protocol\":1}\nhang";
    std::fs::write(bin.join("stage"), script).unwrap();
    let venues = Arc::clone(&app.venues);
    let trial = tokio::spawn(async move { venues.try_out(folder).await });
    let works = || app.venues.ids().into_iter().next();
    wait_for("the program", || {
        works().is_some_and(|id| home.tmp(&id.to_string()).exists())
    })
    .await;
    let work = home.tmp(&works().unwrap().to_string());
    std::fs::write(&half, "half a sheet").unwrap();
    app.sweep_temporaries();
    assert!(work.exists() && !half.exists());
    let refused = app.remove_tool(DepId::Karaoke).await;
    let why = refused.expect_err("it is in use").detail;
    assert!(why.contains("while it is in use"), "{why}");
    app.shutdown().await;
    assert!(trial.await.unwrap().is_err() && !work.exists());
}

/// Its tests say themselves when its time is up, so here it is waited for.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn who_reads_a_stage_has_ten_seconds() {
    if karaoke::program(Platform::current()).is_none() {
        return;
    }
    let home = Home::new();
    let bin = home.root.join("bin");
    fake::put(&bin.join(exe_name("ymd-karaoke")));
    home.note_karaoke();
    let script = "{\"type\":\"ready\",\"protocol\":1}\nhang";
    std::fs::write(bin.join("stage-template"), script).unwrap();
    let (app, _) = home.open();
    let started = Instant::now();
    let failed = app.venues.template(home.root.join("Videos")).await;
    let failed = failed.unwrap_err();
    assert_eq!(failed.code, ErrorCode::VenueFailed);
    assert!(failed.detail.contains("took too long"), "{}", failed.detail);
    assert_eq!(LIMIT, Duration::from_secs(10));
    assert!(started.elapsed() >= LIMIT);
}

/// While the program takes them out it stays, and so does the folder where it leaves them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_drawings_of_karaoke_hold_their_program() {
    if karaoke::program(Platform::current()).is_none() {
        return;
    }
    let home = Home::new();
    let bin = home.root.join("bin");
    fake::put(&bin.join(exe_name("ymd-karaoke")));
    home.note_karaoke();
    let script = "{\"type\":\"ready\",\"protocol\":1}\nhang";
    std::fs::write(bin.join("art"), script).unwrap();
    let (app, _) = home.open();
    app.included.never_hurry();
    let included = Arc::clone(&app.included);
    let kiri = tokio::spawn(async move { included.get(IncludedArt::Kiri).await });
    let works = || app.included.ids().into_iter().next();
    wait_for("the program", || {
        works().is_some_and(|id| home.tmp(&id.to_string()).exists())
    })
    .await;
    let work = home.tmp(&works().unwrap().to_string());
    app.sweep_temporaries();
    assert!(work.exists());
    let refused = app.remove_tool(DepId::Karaoke).await;
    let why = refused.expect_err("it is in use").detail;
    assert!(why.contains("while it is in use"), "{why}");
    app.shutdown().await;
    assert!(kiri.await.unwrap().is_err() && !work.exists());
}

/// Who paints tries the same folder many times, and is asked for it only once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn try_again_uses_the_last_folder() {
    if karaoke::program(Platform::current()).is_none() {
        return;
    }
    let home = Home::new();
    fake::put(&home.root.join("bin").join(exe_name("ymd-karaoke")));
    home.note_karaoke();
    let (app, _) = home.open();
    app.characters.never_hurry();
    app.venues.never_hurry();
    let place = home.root.join("Videos");
    // Where each dialog began, and the folder that somebody chose in it.
    let asked = Mutex::new(Vec::new());
    let ask = |chosen: Option<&Path>| {
        let chosen = chosen.map(Path::to_path_buf);
        |last: Option<PathBuf>| {
            asked.lock().unwrap().push(last);
            async { Ok(chosen) }
        }
    };
    let begun = || std::mem::take(&mut *asked.lock().unwrap());

    // There is none yet, and the dialog is closed without choosing.
    assert!(app.try_character(true, ask(None)).await.unwrap().is_none());
    assert!(app.try_venue(true, ask(None)).await.unwrap().is_none());
    assert_eq!(begun(), [None, None]);

    let one = app.characters.template(place.clone()).await.unwrap();
    let other = app.characters.template(place.clone()).await.unwrap();
    for (again, chosen, tried) in [(true, None, &other), (false, Some(&one), &one)] {
        let chosen = chosen.map(PathBuf::as_path);
        let trial = app.try_character(again, ask(chosen)).await.unwrap();
        assert_eq!(trial.unwrap().folder, tried.to_string_lossy());
    }
    let trial = app.try_character(true, ask(None)).await.unwrap();
    assert_eq!(trial.unwrap().folder, one.to_string_lossy());
    assert_eq!(begun(), [Some(other)]);

    let one = app.venues.template(place.clone()).await.unwrap();
    let other = app.venues.template(place).await.unwrap();
    for (again, chosen, tried) in [(true, None, &other), (false, Some(&one), &one)] {
        let chosen = chosen.map(PathBuf::as_path);
        let trial = app.try_venue(again, ask(chosen)).await.unwrap();
        assert_eq!(trial.unwrap().folder, tried.to_string_lossy());
    }
    let trial = app.try_venue(true, ask(None)).await.unwrap();
    assert_eq!(trial.unwrap().folder, one.to_string_lossy());
    assert_eq!(begun(), [Some(other)]);
}

/// It says what is to be downloaded, all together, or that there is none for this system.
#[tokio::test]
async fn a_song_is_not_prepared_without_the_program() {
    let home = Home::new();
    let (app, shell) = home.open();
    let request = KaraokePrepRequest {
        item_id: file_in(&app, &home, "a.mp3"),
        lyrics: KaraokeLyricsFrom::Pasted {
            text: "Una letra".into(),
        },
    };
    let run_id = app.karaoke.prepare(request).await.unwrap().run_id;
    wait_for("the song", || {
        app.karaoke.preps()[0].stage == KaraokeStage::Error
    })
    .await;
    let last = shell.payloads("karaoke://prep").pop().unwrap();
    let system = Platform::current();
    let Some((_, program)) = karaoke::program(system) else {
        assert_eq!(last["error"]["code"], json!("karaoke_failed"));
        assert_eq!(last["missing"], json!(null));
        // There is nothing to install for it.
        assert!(app.install_karaoke_for(&run_id).await.is_err());
        return;
    };
    let voices = separator::program(system).unwrap().1.bytes + separator::fast_model().bytes;
    assert_eq!(last["error"]["code"], json!("karaoke_missing"));
    assert_eq!(last["missing"], json!(program.bytes + voices));
}

// ───────────────────────────── The files of the person ─────────────────────────────

/// With an FFmpeg where ymd looks for it.
fn home_with_ffmpeg() -> Home {
    let home = Home::new();
    for name in ["ffmpeg", "ffprobe"] {
        fake::put(&home.root.join("bin").join(exe_name(name)));
    }
    home
}

/// A file of the person, that says `what` to FFprobe. Its folder is none of those of ymd.
fn theirs(home: &Home, name: &str, what: &str) -> PathBuf {
    let folder = home.root.join("Mis cosas");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(name);
    std::fs::write(&file, what).unwrap();
    file
}

fn catalog(app: &App) -> Vec<HistoryItem> {
    let all = json!({ "search": null, "kind": null, "limit": 100, "offset": 0 });
    let all = serde_json::from_value(all).unwrap();
    app.core.history.query(&all).unwrap().items
}

fn titles(items: &[HistoryItem]) -> Vec<&str> {
    items.iter().map(|item| item.title.as_str()).collect()
}

fn why(added: &FilesAdded) -> Vec<(&str, ErrorCode)> {
    let refused = added.refused.iter();
    let refused = refused.map(|file| (file.name.as_str(), file.error.code));
    refused.collect()
}

/// F2 and F5.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_is_refused_does_not_stop_the_rest() {
    let home = home_with_ffmpeg();
    let (app, _) = home.open();
    file_in(&app, &home, "a.mp3");
    let folder = home.root.join("Mis cosas/carpeta.mp3");
    std::fs::create_dir_all(&folder).unwrap();
    let whitelist = "unreadable [hls @ 0] Format not on whitelist 'mov,mp3'";
    let files = vec![
        theirs(&home, "fotos.jpg", "60.0"),
        theirs(&home, "Ensayo.MP3", "60.0\nby Los Faroles"),
        theirs(&home, "clase.mp4", "60.0\nunreadable moov atom not found"),
        theirs(&home, "lista.mp3", whitelist),
        theirs(&home, "programa.mp3", "60.0\nnoise"),
        theirs(&home, "carátula.mp3", "60.0\nmute"),
        theirs(&home, "sin fin.webm", "N/A\nfilm"),
        folder,
        home.root.join("Mis cosas/no está.mp3"),
        "suelto.mp3".into(),
        theirs(&home, "patio.final.mkv", "60.0\nfilm\nuntagged"),
    ];
    let sizes = [1, 10].map(|n| std::fs::metadata(&files[n]).unwrap().len());
    let paths = [1, 10].map(|n| files[n].to_string_lossy().into_owned());
    let added = app.add_files(files, None).await.unwrap();
    assert_eq!(
        why(&added),
        [
            ("fotos.jpg", ErrorCode::NotMedia),
            ("clase.mp4", ErrorCode::FileDamaged),
            ("lista.mp3", ErrorCode::NotMedia),
            ("programa.mp3", ErrorCode::NotMedia),
            ("carátula.mp3", ErrorCode::NotMedia),
            ("sin fin.webm", ErrorCode::FileDamaged),
            ("carpeta.mp3", ErrorCode::NotMedia),
            ("no está.mp3", ErrorCode::FileChanged),
            ("suelto.mp3", ErrorCode::NotMedia),
        ]
    );
    assert_eq!(
        titles(&added.items),
        ["Los Faroles - Una canción", "patio.final"]
    );
    assert!(added.already.is_empty());
    let kinds: Vec<_> = added.items.iter().map(|item| item.kind).collect();
    assert_eq!(kinds, [MediaKind::Audio, MediaKind::Video]);
    for (item, (path, size)) in added.items.iter().zip(paths.into_iter().zip(sizes)) {
        assert_eq!((&item.filepath, item.size), (&path, Some(size)));
        assert!(item.exists && !item.transcript);
        // Nothing of what only a download has.
        assert_eq!((&item.url, item.seq, &item.preset_id), (&None, None, &None));
        assert_eq!((&item.extractor, &item.thumbnail), (&None, &None));
        assert_eq!(item.preset_name, "");
    }
    // The first ones of the list, as they were chosen.
    let all = catalog(&app);
    assert_eq!(titles(&all[..2]), titles(&added.items));
    assert_eq!(all.len(), 3);
}

/// F4.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_same_file_is_one_entry() {
    let home = home_with_ffmpeg();
    let (app, _) = home.open();
    let download = file_in(&app, &home, "a.mp3");
    let before = serde_json::to_value(&catalog(&app)[0]).unwrap();
    let song = theirs(&home, "tema.mp3", "60.0");
    // The same one, written in another way.
    let mut again = vec![home.root.join("Mis cosas/./tema.mp3")];
    if cfg!(windows) {
        again.push(song.to_string_lossy().to_uppercase().into());
        again.push(song.to_string_lossy().replace('\\', "/").into());
    }
    let twice = again.len();
    let files = [vec![song.clone()], again].concat();
    let added = app.add_files(files, None).await.unwrap();
    assert_eq!((added.items.len(), added.already.len()), (1, twice));
    let id = added.items[0].id;
    assert!(added.already.iter().all(|item| item.id == id));

    // Also one that was downloaded, which stays as it was.
    let files = vec![home.root.join("Music/a.mp3"), song];
    let added = app.add_files(files, None).await.unwrap();
    assert!(added.items.is_empty() && added.refused.is_empty());
    let already: Vec<_> = added.already.iter().map(|item| item.id).collect();
    assert_eq!(already, [download, id]);
    assert_eq!(serde_json::to_value(&added.already[0]).unwrap(), before);

    // And at the same time.
    let other = theirs(&home, "otro.mp3", "60.0");
    let add = || app.add_files(vec![other.clone()], None);
    let all = tokio::join!(add(), add(), add());
    let all = [all.0, all.1, all.2].map(|added| added.unwrap().items.len());
    assert_eq!(all.iter().sum::<usize>(), 1);
    assert_eq!(catalog(&app).len(), 3);
}

/// F3. The add-ons have it in their own tests.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_original_is_never_touched() {
    let home = home_with_ffmpeg();
    let (app, _) = home.open();
    let song = theirs(&home, "tema.mp3", "60.0");
    let long_ago = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let file = std::fs::File::options().write(true).open(&song).unwrap();
    file.set_modified(long_ago).unwrap();
    drop(file);
    let add = || async {
        let added = app.add_files(vec![song.clone()], None).await.unwrap();
        assert_eq!(added.items.len(), 1);
        added.items[0].id
    };
    let unchanged = |after: &str| {
        let (what, about) = (std::fs::read(&song), std::fs::metadata(&song));
        assert_eq!(what.unwrap(), b"60.0", "{after}");
        assert_eq!(about.unwrap().modified().unwrap(), long_ago, "{after}");
        let folder = std::fs::read_dir(song.parent().unwrap()).unwrap();
        assert_eq!(folder.count(), 1, "{after}");
    };
    let id = add().await;
    unchanged("adding it");
    separation_that_fails(&app, id).await;
    transcript_that_fails(&app, id).await;
    unchanged("working with it");
    app.forget(move |h| h.delete(id)).await.unwrap();
    unchanged("Borrar del catálogo");
    add().await;
    app.forget(|h| h.clear()).await.unwrap();
    unchanged("Vaciar catálogo");
    add().await;
    app.forget(|h| h.clear_missing()).await.unwrap();
    assert_eq!(catalog(&app).len(), 1);
    app.sweep_temporaries();
    unchanged("Limpiar faltantes");
    assert!(catalog(&app)[0].exists);
}

/// S8.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn there_is_a_limit_of_files() {
    let home = home_with_ffmpeg();
    let (app, _) = home.open();
    // Those that cost nothing count too.
    let mut files = vec![home.root.join("a.txt"); MOST - 1];
    let named = |name| theirs(&home, name, "60.0\nuntagged");
    files.extend(["uno.mp3", "dos.mp3", "tres.mp3"].map(named));
    let added = app.add_files(files, None).await.unwrap();
    assert_eq!(titles(&added.items), ["uno"]);
    let left = [
        ("dos.mp3", ErrorCode::TooManyFiles),
        ("tres.mp3", ErrorCode::TooManyFiles),
    ];
    assert_eq!(why(&added)[MOST - 1..], left);
    assert_eq!(catalog(&app).len(), 1);
}

/// S8. Each of the others would take as long to say nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_disk_that_does_not_answer_stops_there() {
    let home = home_with_ffmpeg();
    let (app, _) = home.open();
    let files = [("uno.mp3", ""), ("dos.mp3", "asleep"), ("tres.mp3", "")];
    let files = files.map(|(name, what)| theirs(&home, name, &format!("60.0\n{what}")));
    let added = app
        .add_files_in(files.to_vec(), None, Duration::from_secs(3))
        .await;
    let added = added.unwrap();
    let left = [
        ("dos.mp3", ErrorCode::DiskUnreachable),
        ("tres.mp3", ErrorCode::DiskUnreachable),
    ];
    assert_eq!(why(&added), left);
    // What was read before is not lost.
    assert_eq!(catalog(&app)[0].filepath, files[0].to_string_lossy());
    assert_eq!(catalog(&app).len(), 1);
}

/// F1 and F12.
#[tokio::test]
async fn closing_the_dialog_changes_nothing() {
    let home = home_with_ffmpeg();
    let (app, _) = home.open();
    let added = app.add_picked(async { Ok(None) }, None).await.unwrap();
    assert!(added.is_none() && catalog(&app).is_empty());
    let song = theirs(&home, "tema.mp3", "60.0");
    let added = app.add_picked(async { Ok(Some(vec![song])) }, None).await;
    assert_eq!(titles(&added.unwrap().unwrap().items), ["Una canción"]);
}

/// F13 and S1.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_is_dropped_waits_for_the_window() {
    let home = home_with_ffmpeg();
    let (app, shell) = home.open();
    let files = ["uno.mp3", "dos.mp3", "tres.mp3", "cuatro.mp3"];
    let [one, two, three, four] = files.map(|name| theirs(&home, name, "60.0\nuntagged"));
    let link = PathBuf::from("https://example.com/watch?v=dQw4w9WgXcQ");
    let told = || std::mem::take(&mut *shell.told.lock().unwrap());
    let over = |some: bool| ("files://over", json!(some));
    let dropped = || ("files://dropped", Value::Null);
    told();

    // Nobody says which files they are.
    app.files_over(&[link.clone(), one.clone()]);
    app.files_over(&[]);
    app.files_over(std::slice::from_ref(&one));
    app.files_dropped(&[link.clone(), one, two]);
    let (yes, no) = (over(true), over(false));
    assert_eq!(told(), [yes.clone(), no.clone(), yes, no, dropped()]);
    assert!(catalog(&app).is_empty());
    let added = app.add_dropped(None).await.unwrap();
    assert_eq!(titles(&added.items), ["uno", "dos"]);
    assert!(added.refused.is_empty());
    let nothing = |added: FilesAdded| {
        added.items.is_empty() && added.already.is_empty() && added.refused.is_empty()
    };
    assert!(nothing(app.add_dropped(None).await.unwrap()), "only once");

    // The last ones, and not what could not be added when it was dropped.
    app.files_dropped(std::slice::from_ref(&three));
    app.files_dropped(std::slice::from_ref(&four));
    let added = app.add_dropped(None).await.unwrap();
    assert_eq!(titles(&added.items), ["cuatro"]);
    app.files_dropped(std::slice::from_ref(&three));
    app.forget_dropped();
    assert!(
        nothing(app.add_dropped(None).await.unwrap()),
        "it was forgotten"
    );

    // A link, or a text, is nothing to add, and leaves nothing of before.
    told();
    app.files_dropped(&[three]);
    app.files_over(std::slice::from_ref(&link));
    app.files_dropped(&[link]);
    app.files_dropped(&[]);
    let nobody = [over(false), over(false), over(false)];
    let before = [over(false), dropped()];
    assert_eq!(told(), [&before[..], &nobody[..]].concat());
    assert!(nothing(app.add_dropped(None).await.unwrap()));
    assert_eq!(catalog(&app).len(), 3);
}

/// F11 of the albums, S3 and S4: chosen or dropped, they go where the person sees them go.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn own_files_go_in_the_open_album() {
    let home = home_with_ffmpeg();
    let (app, _) = home.open();
    let download = file_in(&app, &home, "a.mp3");
    let history = &app.core.history;
    let [family, other] = ["Familia", "Otro"].map(|name| {
        let name = AlbumName::new(name).unwrap();
        history.create_album(&name).unwrap().id
    });
    let put = AlbumItemsChange {
        item_ids: vec![download],
        add: vec![other],
        remove: vec![],
    };
    history.change_album_items(&put).unwrap();
    let named = |name| theirs(&home, name, "60.0\nuntagged");
    let albums = |items: &[HistoryItem]| -> Vec<Vec<i64>> {
        items.iter().map(|item| item.albums.clone()).collect()
    };
    let count = || {
        let all = history.albums().unwrap();
        all.iter().map(|album| album.count).collect::<Vec<_>>()
    };

    // New ones, one of them twice, and one that was there. What is refused is nowhere.
    let downloaded = home.root.join("Music/a.mp3");
    let one = named("uno.mp3");
    let files = vec![one.clone(), named("foto.jpg"), downloaded, one.clone()];
    let picked = app.add_picked(async { Ok(Some(files)) }, Some(family));
    let added = picked.await.unwrap().unwrap();
    assert_eq!(added.album, Some(family));
    assert_eq!(why(&added), [("foto.jpg", ErrorCode::NotMedia)]);
    assert_eq!(albums(&added.items), [[family]]);
    // The one that was there is still in the other one.
    assert_eq!(albums(&added.already), [vec![family], vec![family, other]]);
    assert_eq!(count(), [2, 1]);

    // Dropped, and with nobody asking for an album.
    app.files_dropped(&[named("dos.mp3")]);
    let added = app.add_dropped(Some(family)).await.unwrap();
    assert_eq!((added.album, count()), (Some(family), vec![3, 1]));
    app.files_dropped(&[named("tres.mp3")]);
    let added = app.add_dropped(None).await.unwrap();
    assert_eq!((added.album, albums(&added.items)), (None, vec![vec![]]));
    assert_eq!(count(), [3, 1]);

    // It is deleted while the person chooses: no file is lost, and it is said.
    let files = vec![named("cuatro.mp3"), one];
    let choose = async {
        history.delete_album(family).unwrap();
        Ok(Some(files))
    };
    let added = app.add_picked(choose, Some(family)).await.unwrap().unwrap();
    assert_eq!(added.album, None);
    assert_eq!(titles(&added.items), ["cuatro"]);
    assert_eq!((added.already.len(), count()), (1, vec![1]));
    assert_eq!(catalog(&app).len(), 5);
    assert_eq!(catalog(&app)[0].albums, [0; 0]);
}

/// The one that is in `PATH` also does.
#[test]
fn without_ffmpeg_nothing_is_picked() {
    child::run_test_with_env("with_no_ffmpeg_at_all", &[("PATH", "".as_ref())]);
}

#[tokio::test]
#[ignore = "without_ffmpeg_nothing_is_picked runs it with its environment"]
async fn with_no_ffmpeg_at_all() {
    if std::env::var_os("PATH").is_some_and(|path| !path.is_empty()) {
        return;
    }
    let home = Home::new();
    let (app, _) = home.open();
    // macOS also looks in the folders of Homebrew.
    if !cfg!(target_os = "macos") || app.core.tools().await.ffmpeg_dir.is_none() {
        let ask = async { panic!("the dialog was opened") };
        let refused = app.add_picked(ask, None).await.unwrap_err();
        assert_eq!(refused.code, ErrorCode::FfmpegMissing);
        let refused = app
            .add_files(vec!["/a.mp3".into()], None)
            .await
            .unwrap_err();
        assert_eq!(refused.code, ErrorCode::FfmpegMissing);
        app.files_dropped(&[home.root.join("a.mp3")]);
        let refused = app.add_dropped(None).await.unwrap_err();
        assert_eq!(refused.code, ErrorCode::FfmpegMissing);
    }
    println!("{}", child::DONE);
}

/// What a file is, and how long it takes to know, only FFmpeg says. It needs 10 GB free for a moment.
/// Run with `YMD_TEST_FFMPEG`, the folder it is in:
/// `cargo test -p ymd-core --features test-support --test app -- --ignored --nocapture real_ffmpeg`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs YMD_TEST_FFMPEG"]
async fn real_ffmpeg_tells_the_files_apart() {
    let Some(ffmpeg) = std::env::var_os("YMD_TEST_FFMPEG").map(PathBuf::from) else {
        return;
    };
    let home = Home::new();
    let bin = home.root.join("bin");
    for name in ["ffmpeg", "ffprobe"].map(exe_name) {
        std::fs::copy(ffmpeg.join(&name), bin.join(&name)).unwrap();
    }
    let (app, _) = home.open();
    let folder = home.root.join("Mis cosas");
    std::fs::create_dir(&folder).unwrap();
    let run = |args: &[&str]| {
        let mut ffmpeg = std::process::Command::new(bin.join(exe_name("ffmpeg")));
        let ffmpeg = ffmpeg.current_dir(&folder).args(["-v", "error"]);
        let out = ffmpeg.args(args).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{args:?}: {said}");
    };
    let film = ["-f", "lavfi", "-i", "testsrc=s=320x240:d=5:r=10"];
    let sound = ["-f", "lavfi", "-i", "sine=duration=5"];
    let tags = ["-metadata", "title=Ensayo", "-metadata", "artist=Ana"];
    run(&[&film[..], &["-frames:v", "1", "cover.jpg"]].concat());
    run(&[&sound[..], &tags, &["tags.mp3"]].concat());
    run(&[&sound[..], &tags, &["tags.opus"]].concat());
    let cover = ["-i", "cover.jpg", "-map", "0", "-map", "1", "-c:v", "copy"];
    run(&[&sound[..], &cover, &["cover.mp3"]].concat());
    let front = ["-movflags", "faststart"];
    run(&[&film[..], &sound, &front, &["film.mp4"]].concat());
    run(&[&film[..], &["silent.mkv"]].concat());
    let made = |name: &str| std::fs::read(folder.join(name)).unwrap();
    let write = |name: &str, what: &[u8]| std::fs::write(folder.join(name), what).unwrap();
    write("picture.mp4", &made("cover.jpg"));
    // What it needs to be read is at its end.
    run(&[&film[..], &["whole.mp4"]].concat());
    let whole = made("whole.mp4");
    write("cut.mp4", &whole[..whole.len() / 2]);
    write(
        "text.mp3",
        "Una lista de la compra.\n".repeat(500).as_bytes(),
    );
    write("captions.mp3", b"WEBVTT\n\n00:00.000 --> 00:01.000\nHola\n");
    write("empty.mp3", b"");
    for name in ["program.mp3", "program.aac", "program.flac", "program.mp4"] {
        fake::put(&folder.join(name));
    }

    let files = |names: &[&str]| names.iter().map(|name| folder.join(name)).collect();
    let good = [
        "tags.mp3",
        "tags.opus",
        "cover.mp3",
        "film.mp4",
        "silent.mkv",
    ];
    let added = app.add_files(files(&good), None).await.unwrap();
    assert_eq!(added.refused, []);
    let known: Vec<_> = added.items.iter().map(|i| (&*i.title, i.kind)).collect();
    let expected = [
        ("Ana - Ensayo", MediaKind::Audio),
        ("Ana - Ensayo", MediaKind::Audio),
        ("cover", MediaKind::Audio),
        ("film", MediaKind::Video),
        ("silent", MediaKind::Video),
    ];
    assert_eq!(known, expected);

    let bad = [
        ("picture.mp4", ErrorCode::NotMedia),
        ("cut.mp4", ErrorCode::FileDamaged),
        ("text.mp3", ErrorCode::FileDamaged),
        ("captions.mp3", ErrorCode::NotMedia),
        ("empty.mp3", ErrorCode::FileDamaged),
        ("program.mp3", ErrorCode::NotMedia),
        ("program.aac", ErrorCode::NotMedia),
        ("program.flac", ErrorCode::NotMedia),
        ("program.mp4", ErrorCode::FileDamaged),
    ];
    let added = app.add_files(files(&bad.map(|(name, _)| name)), None).await;
    let added = added.unwrap();
    for file in &added.refused {
        println!("{}: {:?}", file.name, file.error);
    }
    assert!(added.items.is_empty());
    assert_eq!(why(&added), bad);

    // P1 to P3.
    let started = Instant::now();
    assert_eq!(
        app.add_files(files(&["film.mp4"]), None)
            .await
            .unwrap()
            .already
            .len(),
        1
    );
    let one = started.elapsed();
    let names: Vec<String> = (0..MOST).map(|n| format!("{n}.mp4")).collect();
    for name in &names {
        write(name, &made("film.mp4"));
    }
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let started = Instant::now();
    assert_eq!(
        app.add_files(files(&names), None)
            .await
            .unwrap()
            .items
            .len(),
        MOST
    );
    let most = started.elapsed();
    println!("one: {one:?}, {MOST}: {most:?}");
    assert!(one < Duration::from_secs(1) && most < Duration::from_secs(10));
    for (from, name) in [("film.mp4", "large.mp4"), ("tags.mp3", "large.mp3")] {
        for size in [10 << 20, 10 << 30] {
            let large = folder.join(name);
            write(name, &made(from));
            std::fs::File::options()
                .write(true)
                .open(&large)
                .unwrap()
                .set_len(size)
                .unwrap();
            let started = Instant::now();
            let added = app.add_files(vec![large.clone()], None).await.unwrap();
            let took = started.elapsed();
            println!("{name} of {size} bytes: {took:?}");
            assert_eq!(added.refused, []);
            assert!(took < Duration::from_secs(1));
            std::fs::remove_file(&large).unwrap();
        }
    }
}

/// Its entry is another one, and what was asked of the old one is not about this file.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_that_is_downloaded_again_begins_again() {
    let home = Home::new();
    let (app, _) = home.open();
    let download = || async {
        let job = app.jobs.enqueue(request("fake://success")).await.unwrap();
        until(&app, &job.id, JobStage::Done).await;
        app.jobs.file_of(&job.id).unwrap()
    };
    let file = download().await;
    let all = serde_json::from_value(json!({
        "search": null, "kind": null, "limit": 10, "offset": 0,
    }))
    .unwrap();
    let item = app.core.history.query(&all).unwrap().items[0].id;
    separation_that_fails(&app, item).await;
    std::fs::remove_file(&file).unwrap();
    assert_eq!(download().await, file);
    assert!(app.separations.list().is_empty());
}

/// Its entry is another one, and it can be in one more album: Karaoke reads its songs again after
/// the change, not before.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn karaoke_hears_of_a_song_that_is_downloaded_into_an_album() {
    let home = Home::new();
    let (app, shell) = home.open();
    let told = || shell.payloads("karaoke://songs").len();
    let download = |album: Option<AlbumChoice>| {
        let mut request = request("fake://success");
        request.album = album;
        let app = &app;
        async move {
            let job = app.jobs.enqueue(request).await.unwrap();
            until(app, &job.id, JobStage::Done).await;
        }
    };
    download(None).await;
    let all = serde_json::from_value(json!({
        "search": null, "kind": null, "limit": 10, "offset": 0,
    }))
    .unwrap();
    let entry = || app.core.history.query(&all).unwrap().items.remove(0);
    let first = entry();
    let song = song_in(JobId::new_v4());
    assert!(app.core.history.save_song(first.id, &song).unwrap());
    std::fs::create_dir_all(home.root.join("data/karaoke").join(song.folder.to_string())).unwrap();
    app.karaoke.forget_gone();
    let before = told();

    std::fs::remove_file(&first.filepath).unwrap();
    download(Some(AlbumChoice::Name("Para cantar".into()))).await;
    let again = entry();
    assert_eq!((again.id != first.id, again.albums.len()), (true, 1));
    let songs = app.karaoke.songs().await.unwrap();
    assert_eq!((songs.len(), songs[0].item_id), (1, again.id));
    assert_eq!(songs[0].albums, again.albums);
    assert_eq!(told(), before + 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_what_ymd_knows_can_be_opened() {
    let home = Home::new();
    let (app, _) = home.open();
    let id = file_in(&app, &home, "a.mp3");
    let path = |target| match app.shown(&target).ok()? {
        Shown::Opened(path) => Some(PathBuf::from(path)),
        Shown::InItsFolder(path) => panic!("{path}"),
    };
    let song = home.root.join("Music").join("a.mp3");
    assert_eq!(path(OpenTarget::History { id }), Some(song));
    assert_eq!(path(OpenTarget::BinDir), Some(home.root.join("bin")));
    assert_eq!(path(OpenTarget::DataDir), Some(home.root.join("data")));
    let voice = |folder| OpenTarget::Separation {
        id,
        output: SeparationOutput::Vocals,
        folder,
    };
    let captioned = |language: Option<&str>, folder| OpenTarget::CaptionedVideo {
        id,
        language: language.map(String::from),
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
        captioned(Some("es"), false),
        captioned(None, true),
    ] {
        let why = app.shown(&unknown).expect_err("nothing to open").detail;
        assert!(why.contains("nothing to open"), "{why}");
    }

    // Once they are there.
    let music = home.root.join("Music");
    let (text, vocals) = (music.join("a.txt"), music.join("a (voz).mp3"));
    for file in [&text, &vocals] {
        std::fs::write(file, "x").unwrap();
    }
    app.core.history.set_transcript(id, &text).unwrap();
    assert_eq!(path(OpenTarget::Transcript { id }), Some(text));
    let in_its_folder = Shown::InItsFolder(vocals.to_string_lossy().into_owned());
    assert_eq!(app.shown(&voice(true)).unwrap(), in_its_folder);
    assert_eq!(path(voice(false)), Some(vocals));
    let video = music.join("a (subtítulos es).mp4");
    std::fs::write(&video, "x").unwrap();
    let in_its_folder = Shown::InItsFolder(video.to_string_lossy().into_owned());
    assert_eq!(
        app.shown(&captioned(Some("es"), true)).unwrap(),
        in_its_folder
    );
    assert_eq!(path(captioned(Some("es"), false)), Some(video));
    assert!(app.shown(&captioned(None, false)).is_err());
    // The language is part of a name.
    for odd in ["../es", "es).mp4", "español"] {
        let why = app.shown(&captioned(Some(odd), false)).unwrap_err();
        assert!(why.detail.contains("invalid language"), "{}", why.detail);
    }
    let job = app.jobs.enqueue(request("fake://success")).await.unwrap();
    until(&app, &job.id, JobStage::Done).await;
    let saved = path(OpenTarget::Job { id: job.id }).unwrap();
    assert!(saved.starts_with(music) && saved.is_file(), "{saved:?}");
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
    // Neither there nor in another file: the catalog and the settings stay at home.
    let names = zip.file_names().map(|name| name.unwrap().into_owned());
    let names: Vec<_> = names.collect();
    for name in names {
        let known = ["info.txt", "timings.txt"].contains(&&*name) || name.starts_with("logs/");
        assert!(known, "{name}");
        let text = std::io::read_to_string(zip.by_name(&name).unwrap()).unwrap();
        for private in ["Un título", &*home.root.to_string_lossy()] {
            assert!(!text.contains(private), "{name}: {text}");
        }
    }
}

/// S4: only how many there are.
#[tokio::test]
async fn the_diagnosis_does_not_name_albums() {
    let home = Home::new();
    let (app, _) = home.open();
    let history = &app.core.history;
    let name = |text| AlbumName::new(text).unwrap();
    history.create_album(&name("Boda de Ana")).unwrap();
    history.create_album(&name("Terapia")).unwrap();
    // What went wrong with one can end in a log.
    let taken = history.create_album(&name("terapia")).unwrap_err();
    let gone = history.rename_album(99, &name("Boda de Eva")).unwrap_err();
    for why in [taken, gone].map(|e| format!("{e:?}").to_lowercase()) {
        assert!(!why.contains("terapia") && !why.contains("boda"), "{why}");
    }
    // One download that waits and one that failed, each with the name of an album to make.
    for (url, stage) in [
        ("fake://error-bot", JobStage::Error),
        ("fake://hang", JobStage::Downloading),
    ] {
        let job = app.jobs.enqueue(EnqueueRequest {
            album: Some(AlbumChoice::Name("Boda de Ana".into())),
            ..request(url)
        });
        until(&app, &job.await.unwrap().id, stage).await;
    }
    let out = home.root.join("informe.zip");
    let made = app.export_diagnostics(out, "11".into()).await.unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(made).unwrap()).unwrap();
    for n in 0..zip.len() {
        let text = std::io::read_to_string(zip.by_index(n).unwrap()).unwrap();
        assert!(
            !text.contains("Boda") && !text.contains("Terapia"),
            "{text}"
        );
    }
    let info = std::io::read_to_string(zip.by_name("info.txt").unwrap()).unwrap();
    assert!(info.contains("Albums in the catalog: 2"), "{info}");
    app.shutdown().await;
}

/// S2. The file is downloaded again to have everything that could take the name: the arguments of
/// yt-dlp, a file and a folder.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_is_never_a_path_nor_an_argument() {
    let home = Home::new();
    let argv = home.root.join("bin").join("yt-dlp.argv");
    std::fs::write(&argv, "").unwrap();
    let (app, _) = home.open();
    let history = &app.core.history;
    let odd = r"..\..\x --exec";
    let download = || async {
        let job = app.jobs.enqueue(EnqueueRequest {
            album: Some(AlbumChoice::Name(odd.into())),
            ..request("fake://success")
        });
        let job = job.await.unwrap();
        until(&app, &job.id, JobStage::Done).await;
        let id = history.saved_by(job.seq).unwrap().unwrap();
        (id, history.file_of(id).unwrap().unwrap())
    };
    let (id, file) = download().await;
    assert_eq!(history.albums().unwrap()[0].name, odd);
    std::fs::remove_file(&file).unwrap();
    let before = std::fs::read_to_string(&argv).unwrap().lines().count();
    let (again, same) = download().await;
    assert!(again != id && same == file);
    assert_eq!(history.albums().unwrap()[0].count, 1);
    let argv = std::fs::read_to_string(&argv).unwrap();
    assert!(
        argv.lines().count() > before && !argv.contains("--exec"),
        "{argv}"
    );
    let mut folders = vec![home.root.clone()];
    while let Some(folder) = folders.pop() {
        for file in std::fs::read_dir(folder).unwrap() {
            let file = file.unwrap();
            let name = file.file_name().to_string_lossy().into_owned();
            assert!(!name.contains("--exec") && name != "x", "{name}");
            if file.file_type().unwrap().is_dir() {
                folders.push(file.path());
            }
        }
    }
}

#[tokio::test]
async fn an_account_is_kept_without_the_spaces_around_it() {
    let home = Home::new();
    let accounts = Arc::new(Accounts::default());
    let (app, _) = home.open_with(Arc::clone(&accounts));
    let [site, user, password] = [" vimeo\n", "\tana ", " a b "].map(String::from);
    let kept = app.save_account(site, user, password).await.unwrap();
    assert_eq!((&*kept[0].extractor, &*kept[0].username), ("vimeo", "ana"));
    // Those of a password can be part of it.
    assert_eq!(accounts.0.lock().unwrap()[0], ["vimeo", "ana", " a b "]);

    let other = ["patreon", "eva", "x"].map(String::from);
    accounts.0.lock().unwrap().push(other);
    assert_eq!(app.accounts().await.unwrap().len(), 2);
    let left = app.delete_account("vimeo".into()).await.unwrap();
    assert_eq!((left.len(), &*left[0].extractor), (1, "patreon"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cookie_source_is_tested_without_saving_it() {
    let home = Home::new();
    let (app, _) = home.open();
    let before = home.stored();
    let paths = app.core.paths();
    let cookies = "# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t2000000000\tSID\tx\n";
    ymd_core::auth::cookies::store_from_extension(&paths, cookies, "test", None, true).unwrap();
    let jar = std::fs::read(paths.cookies_file()).unwrap();
    let argv = home.root.join("bin").join("yt-dlp.argv");
    std::fs::write(&argv, "").unwrap();

    let tested = app.test_cookies(CookieSource::Extension).await.unwrap();
    assert!(tested.ok, "{:?}", tested.error);
    assert_eq!(home.stored(), before);
    // yt-dlp writes in the file it is given: a copy, which is gone.
    let argv = std::fs::read_to_string(argv).unwrap();
    let argv: Vec<String> = serde_json::from_str(argv.lines().last().unwrap()).unwrap();
    let given = argv.iter().skip_while(|arg| *arg != "--cookies").nth(1);
    let given = PathBuf::from(given.expect("its cookies"));
    assert!(given.starts_with(paths.tmp_dir()), "{given:?}");
    assert_eq!(std::fs::read(paths.cookies_file()).unwrap(), jar);
    let left = std::fs::read_dir(home.root.join("data").join("tmp")).unwrap();
    assert_eq!(left.count(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_keeps_what_can_go_on() {
    let home = Home::new();
    let (app, _) = home.open();
    let job = app.jobs.enqueue(request("fake://sleep")).await.unwrap();
    until(&app, &job.id, JobStage::Downloading).await;
    let item_id = file_in(&app, &home, "a.mp3");
    app.shutdown().await;
    assert_eq!(app.jobs.active_count(), 0);
    let late = app.transcripts.start(TranscribeRequest {
        item_id,
        language: None,
        use_captions: false,
        translate_to: None,
        video: false,
    });
    assert_eq!(late.await.unwrap_err().detail, "ymd is closing");
    let late = app.separations.start(SeparateRequest {
        item_id,
        outputs: vec![SeparationOutput::Vocals],
        quality: SeparationQuality::Fast,
    });
    assert_eq!(late.await.unwrap_err().detail, "ymd is closing");
    drop(app);
    let (app, _) = home.open();
    let pending = app.pending().await.unwrap();
    assert_eq!(pending.iter().map(|p| p.id).collect::<Vec<_>>(), [job.id]);
}
