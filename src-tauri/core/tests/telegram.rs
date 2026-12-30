//! `Telegram` end to end against a Telegram of its own (`tests/support/telegram.rs`) and a fake
//! FFmpeg (`fake-ytdlp`). What a file is of is in its first line, as in `separations.rs`.
#![cfg(feature = "test-support")]

#[path = "telegram/direct.rs"]
mod direct;
#[path = "support/telegram.rs"]
#[allow(dead_code)] // The other one uses the rest.
mod server;
#[path = "support/straight.rs"]
#[allow(dead_code)] // The same.
mod straight;

use pretty_assertions::assert_eq;
use serde_json::json;
use server::{Asked, Reply};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use ymd_core::deps::Tools;
use ymd_core::history::History;
use ymd_core::model::{
    CmdResult, CommandError, EnqueueRequest, ErrorCode, HistoryQuery, Job, JobId, JobStage,
    MediaKind, ProbeResult, Settings, TelegramSend, TelegramSendStage as Stage, TelegramStage,
    TelegramStatus,
};
use ymd_core::paths::exe_name;
use ymd_core::separate::Separations;
use ymd_core::telegram::key::{KeyStore, Secret};
use ymd_core::telegram::{Later, Pace, Places, Telegram, TelegramEnv};
use ymd_core::transcribe::Transcripts;
use ymd_core::ytdlp::progress::SavedFile;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-ytdlp");
const KEY: &str = "123456789:AAExampleExampleExample-Example_Exa";
const SECRET: &str = "AAExampleExampleExample-Example_Exa";
const ANA: i64 = 77;

/// Everything any crate logs, at any level.
struct Logged(Mutex<String>);

impl log::Log for Logged {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        let line = format!("{} {}\n", record.target(), record.args());
        self.0.lock().unwrap().push_str(&line);
    }
    fn flush(&self) {}
}

fn logged() -> &'static Logged {
    static LOGGED: OnceLock<&'static Logged> = OnceLock::new();
    LOGGED.get_or_init(|| {
        let logged: &Logged = Box::leak(Box::new(Logged(Mutex::default())));
        log::set_logger(logged).unwrap();
        log::set_max_level(log::LevelFilter::Trace);
        logged
    })
}

#[derive(Default)]
struct FakeKeys {
    kept: Mutex<HashMap<&'static str, String>>,
    looks: AtomicUsize,
    locked: AtomicBool,
}

impl FakeKeys {
    fn open(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.locked.load(Ordering::SeqCst),
            "the keychain is locked"
        );
        Ok(())
    }

    fn has(&self, which: Secret) -> Option<String> {
        self.kept.lock().unwrap().get(which.entry()).cloned()
    }
}

impl KeyStore for FakeKeys {
    fn get(&self, which: Secret) -> anyhow::Result<Option<String>> {
        self.looks.fetch_add(1, Ordering::SeqCst);
        self.open()?;
        Ok(self.has(which))
    }
    fn set(&self, which: Secret, secret: &str) -> anyhow::Result<()> {
        self.open()?;
        let mut kept = self.kept.lock().unwrap();
        kept.insert(which.entry(), secret.into());
        Ok(())
    }
    fn delete(&self, which: Secret) -> anyhow::Result<()> {
        self.open()?;
        self.kept.lock().unwrap().remove(which.entry());
        Ok(())
    }
}

struct FakeEnv {
    root: PathBuf,
    /// Folder of the real FFmpeg, for the test that uses it.
    ffmpeg: OnceLock<PathBuf>,
    history: History,
    keys: FakeKeys,
    clipboard: Mutex<Option<String>>,
    /// Copied right after somebody reads the clipboard.
    copied_next: Mutex<Option<String>>,
    /// Entries leave the catalog as soon as they are queued.
    leaving: AtomicBool,
    statuses: Mutex<Vec<TelegramStatus>>,
    sends: Mutex<Vec<TelegramSend>>,
}

impl TelegramEnv for FakeEnv {
    fn settings(&self) -> Arc<Settings> {
        Arc::new(ymd_core::settings::defaults(&self.root, &self.root))
    }
    fn tools(&self) -> Later<'_, Tools> {
        let bin = self.root.join("bin");
        let bin = self.ffmpeg.get().cloned().unwrap_or(bin);
        Box::pin(async move {
            Tools {
                ffmpeg_dir: bin.is_dir().then_some(bin),
                ..Tools::default()
            }
        })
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
    fn keys(&self) -> &dyn KeyStore {
        &self.keys
    }
    fn notes(&self) -> PathBuf {
        self.root.join("auth").join("telegram.json")
    }
    fn clipboard(&self) -> Option<String> {
        let mut now = self.clipboard.lock().unwrap();
        let read = now.clone();
        if let Some(next) = self.copied_next.lock().unwrap().take() {
            *now = Some(next);
        }
        read
    }
    fn clear_clipboard(&self) {
        *self.clipboard.lock().unwrap() = None;
    }
    fn status(&self, status: &TelegramStatus) {
        self.statuses.lock().unwrap().push(status.clone());
    }
    /// The chat is in `telegram_chat.rs`.
    fn download(&self, _: EnqueueRequest) -> Later<'_, CmdResult<Job>> {
        Box::pin(async { Err(CommandError::unknown("there is no queue here")) })
    }
    fn job(&self, _: &JobId) -> Option<Job> {
        None
    }
    fn resume(&self, _: JobId) -> Later<'_, CmdResult<()>> {
        Box::pin(async { Ok(()) })
    }
    fn cancel(&self, _: JobId) -> Later<'_, CmdResult<()>> {
        Box::pin(async { Ok(()) })
    }
    fn probe<'a>(&'a self, _: &'a str) -> Later<'a, CmdResult<ProbeResult>> {
        Box::pin(async { Err(CommandError::unknown("there is no yt-dlp here")) })
    }
    fn separations(&self) -> CmdResult<Arc<Separations>> {
        Err(CommandError::unknown("there are no add-ons here"))
    }
    fn transcripts(&self) -> CmdResult<Arc<Transcripts>> {
        Err(CommandError::unknown("there are no add-ons here"))
    }
    fn send(&self, send: &TelegramSend) {
        if send.stage == Stage::Queued && self.leaving.load(Ordering::SeqCst) {
            self.history.delete(send.item_id).unwrap();
        }
        self.sends.lock().unwrap().push(send.clone());
    }
}

struct Harness {
    root: PathBuf,
    env: Arc<FakeEnv>,
    server: server::Telegram,
    straight: straight::Servers,
    telegram: Arc<Telegram>,
    /// The last one: while the database is open, Windows does not delete it.
    _dir: tempfile::TempDir,
}

fn pace() -> Pace {
    Pace {
        first: Duration::from_millis(20),
        longest: Duration::from_secs(2),
        tries: 3,
        stall: Duration::from_millis(1500),
        link: Duration::from_secs(20),
        busy: Duration::from_millis(500),
        edit: Duration::from_millis(20),
    }
}

fn harness() -> Harness {
    harness_with(pace())
}

fn harness_with(pace: Pace) -> Harness {
    logged();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    for name in ["tmp", "Música", "bin"] {
        std::fs::create_dir(root.join(name)).unwrap();
    }
    for name in ["ffprobe", "ffmpeg"] {
        std::fs::copy(FAKE, root.join("bin").join(exe_name(name))).unwrap();
    }
    let env = Arc::new(FakeEnv {
        history: History::open(&root.join("history.sqlite3")).unwrap(),
        root: root.clone(),
        ffmpeg: OnceLock::new(),
        keys: FakeKeys::default(),
        clipboard: Mutex::default(),
        copied_next: Mutex::default(),
        leaving: AtomicBool::default(),
        statuses: Mutex::default(),
        sends: Mutex::default(),
    });
    let (server, straight) = (server::Telegram::start(), straight::Servers::start());
    let telegram = Telegram::at(env.clone(), places(&server, &straight), pace);
    Harness {
        _dir: dir,
        root,
        telegram,
        server,
        straight,
        env,
    }
}

fn places(server: &server::Telegram, straight: &straight::Servers) -> Places {
    Places {
        api: server.url.clone(),
        direct: Some(straight.address),
    }
}

/// Only for what never ends: with the disk of the computer at work, a large file takes its time.
const TOO_LONG: Duration = Duration::from_secs(120);

/// What listens to the chat has the catalog open, and with it the folder would stay.
impl Drop for Harness {
    fn drop(&mut self) {
        let closed = async {
            self.telegram.shutdown().await;
            while Arc::strong_count(&self.telegram) > 1 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        let closed = tokio::time::timeout(TOO_LONG, closed);
        let ended =
            tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(closed));
        assert!(ended.is_ok() || std::thread::panicking(), "it does not end");
    }
}

async fn eventually(what: &str, mut is_so: impl FnMut() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < TOO_LONG, "never: {what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

impl Harness {
    /// ymd, opened again.
    fn again(&self) -> Arc<Telegram> {
        let places = places(&self.server, &self.straight);
        Telegram::at(self.env.clone(), places, pace())
    }

    fn copy(&self, text: &str) {
        *self.env.clipboard.lock().unwrap() = Some(text.into());
    }

    fn clipboard(&self) -> Option<String> {
        self.env.clipboard.lock().unwrap().clone()
    }

    fn stage(&self) -> TelegramStage {
        self.telegram.status().stage
    }

    /// The code of the address that links an account.
    fn code(&self) -> String {
        let link = self.telegram.status().link.expect("an address");
        let code = link.strip_prefix("https://t.me/ymd_test_bot?start=");
        code.expect("the address of the bot").to_owned()
    }

    async fn until_listening(&self) {
        eventually("it waits for messages", || {
            let asked = self.server.asked_for("getUpdates");
            asked.last().is_some_and(|a| a.what["timeout"] != 0)
        })
        .await;
    }

    /// Everything up to an account to send files to.
    async fn link(&self) {
        self.telegram.set_key(KEY).await.unwrap();
        self.telegram.link().await.unwrap();
        self.server
            .person_says(ANA, &format!("/start {}", self.code()));
        eventually("linked", || self.stage() == TelegramStage::On).await;
        self.settled().await;
    }

    /// The bot has everything it is given once it is linked, all at the same time, and ymd listens
    /// to the chat.
    async fn settled(&self) {
        let given = [
            "sendMessage",
            "deleteMyCommands",
            "setMyShortDescription",
            "setMyDescription",
            "setMyProfilePhoto",
        ];
        eventually("dressed", || {
            let mut given = given.iter();
            given.all(|method| !self.server.asked_for(method).is_empty())
        })
        .await;
        eventually("it was read", || self.server.waiting() == 0).await;
        self.until_listening().await;
    }

    fn song(&self, name: &str) -> PathBuf {
        self.root.join("Música").join(name)
    }

    /// Puts a file of 100 s in the catalog.
    fn save(&self, name: &str, more: &str) -> i64 {
        let path = self.song(name);
        std::fs::write(&path, format!("100.02 s\n{more}\n")).unwrap();
        self.record(&path)
    }

    fn record(&self, path: &Path) -> i64 {
        let kind = match path.extension().and_then(|e| e.to_str()) {
            Some("mp4" | "mkv") => MediaKind::Video,
            _ => MediaKind::Audio,
        };
        let job: Job = serde_json::from_value(json!({
            "id": uuid::Uuid::new_v4(), "seq": 1, "url": "https://example.com/a", "title": "Una",
            "thumbnail": null, "presetId": "m4a", "kind": kind, "stage": JobStage::Done,
            "progress": 1.0, "downloadedBytes": null, "totalBytes": null, "speed": null,
            "eta": null, "outputDir": self.root, "filepath": path, "error": null,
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
        let settings = ymd_core::settings::defaults(&self.root, &self.root);
        self.env
            .history
            .record(&job, &settings.presets[0], &file)
            .unwrap();
        let all = HistoryQuery {
            search: None,
            kind: None,
            limit: 100,
            offset: 0,
        };
        let mut items = self.env.history.query(&all).unwrap().items.into_iter();
        items
            .find(|i| i.filepath == file.path)
            .expect("just recorded")
            .id
    }

    fn enlarge(&self, name: &str, bytes: u64) {
        let file = std::fs::File::options().write(true).open(self.song(name));
        file.unwrap().set_len(bytes).unwrap();
    }

    async fn send(&self, item_id: i64) -> TelegramSend {
        self.telegram.send(item_id).await.unwrap()
    }

    fn stages(&self, send: &TelegramSend) -> Vec<Stage> {
        let sends = self.env.sends.lock().unwrap();
        let mine = sends.iter().filter(|s| s.run_id == send.run_id);
        let mut stages: Vec<_> = mine.map(|s| s.stage).collect();
        stages.dedup();
        stages
    }

    fn last(&self, send: &TelegramSend) -> TelegramSend {
        let sends = self.env.sends.lock().unwrap();
        let mine = sends.iter().rfind(|s| s.run_id == send.run_id);
        mine.expect("it was announced").clone()
    }

    async fn end(&self, send: &TelegramSend) -> TelegramSend {
        eventually("it ends", || {
            matches!(
                self.last(send).stage,
                Stage::Done | Stage::Error | Stage::Canceled
            )
        })
        .await;
        self.last(send)
    }

    async fn failure(&self, send: &TelegramSend) -> (ErrorCode, String) {
        let last = self.end(send).await;
        let error = last
            .error
            .unwrap_or_else(|| panic!("it did not fail: {:?}", last.stage));
        (error.code, error.detail)
    }

    /// Nothing is left behind.
    async fn is_idle(&self) {
        let tmp = self.root.join("tmp");
        eventually("an empty tmp", || {
            std::fs::read_dir(&tmp).unwrap().next().is_none()
        })
        .await;
    }

    /// Every file ymd wrote, and everything the window got.
    fn traces(&self) -> String {
        let mut text = String::new();
        let mut dirs = vec![self.root.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                match entry.path() {
                    path if path.ends_with("bin") => {}
                    path if path.is_dir() => dirs.push(path),
                    path => text += &String::from_utf8_lossy(&std::fs::read(path).unwrap()),
                }
            }
        }
        text += &serde_json::to_string(&*self.env.statuses.lock().unwrap()).unwrap();
        text += &serde_json::to_string(&*self.env.sends.lock().unwrap()).unwrap();
        text + &logged().0.lock().unwrap()
    }
}

fn code_of<T: std::fmt::Debug>(result: CmdResult<T>) -> ErrorCode {
    result.expect_err("it should fail").code
}

fn field<'a>(asked: &'a Asked, name: &str) -> &'a str {
    asked.what[name].as_str().unwrap_or_default()
}

// ───────────────────────────── Off ─────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn off_it_does_not_connect() {
    let h = harness();
    let item = h.save("a.mp3", "");
    assert_eq!(h.stage(), TelegramStage::Off);
    assert!(h.telegram.look_for_key().await.is_ok());
    assert_eq!(code_of(h.telegram.link().await), ErrorCode::TelegramKey);
    assert_eq!(code_of(h.telegram.send(item).await), ErrorCode::TelegramKey);
    assert_eq!(h.server.asked().len(), 0);
    assert_eq!(h.env.keys.looks.load(Ordering::SeqCst), 0);
    assert!(h.telegram.sends().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn turning_it_off_leaves_nothing() {
    let h = harness();
    h.link().await;
    h.server.next("sendAudio", Reply::Freeze(1000));
    let (first, second) = (h.save("a.mp3", ""), h.save("b.mp3", ""));
    let (first, second) = (h.send(first).await, h.send(second).await);
    // It has left when Telegram has it, a bit after ymd says so.
    eventually("on its way", || {
        h.last(&first).stage == Stage::Sending && !h.server.asked_for("sendAudio").is_empty()
    })
    .await;

    let status = h.telegram.off().await.unwrap();
    assert_eq!(
        (status.stage, status.bot, status.account),
        (TelegramStage::Off, None, None)
    );
    assert_eq!(h.last(&first).stage, Stage::Canceled);
    assert_eq!(h.last(&second).stage, Stage::Canceled);
    assert_eq!(h.env.keys.has(Secret::Bot), None);
    assert!(!h.env.notes().exists());
    h.is_idle().await;

    let before = h.server.asked().len();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(h.server.asked().len(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_connection_is_left_open() {
    let h = harness();
    h.link().await;
    let item = h.save("a.mp3", "");
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    h.telegram.off().await.unwrap();
    // reqwest keeps them 90 s by itself.
    eventually("nothing open", || h.server.connections() == 0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_keychain_that_does_not_forget_is_told() {
    let h = harness();
    h.link().await;
    h.env.keys.locked.store(true, Ordering::SeqCst);
    assert!(h.telegram.off().await.is_err());
    // It can be tried again.
    assert_eq!(h.stage(), TelegramStage::On);
    h.env.keys.locked.store(false, Ordering::SeqCst);
    h.telegram.off().await.unwrap();
    assert_eq!(h.env.keys.has(Secret::Bot), None);
}

// ───────────────────────────── The key ─────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn it_takes_the_key_from_the_clipboard() {
    let h = harness();
    for other in ["https://example.com/watch?v=1", "mi contraseña", ""] {
        h.copy(other);
        assert_eq!(
            h.telegram.look_for_key().await.unwrap().stage,
            TelegramStage::Off
        );
        assert_eq!(h.clipboard().as_deref(), Some(other));
    }
    assert_eq!(h.server.asked().len(), 0);

    h.copy(&format!("{KEY}\n"));
    let status = h.telegram.look_for_key().await.unwrap();
    assert_eq!(status.stage, TelegramStage::Unlinked);
    assert_eq!(status.bot.as_deref(), Some("ymd_test_bot"));
    assert!(status.kept);
    assert_eq!(h.clipboard(), None);
    assert_eq!(h.env.keys.has(Secret::Bot).as_deref(), Some(KEY));
    assert_eq!(h.server.asked()[0].key, KEY);

    // There is one already.
    h.copy("987654321:BBExampleExampleExampleExampleExamp");
    h.telegram.look_for_key().await.unwrap();
    assert!(h.clipboard().is_some());
    assert_eq!(h.env.keys.has(Secret::Bot).as_deref(), Some(KEY));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_does_not_clear_what_was_copied_after() {
    let h = harness();
    h.copy(KEY);
    *h.env.copied_next.lock().unwrap() = Some("otra cosa".into());
    let status = h.telegram.look_for_key().await.unwrap();
    assert_eq!(status.stage, TelegramStage::Unlinked);
    assert_eq!(h.clipboard().as_deref(), Some("otra cosa"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_that_is_wrong_is_tried_once() {
    let h = harness();
    h.server.next("getMe", Reply::Error(401, "Unauthorized"));
    h.copy(KEY);
    assert_eq!(
        code_of(h.telegram.look_for_key().await),
        ErrorCode::TelegramKey
    );
    // It keeps saying why, without asking Telegram again.
    assert_eq!(
        code_of(h.telegram.look_for_key().await),
        ErrorCode::TelegramKey
    );
    assert_eq!(h.stage(), TelegramStage::Off);
    assert_eq!(h.server.asked().len(), 1);
    // It is not ymd's to delete.
    assert_eq!(h.clipboard().as_deref(), Some(KEY));
    assert_eq!(h.env.keys.has(Secret::Bot), None);
    // By hand it is asked again, and now it leaves the clipboard.
    assert!(h.telegram.set_key(KEY).await.is_ok());
    assert_eq!(h.clipboard(), None);
    assert_eq!(
        code_of(h.telegram.set_key("hola").await),
        ErrorCode::TelegramKey
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_that_works_for_another_program_is_not_used() {
    let h = harness();
    let hook = json!({ "url": "https://example.com/hook" });
    h.server.next("getWebhookInfo", Reply::Result(hook));
    assert_eq!(
        code_of(h.telegram.set_key(KEY).await),
        ErrorCode::TelegramBusy
    );
    assert_eq!(h.stage(), TelegramStage::Off);
    assert_eq!(h.env.keys.has(Secret::Bot), None);
    assert!(!h.env.notes().exists());
}

/// The other program can let go of it while its key is still in the clipboard.
#[tokio::test(flavor = "multi_thread")]
async fn a_busy_bot_is_asked_again() {
    let h = harness();
    let hook = json!({ "url": "https://example.com/hook" });
    h.server.next("getWebhookInfo", Reply::Result(hook));
    h.copy(KEY);
    let look = || h.telegram.look_for_key();
    assert_eq!(code_of(look().await), ErrorCode::TelegramBusy);
    // Not each time the window looks.
    let asked = h.server.asked().len();
    assert_eq!(code_of(look().await), ErrorCode::TelegramBusy);
    assert_eq!(h.server.asked().len(), asked);

    tokio::time::sleep(pace().busy).await;
    assert_eq!(look().await.unwrap().stage, TelegramStage::Unlinked);
    assert_eq!(h.clipboard(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_keychain_it_lasts_until_ymd_closes() {
    let h = harness();
    h.env.keys.locked.store(true, Ordering::SeqCst);
    let status = h.telegram.set_key(KEY).await.unwrap();
    assert!(!status.kept);
    h.telegram.link().await.unwrap();
    h.server.person_says(ANA, &format!("/start {}", h.code()));
    eventually("linked", || h.stage() == TelegramStage::On).await;
    let item = h.save("a.mp3", "");
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    assert!(!h.env.notes().exists());
    let next = h.again();
    assert_eq!(next.status().stage, TelegramStage::Off);
    // There is nothing to delete, so the keychain does not get in the way.
    h.telegram.off().await.unwrap();
}

/// ymd ended between the file and the keychain: what is left can be turned off.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_without_its_key_can_be_turned_off() {
    let h = harness();
    h.telegram.set_key(KEY).await.unwrap();
    h.env.keys.delete(Secret::Bot).unwrap();
    let next = h.again();
    assert_eq!(next.status().stage, TelegramStage::Unlinked);
    assert_eq!(code_of(next.link().await), ErrorCode::TelegramKey);
    assert_eq!(next.off().await.unwrap().stage, TelegramStage::Off);
    assert!(!h.env.notes().exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn it_remembers_without_connecting_nor_asking_the_keychain() {
    let h = harness();
    h.link().await;
    let before = h.server.asked().len();
    let next = h.again();
    let status = next.status();
    assert_eq!(status.stage, TelegramStage::On);
    assert_eq!(status.account.unwrap().name, "Ana Demo");
    assert_eq!(h.server.asked().len(), before);
    assert_eq!(h.env.keys.looks.load(Ordering::SeqCst), 0);

    let item = h.save("a.mp3", "");
    let send = next.send(item).await.unwrap();
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    assert_eq!(h.env.keys.looks.load(Ordering::SeqCst), 1);

    // Somebody deleted it from the keychain.
    h.env.keys.delete(Secret::Bot).unwrap();
    let next = h.again();
    let send = next.send(item).await.unwrap();
    assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramKey);
}

// ───────────────────────────── The account ─────────────────────────────

/// It works, but the next time ymd opens it has to be linked again.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_that_could_not_be_kept_is_told() {
    let h = harness();
    h.telegram.set_key(KEY).await.unwrap();
    // A folder in its place: the file can't be replaced.
    std::fs::remove_file(h.env.notes()).unwrap();
    std::fs::create_dir(h.env.notes()).unwrap();
    h.telegram.link().await.unwrap();
    h.server.person_says(ANA, &format!("/start {}", h.code()));
    eventually("it says so", || h.telegram.status().trouble.is_some()).await;
    assert_eq!(h.stage(), TelegramStage::On);
    let item = h.save("a.mp3", "");
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);

    // It goes with the bot.
    std::fs::remove_dir(h.env.notes()).unwrap();
    assert_eq!(h.telegram.off().await.unwrap().trouble, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn pressing_start_links_the_account() {
    let h = harness();
    h.server.person_says(ANA, "/start antes");
    h.telegram.set_key(KEY).await.unwrap();
    h.telegram.link().await.unwrap();
    let code = h.code();
    assert!(code.len() >= 32 && code.bytes().all(|b| b.is_ascii_alphanumeric()));
    h.until_listening().await;
    h.server.person_says(ANA, &format!("/start {code}"));
    eventually("linked", || h.stage() == TelegramStage::On).await;
    let status = h.telegram.status();
    assert_eq!((status.link, status.trouble), (None, None));
    assert_eq!(status.account.map(|a| a.id), Some(ANA));

    h.settled().await;
    let hello = &h.server.asked_for("sendMessage")[0].what;
    assert_eq!(hello["chat_id"], ANA);
    assert_eq!(hello.get("parse_mode"), None);
    let short = &h.server.asked_for("setMyShortDescription")[0].what["short_description"];
    assert!(short.as_str().unwrap().chars().count() <= 120);
    let long = &h.server.asked_for("setMyDescription")[0].what["description"];
    assert!(long.as_str().unwrap().chars().count() <= 512);
    let portrait = &h.server.asked_for("setMyProfilePhoto")[0];
    let photo: serde_json::Value = serde_json::from_str(field(portrait, "photo")).unwrap();
    assert_eq!(
        photo,
        json!({ "type": "static", "photo": "attach://picture" })
    );
    let (name, _, jpeg) = &portrait.files[0];
    assert_eq!((name.as_str(), &jpeg[..2]), ("picture", &[0xff, 0xd8][..]));

    // It works once: from here on the bot hears only that account.
    h.server.person_says(88, &format!("/start {code}"));
    eventually("it was read", || h.server.waiting() == 0).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(h.telegram.status().account.map(|a| a.id), Some(ANA));
    assert_eq!(h.server.asked_for("sendMessage").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_else_gets_in_nor_an_answer() {
    let h = harness();
    h.telegram.set_key(KEY).await.unwrap();
    h.telegram.link().await.unwrap();
    h.until_listening().await;
    let code = h.code();
    h.server.message(json!({
        "text": format!("/start {code}"), "chat": { "id": -5, "type": "group" },
        "from": { "id": 66, "is_bot": false, "first_name": "Ana" },
    }));
    h.server.message(json!({ "something": "else" }));
    h.server.person_says(66, "hola");
    for n in 0..4 {
        h.server.person_says(66, &format!("/start {n}"));
    }
    let seen = || {
        h.server
            .asked_for("getUpdates")
            .last()
            .map(|a| a.what["offset"].clone())
    };
    eventually("it read them all", || seen() == Some(json!(1008))).await;
    assert_eq!(h.stage(), TelegramStage::Unlinked);
    assert!(h.telegram.status().link.is_some());

    // One more and the code is spoiled, even for its owner.
    h.server.person_says(66, "/start 5");
    eventually("spoiled", || h.telegram.status().link.is_none()).await;
    h.server.person_says(ANA, &format!("/start {code}"));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(h.stage(), TelegramStage::Unlinked);
    assert_eq!(h.server.asked_for("sendMessage").len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_code_does_not_last() {
    let h = harness_with(Pace {
        link: Duration::from_millis(1300),
        ..pace()
    });
    h.telegram.set_key(KEY).await.unwrap();
    h.telegram.link().await.unwrap();
    let old = h.code();
    eventually("expired", || h.telegram.status().link.is_none()).await;
    assert_eq!(h.telegram.status().trouble, None);

    h.telegram.link().await.unwrap();
    assert_ne!(h.code(), old);
    h.server.person_says(ANA, &format!("/start {old}"));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(h.stage(), TelegramStage::Unlinked);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_address_replaces_the_one_before() {
    let h = harness();
    h.telegram.set_key(KEY).await.unwrap();
    h.telegram.link().await.unwrap();
    let old = h.code();
    h.until_listening().await;
    h.telegram.link().await.unwrap();
    let new = h.code();
    h.server.person_says(ANA, &format!("/start {old}"));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(h.stage(), TelegramStage::Unlinked);
    h.server.person_says(ANA, &format!("/start {new}"));
    eventually("linked", || h.stage() == TelegramStage::On).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_stops_listening_when_the_window_closes() {
    let h = harness();
    h.telegram.set_key(KEY).await.unwrap();
    h.telegram.link().await.unwrap();
    h.until_listening().await;
    let code = h.code();
    h.telegram.stop_linking();
    h.server.person_says(ANA, &format!("/start {code}"));
    let before = h.server.asked().len();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(h.server.asked().len(), before);
    let status = h.telegram.status();
    assert_eq!((status.stage, status.link), (TelegramStage::Unlinked, None));
}

#[tokio::test(flavor = "multi_thread")]
async fn another_program_with_the_same_bot_ends_it() {
    let h = harness();
    h.telegram.set_key(KEY).await.unwrap();
    for _ in 0..2 {
        let why = "Conflict: terminated by other getUpdates request";
        h.server.next("getUpdates", Reply::Error(409, why));
    }
    h.telegram.link().await.unwrap();
    eventually("off", || {
        let status = h.telegram.status();
        status.trouble == Some(ErrorCode::TelegramBusy) && status.stage == TelegramStage::Off
    })
    .await;
    assert_eq!(h.env.keys.has(Secret::Bot), None);
    assert!(!h.env.notes().exists());
    // The window closes that step, and has yet to say why.
    h.telegram.stop_linking();
    let trouble = h.telegram.status().trouble;
    assert_eq!(trouble, Some(ErrorCode::TelegramBusy));
    // The first step starts again, and doesn't take the same key for a new one.
    h.copy(KEY);
    assert_eq!(
        code_of(h.telegram.look_for_key().await),
        ErrorCode::TelegramBusy
    );
    assert_eq!(h.stage(), TelegramStage::Off);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_waits_for_the_connection_to_come_back() {
    let h = harness();
    h.telegram.set_key(KEY).await.unwrap();
    for _ in 0..3 {
        h.server.next("getUpdates", Reply::Silence);
    }
    h.telegram.link().await.unwrap();
    h.server.person_says(ANA, &format!("/start {}", h.code()));
    eventually("linked", || h.stage() == TelegramStage::On).await;
    let statuses = h.env.statuses.lock().unwrap();
    let told = |s: &TelegramStatus| s.trouble == Some(ErrorCode::TelegramUnreachable);
    assert!(statuses.iter().any(told));
    assert_eq!(statuses.last().unwrap().trouble, None);
}

// ───────────────────────────── Sending ─────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn a_song_arrives_as_a_song() {
    let h = harness();
    h.link().await;
    let item = h.save("mi canción.mp3", "lo que suena");
    let send = h.send(item).await;
    // Asked again, it is the same one.
    assert_eq!(h.send(item).await.run_id, send.run_id);
    let last = h.end(&send).await;
    assert_eq!((last.stage, last.parts), (Stage::Done, 1));
    let stages = [Stage::Queued, Stage::Preparing, Stage::Sending, Stage::Done];
    assert_eq!(h.stages(&send), stages);

    let asked = &h.server.asked_for("sendAudio")[0];
    assert_eq!(field(asked, "chat_id"), ANA.to_string());
    assert_eq!(field(asked, "title"), "Una canción");
    assert_eq!(field(asked, "duration"), "100");
    let audio = asked
        .files
        .iter()
        .find(|(name, ..)| name == "audio")
        .unwrap();
    assert_eq!(audio.1, "mi canción.mp3");
    assert_eq!(audio.2, std::fs::read(h.song("mi canción.mp3")).unwrap());
    let thumbnail = asked.files.iter().find(|(name, ..)| name == "thumbnail");
    let argv: Vec<String> = serde_json::from_slice(&thumbnail.unwrap().2).unwrap();
    // With it, an MP3 loses its cover.
    assert!(!argv.contains(&"-ss".to_owned()), "{argv:?}");
    // Nothing says where it was.
    let folder = h.root.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        !asked.what.to_string().contains(&folder),
        "{:?}",
        asked.what
    );
    assert!(h.telegram.sends().is_empty());
    h.is_idle().await;
}

/// Every kind of file with a cover arrives with it. Run with `YMD_TEST_FFMPEG`, the folder it is
/// in.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs YMD_TEST_FFMPEG"]
async fn real_ffmpeg_finds_the_cover() {
    let Some(ffmpeg) = std::env::var_os("YMD_TEST_FFMPEG").map(PathBuf::from) else {
        return;
    };
    let h = harness();
    h.env.ffmpeg.set(ffmpeg.clone()).unwrap();
    h.link().await;
    let run = |args: &[&str]| {
        let out = std::process::Command::new(ffmpeg.join(exe_name("ffmpeg")))
            .current_dir(h.root.join("Música"))
            .args(["-v", "error"])
            .args(args)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{args:?}: {said}");
    };
    let picture = ["-f", "lavfi", "-i", "testsrc=s=640x640:d=20:r=5"];
    let sound = ["-f", "lavfi", "-i", "sine=duration=20"];
    run(&[&picture[..], &["-frames:v", "1", "cover.jpg"]].concat());
    run(&[&picture[..], &sound[..], &["-c:v", "mpeg4", "a.mp4"]].concat());
    let cover = [
        &sound[..],
        &["-i", "cover.jpg", "-map", "0", "-map", "1", "-c:v", "copy"],
        &["-disposition:v", "attached_pic"],
    ]
    .concat();
    for name in ["a.mp3", "a.m4a", "a.flac"] {
        run(&[&cover[..], &[name]].concat());
    }
    for (name, method) in [
        ("a.mp3", "sendAudio"),
        ("a.m4a", "sendAudio"),
        ("a.flac", "sendDocument"),
        ("a.mp4", "sendVideo"),
    ] {
        let before = h.server.asked_for(method).len();
        let send = h.send(h.record(&h.song(name))).await;
        assert_eq!(h.end(&send).await.stage, Stage::Done, "{name}");
        let asked = h.server.asked_for(method).swap_remove(before);
        let thumbnail = asked.files.iter().find(|(name, ..)| name == "thumbnail");
        let jpeg = &thumbnail.unwrap_or_else(|| panic!("{name} has no cover")).2;
        assert!(jpeg.starts_with(&[0xff, 0xd8]), "{name}");
        assert!(jpeg.len() < 200_000, "{name}: {}", jpeg.len());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn without_ffmpeg_it_arrives_all_the_same() {
    let h = harness();
    h.link().await;
    std::fs::remove_dir_all(h.root.join("bin")).unwrap();
    let item = h.save("a.m4a", "");
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    let asked = &h.server.asked_for("sendAudio")[0];
    assert_eq!((field(asked, "title"), asked.files.len()), ("Una", 1));

    let item = h.save("largo.m4a", "");
    h.enlarge("largo.m4a", 50_000_001);
    let send = h.send(item).await;
    assert_eq!(h.failure(&send).await.0, ErrorCode::FfmpegMissing);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_audio_arrives_in_parts() {
    let h = harness();
    h.link().await;
    // The first time one of its parts is still too large.
    let item = h.save("largo.mp3", "swollen 45");
    h.enlarge("largo.mp3", 60_000_000);
    let send = h.send(item).await;
    let last = h.end(&send).await;
    assert_eq!((last.stage, last.parts), (Stage::Done, 3));
    let asked = h.server.asked_for("sendAudio");
    let said: Vec<_> = asked.iter().map(|a| field(a, "title")).collect();
    let titles = [1, 2, 3].map(|n| format!("Una canción (parte {n} de 3)"));
    assert_eq!(said, titles);
    // The buttons are of the whole song, and go under the last one.
    let buttons = asked.iter().map(|a| a.what["reply_markup"].is_string());
    assert_eq!(buttons.collect::<Vec<_>>(), [false, false, true]);
    let first = String::from_utf8(asked[0].files.last().unwrap().2.clone()).unwrap();
    let argv: Vec<String> = serde_json::from_str(&first).unwrap();
    assert!(
        argv.windows(2).any(|pair| pair == ["-c:a", "copy"]),
        "{argv:?}"
    );
    let sends = h.env.sends.lock().unwrap().clone();
    let progress: Vec<f64> = sends.iter().filter_map(|s| s.progress).collect();
    assert!(progress.is_sorted(), "{progress:?}");
    h.is_idle().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_large_video_stays() {
    let h = harness();
    h.link().await;
    let item = h.save("a.mp4", "");
    h.enlarge("a.mp4", 50_000_001);
    let send = h.send(item).await;
    assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramTooLarge);
    assert_eq!(h.server.asked_for("sendVideo").len(), 0);
    // It can be dismissed.
    h.telegram.cancel_send(&send.run_id);
    assert!(h.telegram.sends().is_empty());

    h.enlarge("a.mp4", 50_000_000);
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    let asked = h.server.asked_for("sendVideo");
    assert_eq!(field(&asked[0], "caption"), "Una canción");
    assert_eq!(asked[0].files.last().unwrap().2.len(), 50_000_000);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cut_connection_is_tried_again() {
    let h = harness();
    h.link().await;
    let item = h.save("a.mp3", "");
    h.enlarge("a.mp3", 8_000_000);
    h.server.next("sendAudio", Reply::HangUp(100_000));
    h.server.next("sendAudio", Reply::Later(1));
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    assert!(h.stages(&send).contains(&Stage::Waiting));
    let whole = h
        .server
        .asked_for("sendAudio")
        .iter()
        .filter(|a| a.whole)
        .count();
    assert_eq!(whole, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_does_not_try_for_ever() {
    let h = harness();
    h.link().await;
    let item = h.save("a.mp3", "");
    h.enlarge("a.mp3", 8_000_000);
    for _ in 0..4 {
        h.server.next("sendAudio", Reply::HangUp(1000));
    }
    let send = h.send(item).await;
    assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramUnreachable);
    assert_eq!(h.server.asked_for("sendAudio").len(), 4);
}

/// Nobody knows whether it did its work: it could arrive twice.
#[tokio::test(flavor = "multi_thread")]
async fn what_arrived_whole_is_not_sent_again() {
    let h = harness();
    h.link().await;
    let page = "HTTP/1.1 504 X\r\nContent-Length: 4\r\n\r\nOops";
    for (n, reply) in [
        Reply::Silence,
        Reply::Error(502, "Bad Gateway"),
        Reply::Raw(page.into()),
    ]
    .into_iter()
    .enumerate()
    {
        let item = h.save(&format!("{n}.mp3"), "");
        h.server.next("sendAudio", reply);
        let send = h.send(item).await;
        assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramUnreachable);
        assert_eq!(h.server.asked_for("sendAudio").len(), n + 1);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_audio_goes_on_from_the_part_that_is_missing() {
    let h = harness();
    h.link().await;
    let item = h.save("largo.mp3", "swollen 45");
    h.enlarge("largo.mp3", 60_000_000);
    let sent = || {
        let asked = h.server.asked_for("sendAudio");
        let title = |a: &Asked| field(a, "title").to_owned();
        asked.iter().map(title).collect::<Vec<_>>()
    };
    let part = |n| format!("Una canción (parte {n} de 3)");
    h.server.next("sendAudio", Reply::Result(json!(true)));
    h.server.next("sendAudio", Reply::Error(400, "Bad Request"));
    let send = h.send(item).await;
    assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramFailed);
    assert_eq!(sent(), [part(1), part(2)]);

    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    assert_eq!(sent(), [part(1), part(2), part(2), part(3)]);
    // Once it is whole, another one is from the beginning.
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    assert_eq!(sent()[4..], [part(1), part(2), part(3)]);
}

/// The parts that are missing are those of another audio, though it weighs the same.
#[tokio::test(flavor = "multi_thread")]
async fn another_file_starts_from_the_first_part() {
    let h = harness();
    h.link().await;
    let item = h.save("largo.mp3", "swollen 45");
    h.enlarge("largo.mp3", 60_000_000);
    h.server.next("sendAudio", Reply::Result(json!(true)));
    h.server.next("sendAudio", Reply::Error(400, "Bad Request"));
    let send = h.send(item).await;
    assert_eq!(h.failure(&send).await.0, ErrorCode::TelegramFailed);

    let file = std::fs::File::options()
        .write(true)
        .open(h.song("largo.mp3"));
    let later = std::time::SystemTime::now() + Duration::from_secs(60);
    file.unwrap().set_modified(later).unwrap();
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    let asked = h.server.asked_for("sendAudio");
    let titles: Vec<_> = asked[2..].iter().map(|a| field(a, "title")).collect();
    let part = |n| format!("Una canción (parte {n} de 3)");
    assert_eq!(titles, [part(1), part(2), part(3)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_stops_moving_is_tried_again() {
    let h = harness();
    h.link().await;
    let item = h.save("a.mp3", "");
    h.enlarge("a.mp3", 40_000_000);
    h.server.next("sendAudio", Reply::Freeze(1000));
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Done);
    assert_eq!(h.server.asked_for("sendAudio").len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn canceling_cuts_the_connection() {
    // Longer than what `eventually` waits: only cutting it gets to the second one.
    let h = harness_with(Pace {
        stall: Duration::from_secs(60),
        ..pace()
    });
    h.link().await;
    let (first, second) = (h.save("a.mp3", ""), h.save("b.mp3", ""));
    h.enlarge("a.mp3", 40_000_000);
    h.server.next("sendAudio", Reply::Freeze(1000));
    let (first, second) = (h.send(first).await, h.send(second).await);
    // Until then, the second one could be who finds it frozen.
    let arrived = || h.server.asked_for("sendAudio").len() == 1;
    eventually("the first one gets there", arrived).await;
    assert_eq!(h.last(&first).stage, Stage::Sending);
    // One at a time.
    assert_eq!(h.last(&second).stage, Stage::Queued);
    h.telegram.cancel_send(&first.run_id);
    assert_eq!(h.last(&first).stage, Stage::Canceled);
    assert_eq!(h.end(&second).await.stage, Stage::Done);
    assert_eq!(h.last(&first).stage, Stage::Canceled);
    h.is_idle().await;
}

/// Between looking at the entry and queuing it, when `forget_gone` does not see it yet.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_leaves_is_not_sent() {
    let h = harness();
    h.link().await;
    let item = h.save("a.mp3", "");
    h.env.leaving.store(true, Ordering::SeqCst);
    let send = h.send(item).await;
    assert_eq!(h.end(&send).await.stage, Stage::Canceled);
    assert_eq!(h.server.asked_for("sendAudio").len(), 0);
    assert!(h.telegram.sends().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn only_files_of_the_catalog_go() {
    let h = harness();
    h.link().await;
    assert_eq!(
        code_of(h.telegram.send(12345).await),
        ErrorCode::FileChanged
    );

    let gone = h.save("a.mp3", "");
    std::fs::remove_file(h.song("a.mp3")).unwrap();
    let send = h.send(gone).await;
    assert_eq!(h.failure(&send).await.0, ErrorCode::FileChanged);

    std::fs::create_dir(h.song("carpeta.mp3")).unwrap();
    let folder = h.record(&h.song("carpeta.mp3"));
    let send = h.send(folder).await;
    assert_eq!(h.failure(&send).await.0, ErrorCode::FileChanged);

    // Taken out of the catalog on the way, it stops.
    let item = h.save("b.mp3", "");
    h.enlarge("b.mp3", 40_000_000);
    h.server.next("sendAudio", Reply::Freeze(1000));
    let send = h.send(item).await;
    eventually("on its way", || h.last(&send).stage == Stage::Sending).await;
    h.env.history.delete(item).unwrap();
    h.telegram.forget_gone();
    assert_eq!(h.last(&send).stage, Stage::Canceled);
    assert_eq!(
        h.server
            .asked_for("sendAudio")
            .iter()
            .filter(|a| a.whole)
            .count(),
        0
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn closing_ymd_does_not_wait_for_a_file() {
    let h = harness_with(Pace {
        stall: Duration::from_secs(60),
        ..pace()
    });
    h.link().await;
    let item = h.save("a.mp3", "");
    h.enlarge("a.mp3", 40_000_000);
    h.server.next("sendAudio", Reply::Freeze(1000));
    let send = h.send(item).await;
    eventually("on its way", || h.last(&send).stage == Stage::Sending).await;
    let started = Instant::now();
    h.telegram.shutdown().await;
    // It gives up after 5 s: cutting the connection takes a moment.
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(h.telegram.send(item).await.is_err());
    // What it knows stays for the next time.
    assert!(h.env.notes().exists());
}

// ───────────────────────────── What goes wrong ─────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn it_talks_to_nobody_else() {
    let h = harness();
    let other = server::Telegram::start();
    let moved = format!(
        "HTTP/1.1 307 X\r\nLocation: {}/bot{KEY}/getMe\r\nContent-Length: 0\r\n\r\n",
        other.url
    );
    h.server.next("getMe", Reply::Raw(moved));
    assert_eq!(
        code_of(h.telegram.set_key(KEY).await),
        ErrorCode::TelegramFailed
    );
    assert_eq!(other.asked().len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_has_a_limit() {
    let h = harness();
    let body = format!(
        "{{\"ok\":true,\"result\":\"{}\"}}",
        "a".repeat(2 * 1024 * 1024)
    );
    let length = body.len();
    let endless = format!("HTTP/1.1 200 X\r\nContent-Length: {length}\r\n\r\n{body}");
    h.server.next("getMe", Reply::Raw(endless));
    let error = h.telegram.set_key(KEY).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::TelegramFailed);
    assert!(error.detail.len() < 400);
}

#[tokio::test(flavor = "multi_thread")]
async fn each_failure_has_its_reason() {
    let h = harness();
    h.link().await;
    let item = h.save("a.mp3", "");
    for (reply, expected) in [
        (Reply::Error(401, "Unauthorized"), ErrorCode::TelegramKey),
        (
            Reply::Error(403, "Forbidden: bot was blocked by the user"),
            ErrorCode::TelegramBlocked,
        ),
        (
            Reply::Error(400, "Bad Request: chat not found"),
            ErrorCode::TelegramBlocked,
        ),
        (
            Reply::Error(413, "Request Entity Too Large"),
            ErrorCode::TelegramTooLarge,
        ),
        (
            Reply::Error(400, "Bad Request: something else"),
            ErrorCode::TelegramFailed,
        ),
        (Reply::Later(4000), ErrorCode::TelegramFailed),
        (
            Reply::Raw("HTTP/1.1 200 X\r\nContent-Length: 2\r\n\r\nhi".into()),
            ErrorCode::TelegramFailed,
        ),
    ] {
        h.server.next("sendAudio", reply);
        let send = h.send(item).await;
        assert_eq!(h.failure(&send).await.0, expected);
    }
    // Tried again, the failed one leaves the list.
    assert_eq!(h.telegram.sends().len(), 1);
}

/// It is in the address of every request, so any error could carry it.
#[tokio::test(flavor = "multi_thread")]
async fn the_key_is_in_no_trace() {
    let h = harness();
    // Nobody listens there.
    let nowhere = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let lost = Telegram::at(
        h.env.clone(),
        Places::only(&format!("http://{nowhere}")),
        pace(),
    );
    let mut details = vec![lost.set_key(KEY).await.unwrap_err()];
    let echo = format!("HTTP/1.1 404 X\r\nContent-Length: 90\r\n\r\n/bot{KEY}/getMe");
    let said = json!({ "ok": false, "error_code": 400, "description": format!("no /bot{KEY}/x") });
    let said = said.to_string();
    let said = format!(
        "HTTP/1.1 400 X\r\nContent-Length: {}\r\n\r\n{said}",
        said.len()
    );
    for reply in [
        Reply::Silence,
        Reply::Raw(echo),
        Reply::Raw("nada".into()),
        Reply::Raw(said),
    ] {
        h.server.next("getMe", reply);
        details.push(h.telegram.set_key(KEY).await.unwrap_err());
    }
    h.link().await;
    let item = h.save("a.mp3", "");
    h.server.next("sendAudio", Reply::Silence);
    let send = h.send(item).await;
    h.failure(&send).await;
    assert!(h.env.notes().exists());

    let traces = format!("{details:?}{}", h.traces());
    assert!(
        traces.contains("ymd_test_bot") && traces.contains("reqwest"),
        "it looked at nothing"
    );
    assert!(!traces.contains(SECRET), "the key is somewhere");
}

/// What is under way when ymd closes can still ask for one more thing, which nobody would stop.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_begins_once_it_is_closing() {
    let h = harness();
    h.telegram.set_key(KEY).await.unwrap();
    h.telegram.shutdown().await;
    h.telegram.link().await.unwrap();
    h.server.person_says(ANA, &format!("/start {}", h.code()));
    eventually("nothing is left open", || {
        h.server.waiting() == 0 && Arc::strong_count(&h.telegram) == 1
    })
    .await;
    assert_ne!(h.stage(), TelegramStage::On);
    assert_eq!(h.server.asked_for("sendMessage").len(), 0);
}
