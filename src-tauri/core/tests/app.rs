//! ymd whole and without a window: `App` on a folder of its own, with a fake [`Shell`], fake
//! accounts and `fake-ytdlp` as the tool it finds in its folder.
#![cfg(feature = "test-support")]

use pretty_assertions::assert_eq;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ymd_core::app::catalog::Shown;
use ymd_core::app::{App, Event, Folders, Shell};
use ymd_core::auth::keychain::SecretStore;
use ymd_core::deps::catalog::Platform;
use ymd_core::deps::manifest::{Entry, Manifest};
use ymd_core::deps::{karaoke, separator};
use ymd_core::history::songs::{Lyrics, Song};
use ymd_core::history::{History, PENDING_MAX_AGE_DAYS};
use ymd_core::karaoke::characters::LIMIT;
use ymd_core::model::{
    CmdResult, CookieSource, DepId, DepState, EnqueueRequest, ErrorCode, Job, JobId, JobStage,
    KaraokeLyricsFrom, KaraokePrepRequest, KaraokeStage, Language, LyricLine, LyricsMarks,
    LyricsSource, OpenTarget, PendingJob, SeparateRequest, SeparationOutput, SeparationQuality,
    SeparationStage, Settings, SiteCredential, TranscribeRequest, TranscriptStage,
};
use ymd_core::paths::exe_name;
use ymd_core::rooms::RoomsEnv;
use ymd_core::ytdlp::progress::SavedFile;

#[path = "support/fake.rs"]
mod fake;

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
        fake::put(&root.join("bin").join(exe_name("yt-dlp")));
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
        let app = App::open(folders, shell.clone(), accounts).unwrap();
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
