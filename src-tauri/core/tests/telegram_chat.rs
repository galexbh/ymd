//! Asking for downloads in the chat of the bot: ymd whole, with its queue and its catalog, against
//! a fake Telegram and `fake-ytdlp`. Only the keychain and the window are of the test.
#![cfg(feature = "test-support")]

#[path = "support/own.rs"]
mod own;
use own::own;

#[path = "support/process.rs"]
#[allow(dead_code)] // It only ends some.
mod process;
#[path = "support/telegram.rs"]
#[allow(dead_code)] // The other one uses the rest.
mod server;
#[path = "support/straight.rs"]
#[allow(dead_code)] // The same.
mod straight;

use pretty_assertions::assert_eq;
use serde_json::{json, Value};
use server::{Asked, Reply};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ymd_core::app::{App, Core, Event, Shell};
use ymd_core::auth::keychain::SecretStore;
use ymd_core::deps::{manifest, separator, translator, Tools};
use ymd_core::history::History;
use ymd_core::model::{
    CmdResult, DepId, EnqueueRequest, ErrorCode, HistoryItem, HistoryQuery, Job, JobId, JobStage,
    Language, ProbeResult, SeparateRequest, SeparationOutput, SeparationQuality, Settings,
    SiteCredential, TelegramSend, TelegramStage, TelegramStatus, VideoContainer,
};
use ymd_core::paths::{exe_name, AppPaths};
use ymd_core::separate::Separations;
use ymd_core::telegram::key::{KeyStore, Secret};
use ymd_core::telegram::{Later, Pace, Places, Telegram, TelegramEnv};
use ymd_core::transcribe::Transcripts;
use ymd_core::ytdlp::progress::SavedFile;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-ytdlp");
const KEY: &str = "123456789:AAExampleExampleExample-Example_Exa";
const API_HASH: &str = "0123456789abcdef0123456789abcdef";
const ANA: i64 = 77;

/// Whether it is locked, too.
#[derive(Default)]
struct FakeKeys(Mutex<HashMap<&'static str, String>>, AtomicBool);

impl KeyStore for FakeKeys {
    fn get(&self, which: Secret) -> anyhow::Result<Option<String>> {
        Ok(self.0.lock().unwrap().get(which.entry()).cloned())
    }
    fn set(&self, which: Secret, secret: &str) -> anyhow::Result<()> {
        self.0.lock().unwrap().insert(which.entry(), secret.into());
        Ok(())
    }
    fn delete(&self, which: Secret) -> anyhow::Result<()> {
        anyhow::ensure!(!self.1.load(Ordering::SeqCst), "it is locked");
        self.0.lock().unwrap().remove(which.entry());
        Ok(())
    }
}

/// The real one, but for the keychain.
struct Env {
    core: Arc<Core>,
    keys: Arc<FakeKeys>,
}

impl TelegramEnv for Env {
    fn settings(&self) -> Arc<Settings> {
        self.core.settings()
    }
    fn tools(&self) -> Later<'_, Tools> {
        TelegramEnv::tools(&*self.core)
    }
    fn english(&self) -> bool {
        TelegramEnv::english(&*self.core)
    }
    fn tmp_dir(&self) -> PathBuf {
        TelegramEnv::tmp_dir(&*self.core)
    }
    fn history(&self) -> &History {
        TelegramEnv::history(&*self.core)
    }
    fn keys(&self) -> &dyn KeyStore {
        &*self.keys
    }
    fn notes(&self) -> PathBuf {
        self.core.notes()
    }
    fn clipboard(&self) -> Option<String> {
        None
    }
    fn clear_clipboard(&self) {}
    fn status(&self, status: &TelegramStatus) {
        self.core.status(status);
    }
    fn send(&self, send: &TelegramSend) {
        self.core.send(send);
    }
    fn download(&self, request: EnqueueRequest) -> Later<'_, CmdResult<Job>> {
        self.core.download(request)
    }
    fn job(&self, id: &JobId) -> Option<Job> {
        self.core.job(id)
    }
    fn resume(&self, id: JobId) -> Later<'_, CmdResult<()>> {
        self.core.resume(id)
    }
    fn cancel(&self, id: JobId) -> Later<'_, CmdResult<()>> {
        self.core.cancel(id)
    }
    fn probe<'a>(&'a self, url: &'a str) -> Later<'a, CmdResult<ProbeResult>> {
        self.core.probe(url)
    }
    fn separations(&self) -> CmdResult<Arc<Separations>> {
        self.core.separations()
    }
    fn transcripts(&self) -> CmdResult<Arc<Transcripts>> {
        self.core.transcripts()
    }
}

struct Window;

impl Shell for Window {
    fn emit(&self, _: Event<'_>) {}
    fn locale(&self) -> Option<String> {
        None
    }
    fn clipboard(&self) -> Option<String> {
        None
    }
    fn clear_clipboard(&self) {}
    fn open_page(&self, _: &str) -> CmdResult<()> {
        panic!("nothing is opened")
    }
    fn open_folder(&self, _: &Path) -> CmdResult<()> {
        panic!("nothing is opened")
    }
    fn show_file(&self, _: &Path) -> CmdResult<()> {
        panic!("nothing is opened")
    }
}

struct NoAccounts;

impl SecretStore for NoAccounts {
    fn get(&self, _: &str) -> anyhow::Result<Option<(String, String)>> {
        Ok(None)
    }
    fn set(&self, _: &str, _: &str, _: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn delete(&self, _: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn list(&self) -> anyhow::Result<Vec<SiteCredential>> {
        Ok(Vec::new())
    }
}

/// What stays when ymd closes.
struct Pc {
    root: PathBuf,
    server: server::Telegram,
    straight: straight::Servers,
    keys: Arc<FakeKeys>,
    pace: Pace,
    _dir: tempfile::TempDir,
}

fn pace() -> Pace {
    Pace {
        first: Duration::from_millis(20),
        longest: Duration::from_millis(200),
        tries: 3,
        stall: Duration::from_millis(1500),
        link: Duration::from_secs(20),
        busy: Duration::from_millis(500),
        edit: Duration::from_millis(20),
    }
}

/// `https://fake.example/<scenario>`, which `fake-ytdlp` understands.
fn page(scenario: &str) -> String {
    format!("https://fake.example/{scenario}")
}

async fn eventually(what: &str, mut is_so: impl FnMut() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < Duration::from_secs(20), "never: {what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

impl Pc {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        for name in ["data/tmp", "data/auth", "config", "bin", "Videos", "Music"] {
            std::fs::create_dir_all(root.join(name)).unwrap();
        }
        for name in ["yt-dlp", "ffmpeg", "ffprobe"] {
            std::fs::copy(FAKE, root.join("bin").join(exe_name(name))).unwrap();
        }
        // What yt-dlp is told, a line each time.
        std::fs::write(root.join("bin").join("yt-dlp.argv"), "").unwrap();
        Self {
            root,
            server: server::Telegram::start(),
            straight: straight::Servers::start(),
            keys: Arc::default(),
            pace: pace(),
            _dir: dir,
        }
    }

    /// Opens ymd, which goes on listening if it did before.
    async fn open(&self, change: impl FnOnce(&mut Settings)) -> Arc<App> {
        let folder = |name: &str| self.root.join(name);
        let mut settings = ymd_core::settings::defaults(&folder("Videos"), &folder("Music"));
        let bin = folder("bin").to_string_lossy().into_owned();
        settings.bin_dir = Some(bin);
        settings.language = Language::Es;
        change(&mut settings);
        let paths = AppPaths::new(
            folder("data"),
            folder("config"),
            settings.bin_dir.as_deref(),
        );
        let history = Arc::new(History::open(&paths.history_db()).unwrap());
        let core = Core::new(
            Arc::new(Window),
            paths,
            settings,
            history,
            Arc::new(NoAccounts),
        );
        let app = App::with_telegram(core, |core| {
            let keys = Arc::clone(&self.keys);
            let env = Arc::new(Env { core, keys });
            let places = Places {
                api: self.server.url.clone(),
                direct: Some(self.straight.address),
            };
            Telegram::at(env, places, self.pace)
        });
        app.telegram.wake().await;
        app
    }

    /// Opens ymd for the first time and links the account of Ana.
    async fn linked_with(&self, change: impl FnOnce(&mut Settings)) -> Arc<App> {
        let app = self.open(change).await;
        link(self, &app).await;
        eventually("dressed", || {
            let asked = |method| !self.server.asked_for(method).is_empty();
            asked("setMyProfilePhoto") && asked("setMyDescription") && asked("sendMessage")
        })
        .await;
        self.has_read_everything().await;
        app
    }

    async fn linked(&self) -> Arc<App> {
        self.linked_with(|_| {}).await
    }

    /// The same, once she gets what she asks for in that format.
    async fn linked_for(&self, preset: &str, change: impl Fn(&mut Settings) + Copy) -> Arc<App> {
        close(self.linked_with(change).await).await;
        self.rewrite_notes(|notes| notes["chat"]["preset"] = preset.into());
        self.open(change).await
    }

    /// Changes what is written down, with ymd closed.
    fn rewrite_notes(&self, change: impl FnOnce(&mut Value)) {
        let mut notes = self.notes();
        change(&mut notes);
        let file = self.root.join("data/auth/telegram.json");
        std::fs::write(file, notes.to_string()).unwrap();
    }

    fn ana_says(&self, text: &str) {
        self.server.person_says(ANA, text);
    }

    fn ana_presses(&self, button: &Value) {
        let data = button["callback_data"].as_str().unwrap();
        self.server.person_presses(ANA, 2, data);
    }

    /// Everything that was written to the bot is attended to.
    async fn has_read_everything(&self) {
        eventually("it reads everything", || self.server.waiting() == 0).await;
    }

    /// What the bot said, in order, with the buttons of each one. Not its greeting.
    fn said(&self) -> Vec<(String, Vec<Value>)> {
        let asked = self.server.asked();
        let spoke = |a: &&Asked| matches!(&*a.method, "sendMessage" | "editMessageText");
        let said = asked.iter().filter(spoke).skip(1).map(|a| {
            let rows = a.what["reply_markup"]["inline_keyboard"].as_array();
            let buttons = rows.unwrap().iter().map(|row| row[0].clone()).collect();
            (a.what["text"].as_str().unwrap().to_owned(), buttons)
        });
        said.collect()
    }

    /// The first message with `text`, and its buttons.
    async fn hears(&self, text: &str) -> (String, Vec<Value>) {
        let mut found = None;
        let started = Instant::now();
        while found.is_none() {
            let said = self.said();
            found = said.iter().find(|(t, _)| t.contains(text)).cloned();
            let waited = started.elapsed();
            assert!(waited < Duration::from_secs(20), "never: {text}\n{said:#?}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        found.unwrap()
    }

    /// The files that arrived whole: how, and their name.
    fn files(&self) -> Vec<(String, String)> {
        let sent = self.server.asked().into_iter();
        let sent = sent.filter(|a| a.whole && a.method.starts_with("send"));
        sent.filter_map(|a| {
            let file = a.files.iter().find(|(field, ..)| field != "thumbnail")?;
            assert_eq!(a.what["chat_id"], ANA.to_string());
            Some((a.method, file.1.clone()))
        })
        .collect()
    }

    /// The buttons a file came with, by rows.
    fn under(&self, file: usize) -> Vec<Vec<Value>> {
        let sent = self.server.asked().into_iter();
        let mut sent =
            sent.filter(|a| a.whole && !a.files.is_empty() && a.what["chat_id"] != Value::Null);
        let markup = sent.nth(file).unwrap().what["reply_markup"].clone();
        let markup: Value = serde_json::from_str(markup.as_str().unwrap()).unwrap();
        rows(&markup)
    }

    /// Presses a button of the message of a file, and returns the ones it has then.
    async fn opens(&self, message: i64, button: &Value) -> Vec<Vec<Value>> {
        let changes = || self.server.asked_for("editMessageReplyMarkup");
        let heard = || self.server.asked_for("answerCallbackQuery");
        let before = (changes().len(), heard().len());
        let data = button["callback_data"].as_str().unwrap();
        self.server.person_presses(ANA, message, data);
        // Two requests, in any order.
        eventually("its buttons change, and it is heard", || {
            changes().len() > before.0 && heard().len() > before.1
        })
        .await;
        let last = changes().pop().unwrap();
        assert_eq!(last.what["message_id"], message);
        rows(&last.what["reply_markup"])
    }

    /// Presses a button that only shows a note.
    async fn notes_of(&self, message: i64, data: &str) -> Value {
        let heard = || self.server.asked_for("answerCallbackQuery");
        let before = heard().len();
        self.server.person_presses(ANA, message, data);
        eventually("it is heard", || heard().len() > before).await;
        heard().pop().unwrap().what["text"].clone()
    }

    async fn gets(&self, count: usize) -> Vec<(String, String)> {
        eventually("the file arrives", || self.files().len() >= count).await;
        self.files()
    }

    /// What yt-dlp was told to download.
    fn downloads(&self) -> Vec<Vec<String>> {
        let all = std::fs::read_to_string(self.root.join("bin").join("yt-dlp.argv")).unwrap();
        let all = all.lines().map(|line| serde_json::from_str(line).unwrap());
        let all = all.filter(|argv: &Vec<String>| argv.iter().any(|a| a == "--newline"));
        all.collect()
    }

    /// The processes of the `hang` scenarios, which write themselves down in the folder of their
    /// download.
    fn hanging(&self) -> Vec<u32> {
        let folders = std::fs::read_dir(self.root.join("data").join("tmp")).unwrap();
        let lists = folders.map(|folder| folder.unwrap().path().join("pids.txt"));
        let lists: Vec<_> = lists
            .filter_map(|l| std::fs::read_to_string(l).ok())
            .collect();
        let pids = lists.iter().flat_map(|list| list.split_whitespace());
        pids.map(|pid| pid.parse().unwrap()).collect()
    }

    /// The download is half way: before that, the next one would hang too.
    async fn hangs(&self) {
        eventually("it hangs", || self.hanging().len() == 2).await;
    }

    fn notes(&self) -> Value {
        let notes = self.root.join("data").join("auth").join("telegram.json");
        serde_json::from_slice(&std::fs::read(notes).unwrap()).unwrap()
    }

    /// The message of the first order is known. Closed before Telegram answers with its number, ymd
    /// writes another one the next time.
    async fn knows_its_message(&self) {
        eventually("its message is known", || {
            self.notes()["chat"]["orders"][0]["message"].is_i64()
        })
        .await;
    }

    /// There is nothing more to say.
    async fn quiet(&self) {
        let asked = || self.server.asked().len() - self.server.asked_for("getUpdates").len();
        let mut before = usize::MAX;
        while asked() != before {
            before = asked();
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Nothing is left to do of what was asked for.
    async fn has_no_orders(&self) {
        eventually("nothing under way", || {
            self.notes()["chat"]["orders"] == json!([])
        })
        .await;
    }
}

fn rows(markup: &Value) -> Vec<Vec<Value>> {
    let rows = markup["inline_keyboard"].as_array().unwrap();
    let rows = rows.iter().map(|row| row.as_array().unwrap().clone());
    rows.collect()
}

fn texts(rows: &[Vec<Value>]) -> Vec<Vec<&str>> {
    let rows = rows.iter().map(|row| {
        let texts = row.iter().map(|button| button["text"].as_str().unwrap());
        texts.collect()
    });
    rows.collect()
}

/// The button that begins with `text`.
fn named<'a>(rows: &'a [Vec<Value>], text: &str) -> &'a Value {
    let is_it = |b: &&Value| b["text"].as_str().unwrap().starts_with(text);
    let found = rows.iter().flatten().find(is_it);
    found.unwrap_or_else(|| panic!("no {text} in {:?}", texts(rows)))
}

fn catalog(app: &App) -> Vec<HistoryItem> {
    let all = HistoryQuery {
        search: None,
        kind: None,
        album: None,
        limit: 100,
        offset: 0,
    };
    app.core.history.query(&all).unwrap().items
}

/// The runtime waits for what they say, and a test that fails would never end.
impl Drop for Pc {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.hanging().into_iter().for_each(|pid| {
                process::end(pid);
            });
        }
    }
}

async fn link(pc: &Pc, app: &App) {
    app.telegram.set_key(KEY).await.unwrap();
    let link = app.telegram.link().await.unwrap().link.unwrap();
    let code = link.split_once("?start=").unwrap().1;
    pc.server.person_says(ANA, &format!("/start {code}"));
    eventually("linked", || {
        app.telegram.status().stage == TelegramStage::On
    })
    .await;
}

/// Closes ymd, whole: with the catalog open, Windows would not delete the folder.
async fn close(app: Arc<App>) {
    app.shutdown().await;
    let core = Arc::downgrade(&app.core);
    drop(app);
    eventually("nothing is left open", || core.strong_count() == 0).await;
}

// ───────────────────────────── A link ─────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn a_link_comes_back_as_a_file() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("slow/30"));
    let (first, buttons) = pc.hears("N.º 000001").await;
    // It says how it goes by then.
    assert!(
        ["En cola", "Descargando"].iter().any(|s| first.contains(s)),
        "{first}"
    );
    assert_eq!(buttons[0]["text"], "Cancelar");
    pc.hears("Fake Video\nN.º 000001 · Descargando").await;

    assert_eq!(
        pc.gets(1).await,
        [("sendAudio".into(), "Fake Video.m4a".into())]
    );
    // Its message goes away: the file says it all.
    eventually("the message goes", || {
        let gone = pc.server.asked_for("deleteMessage");
        gone.first().is_some_and(|a| a.what["message_id"] == 2)
    })
    .await;
    pc.has_no_orders().await;

    // It is a download like the rest.
    let saved = catalog(&app);
    assert_eq!((saved.len(), saved[0].seq), (1, Some(1)));
    assert_eq!(app.jobs.list()[0].stage, JobStage::Done);
    // The link goes to yt-dlp as what it is, after everything that could be an option.
    let argv = &pc.downloads()[0];
    assert_eq!(argv[argv.len() - 2..], ["--".to_owned(), page("slow/30")]);
    close(app).await;
}

/// P3, without a slow Telegram getting in the way.
#[tokio::test(flavor = "multi_thread")]
async fn it_gets_in_the_queue_at_once() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.server.next("sendMessage", Reply::Freeze(0));
    let asked = Instant::now();
    pc.ana_says(&page("hang?1"));
    pc.ana_says(&page("hang?2"));
    eventually("both are in the queue", || app.jobs.list().len() == 2).await;
    assert!(
        asked.elapsed() < Duration::from_secs(1),
        "{:?}",
        asked.elapsed()
    );
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_can_have_several_links() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&format!(
        "Una {} y otra {} y otra vez {}",
        page("success/one"),
        page("success/two"),
        page("success/one")
    ));
    pc.gets(2).await;
    pc.has_no_orders().await;
    assert_eq!(app.jobs.list().len(), 2);
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_list_gives_one_file() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("playlist/5"));
    assert_eq!(pc.gets(1).await[0].1, "Fake Item 1.m4a");
    pc.has_no_orders().await;
    assert_eq!((pc.files().len(), catalog(&app).len()), (1, 1));
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failure_says_why() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("error/private"));
    let (text, buttons) = pc.hears("Fallido").await;
    assert_eq!(text, "N.º 000001 · Fallido\nEl video es privado");
    assert!(buttons.is_empty());
    pc.has_no_orders().await;
    assert!(pc.files().is_empty());
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_with_nothing_says_so() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("sleep/0"));
    pc.hears("Ese enlace no tiene nada que descargar").await;
    pc.has_no_orders().await;
    close(app).await;
}

/// With its archive yt-dlp downloads a video once.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_downloaded_before_is_sent() {
    let pc = Pc::new();
    // The recorded video is what the probe says there is at any link.
    let link = page("success/YE7VzlLtp-4");
    let app = pc.linked_with(|s| s.use_download_archive = true).await;
    pc.ana_says(&link);
    pc.gets(1).await;
    pc.has_no_orders().await;
    pc.ana_says(&link);
    pc.gets(2).await;
    pc.has_no_orders().await;
    assert_eq!(catalog(&app).len(), 1);
    close(app).await;
}

// ───────────────────────────── Who, and what ─────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn it_obeys_only_the_linked_account() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("success"));
    pc.gets(1).await;
    pc.has_no_orders().await;
    // A button that works, for whoever is linked.
    let number = pc.notes()["chat"]["files"][0]["number"].clone();
    let always = format!("file:{number}:as:mp3-320");
    pc.quiet().await;
    let before = pc.server.asked().len() - pc.server.asked_for("getUpdates").len();
    let from = |id: i64| json!({ "id": id, "is_bot": false, "first_name": "Ana" });
    let text = page("success");
    pc.server.person_says(78, &text);
    for (who, place) in [
        (from(ANA), json!({ "id": -100, "type": "group" })),
        (from(ANA), json!({ "id": -100, "type": "channel" })),
        (from(78), json!({ "id": ANA, "type": "private" })),
        (from(ANA), json!({ "id": 78, "type": "private" })),
        (
            json!({ "id": ANA, "is_bot": true, "first_name": "Ana" }),
            json!({ "id": ANA, "type": "private" }),
        ),
    ] {
        pc.server
            .message(json!({ "message_id": 1, "text": text, "from": who, "chat": place }));
        pc.server.press(json!({
            "id": "1", "from": who, "data": always,
            "message": { "message_id": 2, "chat": place },
        }));
    }
    // One without a sender, as in a channel.
    pc.server.message(
        json!({ "message_id": 1, "text": text, "chat": { "id": ANA, "type": "private" } }),
    );
    pc.has_read_everything().await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let after = pc.server.asked().len() - pc.server.asked_for("getUpdates").len();
    assert_eq!(after, before, "nobody else gets an answer");
    assert_eq!(app.jobs.list().len(), 1);
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forwarded_message_is_an_order_too() {
    let pc = Pc::new();
    let app = pc.linked().await;
    let forwards = |id: i64, what: Value| {
        let mut message = json!({
            "message_id": id, "forward_origin": { "type": "channel" },
            "from": { "id": ANA, "is_bot": false, "first_name": "Ana" },
            "chat": { "id": ANA, "type": "private" },
        });
        let fields = message.as_object_mut().unwrap();
        fields.extend(what.as_object().unwrap().clone());
        pc.server.message(message);
    };
    forwards(100, json!({ "text": page("success/one") }));
    // An album: the text goes with one of its photos.
    let caption = format!("La nueva: {}", page("success/two"));
    forwards(
        101,
        json!({ "caption": caption, "photo": [], "media_group_id": "7" }),
    );
    forwards(102, json!({ "photo": [], "media_group_id": "7" }));
    pc.gets(2).await;
    pc.has_no_orders().await;
    assert_eq!(app.jobs.list().len(), 2);
    let helped = |pc: &Pc| {
        let said = pc.said().into_iter();
        said.filter(|(text, _)| text.starts_with("Mándame el enlace"))
            .count()
    };
    assert_eq!(helped(&pc), 0, "the rest of the album needs no answer");

    // The same checks as for any other.
    forwards(103, json!({ "text": "http://192.168.1.1/admin" }));
    pc.hears("Este enlace no es compatible").await;
    // What has no link in sight, although there is one behind its text.
    let hidden = json!([{ "type": "text_link", "offset": 0, "length": 4, "url": page("success") }]);
    forwards(104, json!({ "text": "aquí", "entities": hidden }));
    forwards(105, json!({ "photo": [] }));
    eventually("two answers", || helped(&pc) == 2).await;
    assert_eq!(app.jobs.list().len(), 2);
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_web_pages_get_in_the_queue() {
    let pc = Pc::new();
    let app = pc.linked().await;
    for text in [
        "file:///etc/passwd",
        "http://192.168.1.1/admin",
        "http://localhost:631/",
        "https://ana:clave@example.com/a",
    ] {
        pc.ana_says(text);
    }
    eventually("four answers", || pc.said().len() == 4).await;
    for (text, _) in pc.said() {
        assert_eq!(text, "Este enlace no es compatible");
    }
    for text in ["--exec=calc", "hola", "/start"] {
        pc.ana_says(text);
    }
    eventually("three more", || pc.said().len() == 7).await;
    for (text, _) in &pc.said()[4..] {
        assert!(text.starts_with("Mándame el enlace"), "{text}");
    }
    assert!(app.jobs.list().is_empty());
    assert!(pc.downloads().is_empty());
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn there_is_a_limit_of_unfinished_requests() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("success"));
    pc.gets(1).await;
    pc.has_no_orders().await;
    let many: Vec<_> = (0..60).map(|n| page(&format!("hang?{n}"))).collect();
    pc.ana_says(&many.join(" "));
    pc.hears("Ya hay 50 pedidos sin terminar").await;
    assert_eq!(app.jobs.list().len(), 51);
    let refused = || {
        let said = pc.said().into_iter();
        said.filter(|(t, _)| t.contains("Ya hay")).count()
    };
    assert_eq!(refused(), 1, "it says it once");
    // What is asked for with a button is one more.
    let number = pc.notes()["chat"]["files"][0]["number"].clone();
    for (what, times) in [("as:mp3-320", 2), ("text", 3)] {
        pc.notes_of(900, &format!("file:{number}:{what}")).await;
        eventually("it says it again", || refused() == times).await;
    }
    assert_eq!(pc.notes()["chat"]["errands"], json!([]));
    assert_eq!(app.jobs.list().len(), 51);
    close(app).await;
}

/// The window can call a download anything, and the site can call a video anything.
#[tokio::test(flavor = "multi_thread")]
async fn it_writes_plain_words() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("slow/20"));
    pc.gets(1).await;
    pc.has_no_orders().await;
    let root = pc.root.to_string_lossy().into_owned();
    for asked in pc.server.asked() {
        assert_eq!(asked.what["parse_mode"], Value::Null, "{}", asked.method);
        assert!(!asked.what.to_string().contains(&root), "{}", asked.what);
        assert_eq!(asked.key, KEY);
    }
    close(app).await;
}

// ───────────────────────────── The buttons of a file ─────────────────────────────

/// The message a file is in: the fake server does not number them.
const FILE: i64 = 900;
/// What is under a file.
const HOME: [&[&str]; 2] = [&["Video", "Música"], &["Otros formatos"]];

#[tokio::test(flavor = "multi_thread")]
async fn a_file_arrives_with_its_buttons() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("success"));
    pc.gets(1).await;
    pc.has_no_orders().await;
    let buttons = pc.under(0);
    assert_eq!(texts(&buttons), HOME);
    // What they carry: a number of the chat, and what to do.
    let filed = pc.notes()["chat"]["files"][0].clone();
    let number = filed["number"].as_u64().unwrap();
    let all = buttons.iter().flatten();
    for (button, what) in all.zip(["video", "music", "more"]) {
        assert_eq!(button["callback_data"], format!("file:{number}:{what}"));
    }
    let item = catalog(&app)[0].id;
    assert_eq!(filed["item"], item);
    assert_ne!(number, u64::try_from(item).unwrap());

    // From the window it is the same file, with the same buttons.
    app.telegram.send(item).await.unwrap();
    pc.gets(2).await;
    assert_eq!(pc.under(1), buttons);
    assert_eq!(pc.notes()["chat"]["files"], json!([filed]));
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn there_are_no_commands() {
    let pc = Pc::new();
    let app = pc.linked().await;
    assert_eq!(pc.server.asked_for("deleteMyCommands").len(), 1);
    assert!(pc.server.asked_for("setMyCommands").is_empty());
    for text in ["/formato", "/format"] {
        pc.ana_says(text);
    }
    eventually("two answers", || pc.said().len() == 2).await;
    for (text, buttons) in pc.said() {
        assert!(text.starts_with("Mándame el enlace"), "{text}");
        assert!(!text.contains('/') && buttons.is_empty(), "{text}");
    }
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_menu_stays_in_its_message() {
    let pc = Pc::new();
    let own = |settings: &mut Settings| {
        let mut own = settings.presets[3].clone();
        (own.id, own.name, own.builtin) = ("custom-1".into(), "Para el carro".into(), false);
        settings.presets.push(own);
    };
    let app = pc.linked_with(own).await;
    pc.ana_says(&page("success"));
    pc.gets(1).await;
    pc.has_no_orders().await;
    let home = pc.under(0);
    let said = pc.said().len();

    let music = pc.opens(FILE, named(&home, "Música")).await;
    let expected = [
        vec!["MP3 320 kbps", "M4A (AAC)"],
        vec!["Audio original", "Para el carro"],
        vec!["‹ Volver"],
    ];
    assert_eq!(texts(&music), expected);
    assert_eq!(pc.opens(FILE, named(&music, "‹ Volver")).await, home);
    let video = pc.opens(FILE, named(&home, "Video")).await;
    assert_eq!(pc.opens(FILE, named(&video, "‹ Volver")).await, home);

    // The one it has already.
    let here = named(&music, "M4A")["callback_data"].as_str().unwrap();
    let note = pc.notes_of(FILE, here).await;
    assert_eq!(note, "Ese es el que ya tienes aquí.");
    pc.quiet().await;
    assert_eq!(pc.said().len(), said, "it writes nothing");
    assert_eq!(app.jobs.list().len(), 1);
    close(app).await;
}

/// Of the recorded video, that has them from 144p to 1080p.
#[tokio::test(flavor = "multi_thread")]
async fn the_qualities_are_the_ones_there_are() {
    let pc = Pc::new();
    let app = pc.linked_for("mp4-720", |_| {}).await;
    pc.ana_says(&page("success"));
    pc.gets(1).await;
    pc.has_no_orders().await;
    let home = pc.under(0);
    let probes = || {
        let all = std::fs::read_to_string(pc.root.join("bin").join("yt-dlp.argv")).unwrap();
        all.lines().filter(|argv| argv.contains("\"-J\"")).count()
    };
    let asked = probes();
    let video = pc.opens(FILE, named(&home, "Video")).await;
    // The rest are too large for a bot.
    let expected = [
        vec!["480p · 36\u{a0}MB", "360p · 26\u{a0}MB"],
        vec!["‹ Volver"],
    ];
    assert_eq!(texts(&video), expected);
    let heard = pc.server.asked_for("answerCallbackQuery");
    assert_eq!(heard[0].what["text"], "Buscando las calidades…");

    // With the data of an app they fit. The site is not asked again.
    app.telegram.set_api("7654321", API_HASH).await.unwrap();
    let video = pc.opens(FILE, named(&home, "Video")).await;
    let expected = [
        vec!["1080p · 82\u{a0}MB", "720p · 85\u{a0}MB"],
        vec!["480p · 36\u{a0}MB", "360p · 26\u{a0}MB"],
        vec!["‹ Volver"],
    ];
    assert_eq!(texts(&video), expected);
    assert_eq!(probes(), asked + 1);
    // It was downloaded with the preset of 720p.
    let here = named(&video, "720p")["callback_data"].as_str().unwrap();
    assert!(here.ends_with(":here"), "{here}");
    close(app).await;
}

/// The ones of the person's, that is. Those of ymd are the qualities.
#[tokio::test(flavor = "multi_thread")]
async fn the_presets_of_video_come_after_the_qualities() {
    let pc = Pc::new();
    let own = |settings: &mut Settings| {
        for (id, name, max_height, container) in [
            ("custom-1", "Para la tele", Some(720), VideoContainer::Webm),
            ("custom-2", "Todo", None, VideoContainer::Mkv),
        ] {
            let mut own = settings.presets[0].clone();
            (own.id, own.name, own.builtin) = (id.into(), name.into(), false);
            (own.video.max_height, own.video.container) = (max_height, container);
            settings.presets.push(own);
        }
    };
    let app = pc.linked_with(own).await;
    pc.ana_says(&page("success/one"));
    pc.gets(1).await;
    pc.has_no_orders().await;
    let home = pc.under(0);
    let video = pc.opens(FILE, named(&home, "Video")).await;
    // In MP4 the one of 720p is too large for a bot, but not in all the formats. The other one is
    // too large in all of them.
    let expected = [
        vec!["480p · 36\u{a0}MB", "360p · 26\u{a0}MB"],
        vec!["Para la tele"],
        vec!["‹ Volver"],
    ];
    assert_eq!(texts(&video), expected);

    assert_eq!(pc.opens(FILE, named(&video, "Para la tele")).await, home);
    let name = "Fake Video (Para la tele, 720p).webm";
    assert_eq!(pc.gets(2).await[1].1, name);
    pc.has_no_orders().await;
    let asked = pc.downloads().pop().unwrap();
    let format = asked.iter().position(|arg| arg == "-f").unwrap();
    assert_eq!(asked[format + 1], "bv*[height<=720]+ba/b[height<=720]");

    // It can be the usual one.
    pc.opens(901, named(&pc.under(1), "Pedir")).await;
    let note = pc.server.asked_for("answerCallbackQuery").pop().unwrap();
    let expected = "Listo: lo que pidas llegará en Para la tele.";
    assert_eq!(note.what["text"], expected);
    pc.ana_says(&page("success/two"));
    assert_eq!(pc.gets(3).await[2].1, "Fake Video.webm");
    assert_eq!(texts(&pc.under(2)), HOME);
    pc.has_no_orders().await;

    // With the data of an app, all of them fit.
    app.telegram.set_api("7654321", API_HASH).await.unwrap();
    let video = pc.opens(FILE, named(&home, "Video")).await;
    let own = texts(&video)[2].clone();
    assert_eq!(own, ["Para la tele", "Todo"]);
    close(app).await;
}

/// The button was answered already, so it says it in the chat.
#[tokio::test(flavor = "multi_thread")]
async fn a_site_that_does_not_answer_is_told() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("success"));
    pc.gets(1).await;
    pc.has_no_orders().await;
    // What it says when it is asked again.
    let ytdlp = pc.root.join("bin").join(exe_name("yt-dlp"));
    let away = ytdlp.with_extension("away");
    std::fs::rename(&ytdlp, &away).unwrap();
    let video = named(&pc.under(0), "Video").clone();
    let data = video["callback_data"].as_str().unwrap();
    assert_eq!(pc.notes_of(FILE, data).await, "Buscando las calidades…");
    let (text, _) = pc.hears("Fallido").await;
    assert_eq!(text, "Fake Video\nFallido\nFalta una herramienta necesaria");
    assert!(pc.server.asked_for("editMessageReplyMarkup").is_empty());

    // The button is still there, and it can be asked again.
    std::fs::rename(&away, &ytdlp).unwrap();
    let menu = pc.opens(FILE, &video).await;
    assert_eq!(texts(&menu)[0][0], "480p · 36\u{a0}MB");
    close(app).await;
}

/// Each one is a file with its name, also with the archive of yt-dlp, which knows the video and not
/// its format.
#[tokio::test(flavor = "multi_thread")]
async fn another_format_is_another_file() {
    let pc = Pc::new();
    let more = |settings: &mut Settings| {
        settings.use_download_archive = true;
        for (id, name, quality) in [("custom-1", "Ligera", "128K"), ("custom-2", "Otra", "128K")] {
            let mut own = settings.presets[3].clone();
            (own.id, own.name, own.builtin) = (id.into(), name.into(), false);
            own.audio.quality = quality.into();
            settings.presets.push(own);
        }
        // It would have the name of the copy of that height.
        let mut own = settings.presets[0].clone();
        (own.id, own.name, own.builtin) = ("custom-3".into(), "!".into(), false);
        own.video.max_height = Some(480);
        settings.presets.push(own);
    };
    let app = pc.linked_with(more).await;
    // The recorded video is what the probe says there is at any link.
    let link = page("success/YE7VzlLtp-4");
    pc.ana_says(&link);
    pc.gets(1).await;
    let home = pc.under(0);
    let mut expected = vec!["Fake Video.m4a"];
    for (kind, choice, name) in [
        ("Música", "MP3 320 kbps", "Fake Video (MP3 320k).mp3"),
        ("Música", "Ligera", "Fake Video (Ligera, MP3 128k).mp3"),
        ("Música", "Otra", "Fake Video (Otra, MP3 128k).mp3"),
        ("Video", "480p", "Fake Video (480p).mp4"),
        ("Video", "360p", "Fake Video (360p).mp4"),
        ("Video", "!", "Fake Video (video 480p).mp4"),
    ] {
        let menu = pc.opens(FILE, named(&home, kind)).await;
        // It goes back by itself.
        assert_eq!(pc.opens(FILE, named(&menu, choice)).await, home);
        expected.push(name);
        let arrived = pc.gets(expected.len()).await;
        assert_eq!(arrived.last().unwrap().1, name);
        pc.has_no_orders().await;
    }
    let mut names: Vec<_> = catalog(&app)
        .iter()
        .map(|i| {
            let name = Path::new(&i.filepath).file_name().unwrap();
            name.to_string_lossy().into_owned()
        })
        .collect();
    names.reverse();
    assert_eq!(names, expected);
    // The link again: the archive has it, and what goes is the one in the usual format.
    pc.ana_says(&link);
    let arrived = pc.gets(expected.len() + 1).await;
    assert_eq!(arrived.last().unwrap().1, expected[0]);
    pc.has_no_orders().await;
    let archived = |argv: &Vec<String>| argv.iter().any(|arg| arg == "--download-archive");
    let archived: Vec<_> = pc.downloads().iter().map(archived).collect();
    // The first time there is none yet.
    let last = archived.len() - 1;
    let expected: Vec<_> = (0..=expected.len()).map(|n| n == last).collect();
    assert_eq!(archived, expected);
    close(app).await;
}

/// The archive knows the video, but there is no file of it in the format that is asked for.
#[tokio::test(flavor = "multi_thread")]
async fn a_skipped_video_comes_in_the_format_that_was_asked_for() {
    let pc = Pc::new();
    let archive = |s: &mut Settings| s.use_download_archive = true;
    let app = pc.linked_with(archive).await;
    let link = page("success/YE7VzlLtp-4");
    pc.ana_says(&link);
    pc.gets(1).await;
    pc.has_no_orders().await;
    close(app).await;
    pc.rewrite_notes(|notes| notes["chat"]["preset"] = "mp3-320".into());
    let app = pc.open(archive).await;
    pc.ana_says(&link);
    let arrived = pc.gets(2).await;
    assert_eq!(arrived.last().unwrap().1, "Fake Video (MP3 320k).mp3");
    pc.has_no_orders().await;
    // It is the usual format: there is nothing to change.
    assert_eq!(texts(&pc.under(1)), HOME);
    let skips = |argv: &Vec<String>| argv.iter().any(|arg| arg == "--download-archive");
    let skips: Vec<_> = pc.downloads().iter().map(skips).collect();
    assert_eq!(skips, [false, true, false]);
    // Once it is there, it goes as it is.
    pc.ana_says(&link);
    let arrived = pc.gets(3).await;
    assert_eq!(arrived.last().unwrap().1, "Fake Video (MP3 320k).mp3");
    pc.has_no_orders().await;
    assert_eq!(catalog(&app).len(), 2);
    close(app).await;
}

/// What the PC has already in that format only has to be sent.
#[tokio::test(flavor = "multi_thread")]
async fn the_same_format_is_not_downloaded_twice() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("success"));
    pc.gets(1).await;
    let song = pc.under(0);
    let music = pc.opens(FILE, named(&song, "Música")).await;
    pc.opens(FILE, named(&music, "MP3")).await;
    pc.gets(2).await;
    pc.has_no_orders().await;

    // The first one, asked for from the second, and the second one again.
    let other = pc.opens(901, named(&pc.under(1), "Música")).await;
    pc.opens(901, named(&other, "M4A")).await;
    assert_eq!(pc.gets(3).await[2].1, "Fake Video.m4a");
    pc.has_no_orders().await;
    pc.opens(FILE, named(&music, "MP3")).await;
    assert_eq!(pc.gets(4).await[3].1, "Fake Video (MP3 320k).mp3");
    pc.has_no_orders().await;
    assert_eq!((pc.downloads().len(), catalog(&app).len()), (2, 2));

    // Unless its file is gone.
    std::fs::remove_file(&catalog(&app)[0].filepath).unwrap();
    pc.opens(FILE, named(&music, "MP3")).await;
    pc.gets(5).await;
    assert_eq!(pc.downloads().len(), 3);
    pc.has_no_orders().await;
    close(app).await;
}

/// A finger is faster than a download.
#[tokio::test(flavor = "multi_thread")]
async fn the_same_button_twice_is_one_request() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("slow/20"));
    pc.gets(1).await;
    pc.has_no_orders().await;
    let music = pc.opens(FILE, named(&pc.under(0), "Música")).await;
    let mp3 = named(&music, "MP3")["callback_data"].as_str().unwrap();
    assert_eq!(pc.notes_of(FILE, mp3).await, Value::Null);
    assert_eq!(pc.notes_of(FILE, mp3).await, "Ya está en camino.");
    pc.gets(2).await;
    pc.has_no_orders().await;
    assert_eq!(app.jobs.list().len(), 2);
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_button_sets_the_usual_format() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("success/one"));
    pc.gets(1).await;
    let home = pc.under(0);
    for (kind, choice, name) in [
        ("Música", "MP3", "MP3 320 kbps"),
        ("Video", "480p", "MP4 480p"),
    ] {
        let menu = pc.opens(FILE, named(&home, kind)).await;
        pc.opens(FILE, named(&menu, choice)).await;
        let files = pc.files().len();
        pc.gets(files + 1).await;
        pc.has_no_orders().await;
        let asked = pc.under(files);
        assert_eq!(
            texts(&asked),
            [
                vec!["Video", "Música"],
                vec!["Otros formatos"],
                vec!["Pedir siempre así"]
            ]
        );
        // It is of no use any more.
        let left = pc.opens(901, named(&asked, "Pedir")).await;
        assert_eq!(texts(&left), HOME);
        let note = pc.server.asked_for("answerCallbackQuery").pop().unwrap();
        let expected = format!("Listo: lo que pidas llegará en {name}.");
        assert_eq!(note.what["text"], expected);
    }
    pc.quiet().await;
    // It is only for the chat, and what comes in the usual format has no button for it.
    assert_eq!(app.core.settings().default_preset_id, "best");
    close(app).await;
    let app = pc.open(|_| {}).await;
    pc.ana_says(&page("success/two"));
    let arrived = pc.gets(4).await;
    assert_eq!(arrived[3].1, "Fake Video [two] (480p).mp4");
    assert_eq!(texts(&pc.under(3)), HOME);
    pc.has_no_orders().await;
    close(app).await;
}

/// The person can delete the preset they chose.
#[tokio::test(flavor = "multi_thread")]
async fn a_usual_format_that_is_gone_is_the_first_one() {
    let pc = Pc::new();
    let app = pc.linked_for("custom-1", |_| {}).await;
    pc.ana_says(&page("success"));
    assert_eq!(pc.gets(1).await[0].1, "Fake Video.m4a");
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_buttons_outlive_ymd() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("success"));
    pc.gets(1).await;
    pc.has_no_orders().await;
    let home = pc.under(0);
    close(app).await;

    let app = pc.open(|_| {}).await;
    let music = pc.opens(FILE, named(&home, "Música")).await;
    pc.opens(FILE, named(&music, "MP3")).await;
    assert_eq!(pc.gets(2).await[1].1, "Fake Video (MP3 320k).mp3");
    pc.has_no_orders().await;

    // Without its entry of the catalog there is no link to ask with.
    let again = "Mándame el enlace otra vez.";
    let first = catalog(&app).pop().unwrap();
    app.core.history.delete(first.id).unwrap();
    let number = named(&home, "Música")["callback_data"].as_str().unwrap();
    let number = number.split(':').nth(1).unwrap();
    for what in [
        "home",
        "video",
        "music",
        "as:m4a",
        "more",
        "voiceless",
        "text",
        "translate",
    ] {
        let note = pc.notes_of(FILE, &format!("file:{number}:{what}")).await;
        assert_eq!(note, again, "{what}");
    }
    // One of long ago, or of the last time there was a bot.
    assert_eq!(pc.notes_of(FILE, "file:1700000000000:video").await, again);
    assert_eq!(app.jobs.list().len(), 1);

    app.telegram.off().await.unwrap();
    link(&pc, &app).await;
    let other = named(&pc.under(1), "Música")["callback_data"].clone();
    let note = pc.notes_of(FILE, other.as_str().unwrap()).await;
    assert_eq!(note, again, "it forgot them all");
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_made_up_button_does_nothing() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("success"));
    pc.gets(1).await;
    pc.has_no_orders().await;
    let number = pc.notes()["chat"]["files"][0]["number"].clone();
    let gone = JobId::new_v4();
    pc.quiet().await;
    let before = pc.notes()["chat"]["files"].clone();
    for data in [
        format!("cancel:{gone}"),
        format!("smaller:{gone}:480"),
        "remove:everything".to_owned(),
        // What there was before.
        "format:best".to_owned(),
        // It has no number yet.
        "file:99999999999999:music".to_owned(),
        format!("file:{number}:remove"),
        format!("file:{number}:always"),
        format!("file:{number}:as:best"),
        format!("file:{number}:as:fit-481"),
        format!("file:{number}:as:other-m4a"),
        format!("file:{number}:as:../../x"),
    ] {
        assert_eq!(pc.notes_of(FILE, &data).await, "Eso ya terminó.", "{data}");
    }
    pc.quiet().await;
    assert_eq!(app.jobs.list().len(), 1);
    assert!(pc.server.asked_for("editMessageReplyMarkup").is_empty());
    assert_eq!(pc.notes()["chat"]["files"], before);
    assert_eq!(pc.notes()["chat"]["preset"], Value::Null);
    close(app).await;
}

/// The catalog does not say which section it is, so it could not be asked for again.
#[tokio::test(flavor = "multi_thread")]
async fn a_section_has_no_other_formats() {
    let pc = Pc::new();
    let app = pc.linked().await;
    let request = json!({
        "url": page("success"), "presetId": "m4a", "clip": { "start": 1.0, "end": 9.0 },
    });
    let request = serde_json::from_value(request).unwrap();
    TelegramEnv::download(&*app.core, request).await.unwrap();
    eventually("it is saved", || !catalog(&app).is_empty()).await;
    app.telegram.send(catalog(&app)[0].id).await.unwrap();
    pc.gets(1).await;
    let sent = pc.server.asked_for("sendAudio");
    assert_eq!(sent[0].what["reply_markup"], Value::Null);
    close(app).await;
}

// ───────────────────────────── Canceling ─────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn a_download_can_be_canceled() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("hang"));
    let (_, buttons) = pc.hears("Fake Video").await;
    pc.ana_presses(&buttons[0]);
    let (text, buttons) = pc.hears("Anulado").await;
    assert_eq!(text, "Fake Video\nN.º 000001 · Anulado");
    assert!(buttons.is_empty());
    assert_eq!(app.jobs.list()[0].stage, JobStage::Canceled);
    pc.has_no_orders().await;
    // The button stops turning.
    let heard = pc.server.asked_for("answerCallbackQuery");
    assert_eq!((heard.len(), &heard[0].what["text"]), (1, &Value::Null));
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_on_its_way_can_be_canceled() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.server.next("sendAudio", Reply::Freeze(0));
    pc.ana_says(&page("success"));
    let (_, buttons) = pc.hears("· Enviando").await;
    pc.ana_presses(&buttons[0]);
    let (text, _) = pc.hears("Envío anulado").await;
    assert!(text.ends_with("El archivo está en tu PC."), "{text}");
    assert!(Path::new(&catalog(&app)[0].filepath).exists());
    pc.has_no_orders().await;
    assert!(pc.files().is_empty());
    close(app).await;
}

/// From the window, like any other.
#[tokio::test(flavor = "multi_thread")]
async fn the_window_can_pause_and_cancel_it() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("hang"));
    pc.hears("Fake Video").await;
    pc.hangs().await;
    let id = app.jobs.list()[0].id;
    app.jobs.pause(&[id]);
    pc.hears("En pausa").await;
    app.jobs.cancel(&id).await.unwrap();
    pc.hears("Anulado").await;
    close(app).await;
}

// ───────────────────────────── What does not fit ─────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn a_video_that_does_not_fit_is_offered_smaller() {
    let pc = Pc::new();
    let app = pc.linked_for("mp4-1080", |_| {}).await;
    pc.ana_says(&page("sized/50000001"));
    let (text, buttons) = pc.hears("Pesa").await;
    assert_eq!(
        text,
        "Fake Video\nPesa 51\u{a0}MB y un bot puede enviar hasta 50\u{a0}MB. Se quedó en tu PC, \
         con el N.º 000001."
    );
    // Of the recorded video: 26,3 MB of video and 9,7 of audio.
    assert_eq!(buttons[0]["text"], "Enviarlo en 480p, unos 36\u{a0}MB");
    assert!(pc.files().is_empty());

    pc.ana_presses(&buttons[0]);
    let arrived = pc.gets(1).await;
    assert_eq!(
        arrived,
        [("sendVideo".into(), "Fake Video (480p).mp4".into())]
    );
    pc.has_no_orders().await;
    // The button is of no use any more.
    let unbuttoned = pc.server.asked_for("editMessageReplyMarkup");
    assert_eq!(unbuttoned.len(), 1);
    // Both are there, and the first one is as it was.
    let mut sizes: Vec<_> = catalog(&app)
        .iter()
        .map(|i| std::fs::metadata(&i.filepath).unwrap().len())
        .collect();
    sizes.sort_unstable();
    assert_eq!((sizes.len(), sizes[1]), (2, 50_000_001));
    let copy = catalog(&app)
        .into_iter()
        .find(|i| i.seq == Some(2))
        .unwrap();
    assert_eq!(copy.preset_name, "MP4 480p");
    close(app).await;
}

/// With the data of an app there is another way, and no need of a smaller one.
#[tokio::test(flavor = "multi_thread")]
async fn with_the_api_it_arrives_as_it_is() {
    let pc = Pc::new();
    let app = pc.linked_for("mp4-1080", |_| {}).await;
    app.telegram.set_api("7654321", API_HASH).await.unwrap();
    pc.ana_says(&page("sized/50000001"));
    eventually("it arrives", || !pc.straight.messages().is_empty()).await;
    let names = pc.straight.names();
    assert_eq!(names, ["Fake Video.mp4"]);
    // This way they have their buttons too.
    assert!(pc.straight.messages()[0].reply_markup.is_some());
    pc.has_no_orders().await;
    assert!(pc.files().is_empty());
    assert!(pc.said().iter().all(|(text, _)| !text.contains("Pesa")));
    close(app).await;
}

/// Until Telegram does not take them any more.
#[tokio::test(flavor = "multi_thread")]
async fn if_the_api_stops_working_it_is_offered_smaller() {
    let pc = Pc::new();
    let app = pc.linked_for("mp4-1080", |_| {}).await;
    app.telegram.set_api("7654321", API_HASH).await.unwrap();
    pc.straight.refuse_data(true);
    pc.ana_says(&page("sized/50000001"));
    let (text, buttons) = pc.hears("Pesa").await;
    assert!(
        text.contains("un bot puede enviar hasta 50\u{a0}MB"),
        "{text}"
    );
    pc.ana_presses(&buttons[0]);
    pc.gets(1).await;
    pc.has_no_orders().await;
    close(app).await;
}

/// The person sees the button before ymd knows that it is there. When the answer is lost, long before.
#[tokio::test(flavor = "multi_thread")]
async fn the_smaller_copy_can_be_asked_for_at_once() {
    let pc = Pc::new();
    let app = pc.linked_for("best", |_| {}).await;
    pc.server.answers_after(Duration::from_millis(300));
    pc.ana_says(&page("sized/50000001"));
    let (_, buttons) = pc.hears("Pesa").await;
    pc.ana_presses(&buttons[0]);
    assert_eq!(pc.gets(1).await[0].1, "Fake Video (480p).mp4");
    pc.has_no_orders().await;
    assert_eq!(app.jobs.list().len(), 2);
    close(app).await;
}

/// The archive has the video, and the copy is of that one.
#[tokio::test(flavor = "multi_thread")]
async fn the_archive_does_not_stop_a_smaller_copy() {
    let pc = Pc::new();
    let archive = |s: &mut Settings| s.use_download_archive = true;
    let app = pc.linked_for("best", archive).await;
    pc.ana_says(&page("sized/50000001"));
    let (_, buttons) = pc.hears("Pesa").await;
    pc.ana_presses(&buttons[0]);
    assert_eq!(pc.gets(1).await[0].1, "Fake Video (480p).mp4");
    close(app).await;
}

// ───────────────────────────── Cuts ─────────────────────────────

/// P7: it does not give up as when it is sent from the window, where somebody can ask again.
#[tokio::test(flavor = "multi_thread")]
async fn it_waits_for_as_long_as_it_takes() {
    let pc = Pc::new();
    let app = pc.linked().await;
    for _ in 0..pc.pace.tries + 3 {
        pc.server.next("sendAudio", Reply::HangUp(0));
    }
    // Large enough for it not to be all on its way when it is cut.
    pc.ana_says(&page("sized/20000000"));
    pc.gets(1).await;
    pc.has_no_orders().await;
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cut_is_told_and_forgotten() {
    let pc = Pc::new();
    let app = pc.linked().await;
    for _ in 0..4 {
        pc.server.next("getUpdates", Reply::Silence);
    }
    pc.ana_says("hola");
    eventually("it tells", || {
        app.telegram.status().chat_trouble == Some(ErrorCode::TelegramUnreachable)
    })
    .await;
    eventually("it is back", || {
        app.telegram.status().chat_trouble.is_none()
    })
    .await;
    pc.ana_says(&page("success"));
    pc.gets(1).await;
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn another_program_with_the_bot_stops_it() {
    let pc = Pc::new();
    let app = pc.linked().await;
    for _ in 0..2 {
        pc.server.next("getUpdates", Reply::Error(409, "Conflict"));
    }
    pc.ana_says("hola");
    let trouble = || app.telegram.status().chat_trouble;
    eventually("it tells", || trouble() == Some(ErrorCode::TelegramBusy)).await;
    let asked = pc.server.asked_for("getUpdates").len();
    pc.ana_says(&page("success"));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(pc.server.asked_for("getUpdates").len(), asked, "it let go");
    // Until it is asked to go on.
    assert_eq!(app.telegram.listen().await.unwrap().chat_trouble, None);
    pc.gets(1).await;
    // Twice is the same as once.
    app.telegram.listen().await.unwrap();
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_that_stops_working_is_told() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.server
        .next("getUpdates", Reply::Error(401, "Unauthorized"));
    pc.ana_says("hola");
    eventually("it tells", || {
        app.telegram.status().chat_trouble == Some(ErrorCode::TelegramKey)
    })
    .await;
    // The person decides what to do with it.
    assert_eq!(app.telegram.status().stage, TelegramStage::On);
    close(app).await;
}

/// Anybody can write to a bot, and what they write counts for the size of an answer.
#[tokio::test(flavor = "multi_thread")]
async fn long_messages_of_others_do_not_get_in_the_way() {
    let pc = Pc::new();
    let app = pc.linked().await;
    // The most that a message takes in an answer of Telegram, more or less.
    let long = "x".repeat(250 * 1024);
    let from = json!({ "id": 78, "is_bot": false, "first_name": "Eva" });
    for _ in 0..12 {
        pc.server.message(json!({
            "message_id": 1, "text": long, "from": from,
            "chat": { "id": 78, "type": "private" },
        }));
    }
    pc.ana_says(&page("success"));
    pc.gets(1).await;
    assert_eq!(app.telegram.status().chat_trouble, None);
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_never_asks_without_a_pause() {
    for asked in [0, u64::MAX] {
        let pc = Pc::new();
        let app = pc.linked().await;
        for _ in 0..100 {
            pc.server.next("sendMessage", Reply::Later(asked));
        }
        let before = pc.server.asked_for("sendMessage").len();
        pc.ana_says("hola");
        tokio::time::sleep(Duration::from_millis(500)).await;
        let tries = pc.server.asked_for("sendMessage").len() - before;
        assert_eq!(tries, 1, "after being told to wait {asked} s");
        close(app).await;
    }
}

/// P6: every so often, however many changes there are, and never while Telegram asks to wait.
#[tokio::test(flavor = "multi_thread")]
async fn the_message_does_not_change_all_the_time() {
    let mut pc = Pc::new();
    pc.pace.edit = Duration::from_millis(400);
    let app = pc.linked().await;
    // Forty steps of 50 ms: 2 s at least.
    let started = Instant::now();
    pc.ana_says(&page("slow/50"));
    pc.gets(1).await;
    let took = started.elapsed().as_millis() / 400;
    pc.has_no_orders().await;
    let edits = pc.server.asked_for("editMessageText").len();
    assert!(edits >= 2, "it says how it goes: {edits}");
    assert!(edits as u128 <= took + 2, "{edits} in {took} times");
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_waits_when_telegram_asks_to() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.server.next("editMessageText", Reply::Later(1));
    pc.ana_says(&page("slow/40"));
    eventually("the first change", || {
        pc.server.asked_for("editMessageText").len() == 1
    })
    .await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(pc.server.asked_for("editMessageText").len(), 1);
    pc.gets(1).await;
    pc.has_no_orders().await;
    close(app).await;
}

// ───────────────────────────── Closing ymd, and turning it off ─────────────────────────────

/// F11: Telegram keeps what is written while the PC is off.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_asked_for_meanwhile_is_done_once() {
    let pc = Pc::new();
    let app = pc.linked().await;
    close(app).await;
    pc.ana_says(&page("success/one"));
    pc.ana_says(&page("success/two"));
    let app = pc.open(|_| {}).await;
    pc.gets(2).await;
    pc.has_no_orders().await;
    close(app).await;

    let dressed = pc.server.asked_for("setMyDescription").len();
    let app = pc.open(|_| {}).await;
    eventually("it listens", || {
        let asked = pc.server.asked_for("getUpdates");
        asked.last().is_some_and(|a| a.what["timeout"] != 0)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(pc.files().len(), 2, "none is repeated");
    assert_eq!(pc.server.asked_for("setMyDescription").len(), dressed);
    close(app).await;
}

/// ymd closed after the first link of a message was in the queue, and before the message was done.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_attended_to_by_halves_is_finished() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("hang"));
    pc.hears("Fake Video").await;
    pc.hangs().await;
    close(app).await;
    // As if the number of the next one had not been written down.
    let asked = pc.notes()["chat"]["orders"][0]["asked"].clone();
    pc.rewrite_notes(|notes| {
        notes["chat"]["next"] = json!(notes["chat"]["next"].as_i64().unwrap() - 1);
    });
    pc.server.message(json!({
        "message_id": asked, "text": format!("{} {}", page("hang"), page("success/two")),
        "from": { "id": ANA, "is_bot": false, "first_name": "Ana" },
        "chat": { "id": ANA, "type": "private" },
    }));
    let app = pc.open(|_| {}).await;
    pc.gets(1).await;
    assert_eq!(app.jobs.list().len(), 2);
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_left_half_way_goes_on() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("hang-once"));
    pc.knows_its_message().await;
    pc.hangs().await;
    close(app).await;
    let app = pc.open(|_| {}).await;
    assert_eq!(pc.gets(1).await[0].1, "Fake Video.m4a");
    pc.has_no_orders().await;
    // It is the same download, and the same message.
    assert_eq!(app.jobs.list()[0].seq, 1);
    assert_eq!(
        pc.server.asked_for("deleteMessage")[0].what["message_id"],
        2
    );
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_left_half_way_goes_again() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.server.next("sendAudio", Reply::Freeze(0));
    pc.ana_says(&page("success"));
    // Before that, it is the next one that does not end.
    eventually("it is on its way", || {
        !pc.server.asked_for("sendAudio").is_empty()
    })
    .await;
    close(app).await;
    assert!(pc.files().is_empty());
    let app = pc.open(|_| {}).await;
    pc.gets(1).await;
    pc.has_no_orders().await;
    assert_eq!(pc.downloads().len(), 1, "it was downloaded already");
    assert!(!pc.said().iter().any(|(text, _)| text.contains("anulado")));
    close(app).await;
}

/// Its message is still there, and the file must not arrive twice.
#[tokio::test(flavor = "multi_thread")]
async fn what_arrived_is_not_sent_again() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.server.next("deleteMessage", Reply::Freeze(0));
    pc.ana_says(&page("success"));
    eventually("the message is going", || {
        !pc.server.asked_for("deleteMessage").is_empty()
    })
    .await;
    close(app).await;
    let app = pc.open(|_| {}).await;
    pc.has_no_orders().await;
    assert_eq!(pc.server.asked_for("deleteMessage").len(), 2);
    assert_eq!(pc.files().len(), 1);
    close(app).await;
}

/// The person discarded it in the window, or its row is gone.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_lost_is_told() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("hang"));
    pc.hears("Fake Video").await;
    pc.hangs().await;
    let id = app.jobs.list()[0].id;
    app.shutdown().await;
    app.core.history.pending_delete(&id).unwrap();
    close(app).await;
    let app = pc.open(|_| {}).await;
    pc.hears("Se quedó a medias").await;
    pc.has_no_orders().await;
    close(app).await;
}

/// S12: at once, and what is in the queue goes on as any other download.
#[tokio::test(flavor = "multi_thread")]
async fn turning_it_off_cuts_the_chat() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.ana_says(&page("slow/60"));
    pc.hears("Descargando").await;
    app.telegram.off().await.unwrap();
    // What had already left gets there.
    eventually("nothing is open", || pc.server.connections() == 0).await;
    let asked = pc.server.asked().len();
    assert_ne!(app.jobs.list()[0].stage, JobStage::Done);
    pc.ana_says(&page("success"));
    eventually("the download ends", || {
        app.jobs.list()[0].stage == JobStage::Done
    })
    .await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(pc.server.asked().len(), asked, "not a word more");
    assert_eq!((app.jobs.list().len(), catalog(&app).len()), (1, 1));
    assert!(pc.files().is_empty());
    assert!(!pc.root.join("data/auth/telegram.json").exists());
    close(app).await;
}

/// What was being written down must not come back once it is off.
#[tokio::test(flavor = "multi_thread")]
async fn turning_it_off_forgets_everything() {
    let pc = Pc::new();
    let file = pc.root.join("data/auth/telegram.json");
    let app = pc.open(|_| {}).await;
    for after in 0..12 {
        link(&pc, &app).await;
        for _ in 0..30 {
            pc.server.person_presses(ANA, 2, "file:7:home");
        }
        tokio::time::sleep(Duration::from_millis(15 + after * 3)).await;
        app.telegram.off().await.unwrap();
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(!file.exists(), "it came back, the time {after}");
    }
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn when_it_cannot_be_turned_off_it_goes_on() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.keys.1.store(true, Ordering::SeqCst);
    assert!(app.telegram.off().await.is_err());
    pc.ana_says(&page("success"));
    pc.gets(1).await;
    close(app).await;
}

/// S1, with nothing linked.
#[tokio::test(flavor = "multi_thread")]
async fn without_an_account_it_listens_to_nobody() {
    let pc = Pc::new();
    let app = pc.open(|_| {}).await;
    app.telegram.wake().await;
    assert!(app.telegram.listen().await.is_err());
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(pc.server.asked().is_empty());
    close(app).await;
}

// ───────────────────────────── What is made from a file ─────────────────────────────

/// What the site heard in the video.
const SPEECH: &str = r#"{"events": [{"tStartMs": 1000, "dDurationMs": 4000, "segs": [
    {"utf8": "Hola"}, {"utf8": " a", "tOffsetMs": 300}, {"utf8": " todos.", "tOffsetMs": 500}]}]}"#;

/// What the Separator does when all goes well.
const SEPARATES: &str = r#"{"type":"ready","protocol":1,"total":100}
{"type":"progress","done":50,"total":100}
tracks
{"type":"done"}"#;

/// A file that is in the catalog and in the chat.
struct Shared {
    item: i64,
    path: PathBuf,
    home: Vec<Vec<Value>>,
}

impl Pc {
    /// Installs an add-on: with the files that the real one has, and the fake as its programs.
    fn install(&self, id: DepId) {
        let bin = self.root.join("bin");
        let programs: &[&str] = match id {
            DepId::Separator => {
                let model = separator::fast_model();
                let file = std::fs::File::create(bin.join(&*model.name)).unwrap();
                file.set_len(model.bytes).unwrap();
                &[separator::EXE, separator::GPU_EXE]
            }
            DepId::Translator => {
                for pair in ["en-es", "es-en"] {
                    let model = translator::models_dir(&bin).join(pair);
                    std::fs::create_dir_all(&model).unwrap();
                    std::fs::write(model.join("model.bin"), "").unwrap();
                }
                &[translator::EXE]
            }
            _ => panic!("{id:?} is not one that these tests use"),
        };
        for program in programs {
            std::fs::copy(FAKE, bin.join(exe_name(program))).unwrap();
        }
        let entry = manifest::Entry {
            verified: true,
            ..manifest::Entry::default()
        };
        let installed = |all: &mut manifest::Manifest| {
            all.deps.insert(manifest::key(id).into(), entry);
        };
        manifest::update(&bin, installed).unwrap();
    }

    /// Saves a file of `seconds` and sends it from the window. `script` is what the programs do
    /// with it, and its site has what it says in `language`.
    async fn shares(&self, app: &App, name: &str, language: Option<&str>, script: &str) -> Shared {
        self.shares_long(app, name, 100, language, script).await
    }

    async fn shares_long(
        &self,
        app: &App,
        name: &str,
        seconds: u32,
        language: Option<&str>,
        script: &str,
    ) -> Shared {
        let site = self.root.join("site");
        std::fs::create_dir_all(&site).unwrap();
        let speech = site.join("speech.json3");
        if !speech.exists() {
            std::fs::write(&speech, SPEECH).unwrap();
        }
        let page = site.join(format!("{}.json", JobId::new_v4()));
        let url = format!("fake://json/{}", page.to_string_lossy());
        let mut info = json!({
            "_type": "video", "id": "vid", "duration": seconds, "webpage_url": url,
            "language": language, "automatic_captions": {},
        });
        if let Some(language) = language {
            let from = format!("copy:{}", speech.to_string_lossy());
            let track = json!([{ "ext": "json3", "url": from }]);
            info["automatic_captions"][format!("{language}-orig")] = track;
        }
        std::fs::write(page, info.to_string()).unwrap();

        let is_video = name.ends_with(".mp4");
        let (folder, kind) = match is_video {
            true => ("Videos", "video"),
            false => ("Music", "audio"),
        };
        let path = self.root.join(folder).join(name);
        std::fs::write(&path, format!("{seconds} s\n{script}")).unwrap();
        let job: Job = serde_json::from_value(json!({
            "id": JobId::new_v4(), "seq": 1, "url": url, "title": "Una canción",
            "thumbnail": null, "presetId": "best", "kind": kind, "stage": JobStage::Done,
            "progress": 1.0, "downloadedBytes": null, "totalBytes": null, "speed": null,
            "eta": null, "outputDir": self.root, "filepath": path, "error": null,
            "playlistIndex": null, "playlistCount": null, "createdAt": "2026-12-29T10:00:00Z",
            "finishedAt": null,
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
        let preset = &app.core.settings().presets[0];
        app.core.history.record(&job, preset, &file).unwrap();
        let item = catalog(app)[0].id;
        let before = self.files().len();
        app.telegram.send(item).await.unwrap();
        self.gets(before + 1).await;
        eventually("it leaves the list", || app.telegram.sends().is_empty()).await;
        let home = self.under(before);
        Shared { item, path, home }
    }

    /// Opens what else there is of a file, and presses the button that begins with `text`.
    async fn asks_for(&self, file: &Shared, text: &str) {
        let more = self.opens(FILE, named(&file.home, "Otros formatos")).await;
        // It goes back by itself.
        assert_eq!(self.opens(FILE, named(&more, text)).await, file.home);
    }

    /// A file that arrived: what it is, and what it says.
    fn arrived(&self, file: usize) -> (String, String) {
        let sent = self.server.asked().into_iter();
        let mut sent = sent.filter(|a| a.whole && a.method.starts_with("send"));
        let files = sent.find_map({
            let mut left = file;
            move |a| {
                let its = a
                    .files
                    .into_iter()
                    .find(|(field, ..)| field != "thumbnail")?;
                let found = (left == 0).then(|| (its.1, String::from_utf8(its.2).unwrap()));
                left = left.saturating_sub(1);
                found
            }
        });
        files.unwrap()
    }

    /// The folder of the only thing that is being made.
    fn workshop(&self) -> PathBuf {
        let tmp = std::fs::read_dir(self.root.join("data").join("tmp")).unwrap();
        let folders: Vec<_> = tmp.map(|folder| folder.unwrap().path()).collect();
        assert_eq!(folders.len(), 1, "{folders:?}");
        folders[0].clone()
    }

    /// What is under way was seen to, and its folders are gone.
    async fn has_no_errands(&self) {
        eventually("nothing is being made", || {
            self.notes()["chat"]["errands"] == json!([])
        })
        .await;
        let tmp = self.root.join("data").join("tmp");
        eventually("nothing is left behind", || {
            std::fs::read_dir(&tmp).unwrap().next().is_none()
        })
        .await;
    }

    /// The message that said how it went is gone.
    async fn erased(&self, count: usize) {
        let gone = || self.server.asked_for("deleteMessage").len();
        eventually("its message goes", || gone() == count).await;
    }

    /// Lines that a program left in a file of the test.
    fn lines(&self, name: &str) -> Vec<String> {
        let text = std::fs::read_to_string(self.root.join(name)).unwrap_or_default();
        text.lines().map(String::from).collect()
    }

    fn script(&self, what: &str, name: &str) -> String {
        format!("{what} {}", self.root.join(name).to_string_lossy())
    }
}

/// F2. What has no button can't be done here.
#[tokio::test(flavor = "multi_thread")]
async fn only_what_can_be_done_is_offered() {
    let pc = Pc::new();
    let app = pc.linked().await;
    let song = pc.shares(&app, "a.m4a", Some("es"), "").await;
    let video = pc.shares(&app, "b.mp4", Some("es"), "film").await;
    let opens = |file: &Shared| {
        let more = named(&file.home, "Otros formatos").clone();
        let pc = &pc;
        async move { pc.opens(FILE, &more).await }
    };
    let back = vec!["‹ Volver"];
    assert_eq!(texts(&opens(&song).await), [vec!["Letra"], back.clone()]);
    let menu = opens(&video).await;
    assert_eq!(texts(&menu), [vec!["Subtítulos"], back.clone()]);
    assert_eq!(pc.opens(FILE, named(&menu, "‹ Volver")).await, video.home);

    pc.asks_for(&song, "Letra").await;
    let (_, buttons) = pc.hears("Hola a todos.").await;
    assert!(buttons.is_empty(), "there is no Translator: {buttons:?}");
    pc.has_no_errands().await;

    pc.install(DepId::Separator);
    pc.install(DepId::Translator);
    let menu = opens(&song).await;
    assert_eq!(texts(&menu), [vec!["Sin voz", "Letra"], back.clone()]);
    let menu = opens(&video).await;
    assert_eq!(texts(&menu), [vec!["Sin voz", "Subtítulos"], back]);
    let said = pc.said().len();
    pc.asks_for(&song, "Letra").await;
    eventually("it says it again", || pc.said().len() > said).await;
    assert_eq!(pc.said()[said].1[0]["text"], "Traducir");
    pc.has_no_errands().await;
    close(app).await;
}

/// F9. No site has it in another format, so only what is made from it is left.
#[tokio::test(flavor = "multi_thread")]
async fn an_own_file_has_only_other_formats() {
    let pc = Pc::new();
    let app = pc.linked().await;
    let song = pc.shares(&app, "a.m4a", Some("es"), "").await;
    own(&pc.root.join("data/history.sqlite3"), song.item);
    app.telegram.send(song.item).await.unwrap();
    pc.gets(2).await;
    let home = pc.under(1);
    assert_eq!(texts(&home), [["Otros formatos"]]);
    let menu = pc.opens(FILE, named(&home, "Otros formatos")).await;
    assert_eq!(texts(&menu), [["Letra"], ["‹ Volver"]]);
    assert_eq!(pc.opens(FILE, named(&menu, "‹ Volver")).await, home);

    // Those of before it was so, or made up.
    let data = home[0][0]["callback_data"].as_str().unwrap();
    let number = data.split(':').nth(1).unwrap();
    let changes = pc.server.asked_for("editMessageReplyMarkup").len();
    for what in ["video", "music", "as:m4a", "here", "always"] {
        let note = pc.notes_of(FILE, &format!("file:{number}:{what}")).await;
        assert_eq!(note, "Eso ya terminó.", "{what}");
    }
    pc.quiet().await;
    let after = pc.server.asked_for("editMessageReplyMarkup").len();
    assert_eq!(after, changes);
    assert!(app.jobs.list().is_empty());

    // The site has its words, and nobody asks for them.
    assert_eq!(pc.opens(FILE, named(&menu, "Letra")).await, home);
    let (text, _) = pc.hears("Letra · Fallido\nFalta el Transcriptor.").await;
    assert!(text.contains("Instálalo en tu PC"), "{text}");
    let told = std::fs::read_to_string(pc.root.join("bin/yt-dlp.argv"));
    assert_eq!(told.unwrap(), "", "yt-dlp was asked something");
    pc.has_no_errands().await;
    close(app).await;
}

/// S3. An old message can have a button of what is not there any more.
#[tokio::test(flavor = "multi_thread")]
async fn the_chat_installs_nothing() {
    let pc = Pc::new();
    let app = pc.linked().await;
    let song = pc.shares(&app, "a.m4a", Some("es"), "").await;
    let mute = pc.shares(&app, "b.m4a", None, "").await;
    let there = || {
        let bin = std::fs::read_dir(pc.root.join("bin")).unwrap();
        let mut names: Vec<_> = bin.map(|file| file.unwrap().file_name()).collect();
        names.sort();
        names
    };
    let (before, settings) = (there(), app.core.settings());
    let number = |file: &Shared| {
        let data = file.home[0][0]["callback_data"].as_str().unwrap();
        data.split(':').nth(1).unwrap().to_owned()
    };
    for (file, what, says) in [
        (&song, "voiceless", "Sin voz · Fallido\nFalta el Separador."),
        (
            &song,
            "translate",
            "Traducción · Fallido\nFalta el Traductor.",
        ),
        (&mute, "text", "Letra · Fallido\nFalta el Transcriptor."),
    ] {
        let data = format!("file:{}:{what}", number(file));
        assert_eq!(pc.notes_of(FILE, &data).await, Value::Null);
        let (text, buttons) = pc.hears(says).await;
        let how = " Instálalo en tu PC, en Add-ons.";
        assert_eq!(text, format!("Una canción\n{says}{how}"));
        assert!(buttons.is_empty());
        pc.has_no_errands().await;
    }
    assert_eq!(there(), before);
    assert_eq!(app.core.settings(), settings);
    assert_eq!(pc.files().len(), 2);
    close(app).await;
}

/// F7.
#[tokio::test(flavor = "multi_thread")]
async fn a_song_comes_back_without_its_voice() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.install(DepId::Separator);
    let script = format!("{}\n{SEPARATES}", pc.script("argv", "separator"));
    let song = pc.shares(&app, "a.mp3", None, &script).await;
    pc.asks_for(&song, "Sin voz").await;
    let (_, buttons) = pc.hears("Una canción\nSin voz · ").await;
    assert_eq!(buttons[0]["text"], "Cancelar");
    let expected = ("sendAudio".into(), "a (instrumental).mp3".into());
    assert_eq!(pc.gets(2).await[1], expected);
    assert!(song.path.with_file_name("a (instrumental).mp3").is_file());
    pc.erased(1).await;
    pc.has_no_errands().await;

    let video = pc
        .shares(&app, "b.mp4", None, &format!("film\n{script}"))
        .await;
    pc.asks_for(&video, "Sin voz").await;
    let expected = ("sendVideo".into(), "b (karaoke).mp4".into());
    assert_eq!(pc.gets(4).await[3], expected);
    pc.erased(2).await;
    pc.has_no_errands().await;

    // The fast one, always.
    let argv = pc.lines("separator");
    assert_eq!(argv.len(), 2);
    let model = &*separator::fast_model().name;
    assert!(argv.iter().all(|argv| argv.contains(model)), "{argv:?}");
    // Nothing of it is in the catalog, nor under it in the chat, nor on its way in the window.
    assert_eq!(catalog(&app).len(), 2);
    let sent = pc.server.asked_for("sendVideo").pop().unwrap();
    assert_eq!(sent.what["reply_markup"], Value::Null);
    assert!(app.telegram.sends().is_empty());
    close(app).await;
}

/// F8.
#[tokio::test(flavor = "multi_thread")]
async fn the_lyrics_are_a_message() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.install(DepId::Translator);
    let song = pc.shares(&app, "a.m4a", Some("es"), "").await;
    pc.asks_for(&song, "Letra").await;
    let (text, buttons) = pc.hears("Hola").await;
    assert_eq!(text, "Una canción\n\nHola a todos.");
    assert_eq!(buttons[0]["text"], "Traducir");
    pc.erased(1).await;
    pc.has_no_errands().await;
    assert_eq!(pc.files().len(), 1);

    // Too long for a message.
    let long = SPEECH.replace(" todos.", &format!(" todos{}.", " y a todas".repeat(500)));
    std::fs::write(pc.root.join("site/speech.json3"), long).unwrap();
    let song = pc.shares(&app, "b.m4a", Some("es"), "").await;
    pc.asks_for(&song, "Letra").await;
    let expected = ("sendDocument".into(), "b.es.txt".into());
    assert_eq!(pc.gets(3).await[2], expected);
    assert!(pc.arrived(2).1.contains("y a todas y a todas"));
    assert_eq!(texts(&pc.under(2)), [["Traducir"]]);
    pc.erased(2).await;
    pc.has_no_errands().await;
    close(app).await;
}

/// F9 and S5.
#[tokio::test(flavor = "multi_thread")]
async fn a_video_comes_back_with_its_captions() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.install(DepId::Translator);
    let name = "it's, [a]; b=c (1) %d.mp4";
    let video = pc.shares(&app, name, Some("es"), "film").await;
    pc.asks_for(&video, "Subtítulos").await;
    let expected = ("sendVideo".into(), "it's, [a]; b=c (1) %d.es.mp4".into());
    assert_eq!(pc.gets(2).await[1], expected);
    let (_, made) = pc.arrived(1);
    let (argv, captions) = made.split_once('\n').unwrap();
    let argv: Vec<String> = serde_json::from_str(argv).unwrap();
    assert_eq!(argv.last().unwrap(), "video.mp4");
    let filter = argv.iter().find(|arg| arg.contains("subtitles=")).unwrap();
    assert!(filter.contains("min(720,ih)"), "{filter}");
    assert!(filter.contains(",subtitles=captions.srt:"), "{filter}");
    let its = |arg: &&String| arg.contains("[a]");
    assert_eq!(argv.iter().filter(its).count(), 1, "only as what it reads");
    assert!(captions.ends_with("Hola a todos.\n\n"), "{captions}");
    assert_eq!(texts(&pc.under(1)), [["Traducir"]]);
    pc.erased(1).await;
    pc.has_no_errands().await;

    // It is only for the chat: next to the video there is its text.
    let there = |ext| video.path.with_extension(ext).is_file();
    assert!(there("es.srt") && there("es.txt") && !there("es.mp4"));
    close(app).await;
}

/// F9, when it can't be.
#[tokio::test(flavor = "multi_thread")]
async fn captions_that_do_not_fit_in_the_video_come_apart() {
    let pc = Pc::new();
    let app = pc.linked().await;
    let mut files = 0;
    for (name, seconds, script, why) in [
        ("a.mp4", 7300, "film", "El video dura más de 2 horas"),
        ("b.mp4", 3600, "film", "El video no cabe ni en 480p"),
        ("c.mp4", 100, "", "No se pudieron poner en el video"),
        (
            "d.mp4",
            100,
            "film\nunsavable No such filter: 'subtitles'",
            "No se pudieron poner en el video",
        ),
    ] {
        let before = pc.said().len();
        let video = pc.shares_long(&app, name, seconds, Some("es"), script);
        let video = video.await;
        pc.asks_for(&video, "Subtítulos").await;
        files += 2;
        let expected = ("sendDocument".to_owned(), name.replace("mp4", "es.srt"));
        assert_eq!(pc.gets(files).await[files - 1], expected);
        assert!(pc.arrived(files - 1).1.contains("Hola a todos."));
        pc.has_no_errands().await;
        // It stays, to say why.
        let (last, buttons) = pc.said().pop().unwrap();
        let expected = format!("Una canción\nSubtítulos · {why}, así que van aparte");
        assert!(last.starts_with(&expected), "{last}");
        assert!(buttons.is_empty() && pc.said().len() > before);
    }
    assert!(pc.server.asked_for("deleteMessage").is_empty());
    close(app).await;
}

/// F10.
#[tokio::test(flavor = "multi_thread")]
async fn one_button_translates() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.install(DepId::Translator);
    for (name, language, to) in [("a.m4a", "es", "en"), ("b.m4a", "en", "es")] {
        let song = pc.shares(&app, name, Some(language), "").await;
        let before = pc.said().len();
        pc.asks_for(&song, "Letra").await;
        let written = || pc.said().into_iter().skip(before);
        let original = || written().find(|(text, _)| text.ends_with("\n\nHola a todos."));
        eventually("the lyrics", || original().is_some()).await;
        let (_, buttons) = original().unwrap();
        pc.has_no_errands().await;
        pc.ana_presses(&buttons[0]);
        let translated = || written().find(|(text, _)| text.ends_with("\n\nHOLA A TODOS."));
        eventually("the translation", || translated().is_some()).await;
        assert!(
            translated().unwrap().1.is_empty(),
            "nothing else to ask for"
        );
        pc.has_no_errands().await;
        assert!(song.path.with_extension(format!("{to}.txt")).is_file());
        assert!(written().any(|(text, _)| text.contains("Traducción · ")));
    }

    // Of a video, it is another video.
    let video = pc.shares(&app, "c.mp4", Some("es"), "film").await;
    pc.asks_for(&video, "Subtítulos").await;
    pc.gets(4).await;
    pc.has_no_errands().await;
    pc.ana_presses(&pc.under(3)[0][0]);
    let expected = ("sendVideo".into(), "c.en.mp4".into());
    assert_eq!(pc.gets(5).await[4], expected);
    assert!(pc.arrived(4).1.contains("HOLA A TODOS."));
    pc.has_no_errands().await;
    close(app).await;
}

/// F11. It does not matter whether it was the chat or the window.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_already_made_is_only_sent() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.install(DepId::Separator);
    let script = format!("{}\n{SEPARATES}", pc.script("argv", "separator"));
    let song = pc.shares(&app, "a.mp3", Some("es"), &script).await;
    let request = SeparateRequest {
        item_id: song.item,
        outputs: vec![SeparationOutput::Instrumental],
        quality: SeparationQuality::Fast,
    };
    app.separations.start(request).await.unwrap();
    let ended = || app.separations.list().is_empty();
    eventually("the window has it", ended).await;
    for files in [2, 3] {
        pc.asks_for(&song, "Sin voz").await;
        assert_eq!(pc.gets(files).await[files - 1].1, "a (instrumental).mp3");
        pc.has_no_errands().await;
    }
    assert_eq!(pc.lines("separator").len(), 1);

    let lyrics = || {
        pc.said()
            .iter()
            .filter(|(t, _)| t.contains("Hola a"))
            .count()
    };
    pc.asks_for(&song, "Letra").await;
    eventually("the lyrics", || lyrics() == 1).await;
    pc.has_no_errands().await;
    let asked = || {
        let site = std::fs::read_dir(pc.root.join("site")).unwrap();
        let argv = site.map(|file| file.unwrap().path());
        let argv = argv.filter(|file| file.extension().is_some_and(|ext| ext == "argv"));
        argv.map(|file| std::fs::read_to_string(file).unwrap().lines().count())
            .sum::<usize>()
    };
    let before = asked();
    assert!(before > 0);
    pc.asks_for(&song, "Letra").await;
    eventually("the lyrics again", || lyrics() == 2).await;
    pc.has_no_errands().await;
    assert_eq!(asked(), before, "the site was not asked");
    close(app).await;
}

/// F11. One after the other, and a button that was pressed already only says so.
#[tokio::test(flavor = "multi_thread")]
async fn two_buttons_are_two_jobs() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.install(DepId::Separator);
    std::fs::write(pc.root.join("go"), "").unwrap();
    std::fs::remove_file(pc.root.join("go")).unwrap();
    let script = format!("{}\n{SEPARATES}", pc.script("wait", "go"));
    let song = pc.shares(&app, "a.mp3", Some("es"), &script).await;
    let more = pc.opens(FILE, named(&song.home, "Otros formatos")).await;
    let press = |text| named(&more, text)["callback_data"].as_str().unwrap();
    assert_eq!(pc.notes_of(FILE, press("Sin voz")).await, Value::Null);
    let again = pc.notes_of(FILE, press("Sin voz")).await;
    assert_eq!(again, "Ya está en camino.");
    assert_eq!(pc.notes_of(FILE, press("Letra")).await, Value::Null);
    pc.hears("Letra · ").await;
    assert_eq!(app.separations.list().len(), 1);
    std::fs::write(pc.root.join("go"), "").unwrap();
    pc.hears("Hola a todos.").await;
    assert_eq!(pc.gets(2).await[1].1, "a (instrumental).mp3");
    pc.has_no_errands().await;
    close(app).await;
}

/// F12.
#[tokio::test(flavor = "multi_thread")]
async fn it_can_be_canceled_from_the_chat() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.install(DepId::Separator);
    let ready = SEPARATES.lines().next().unwrap();
    let half = r#"{"type":"progress","done":50,"total":100}"#;
    let script = format!("{ready}\n{half}\n{}", pc.script("wait", "never"));
    let song = pc.shares(&app, "a.mp3", None, &script).await;
    let request = SeparateRequest {
        item_id: song.item,
        outputs: vec![SeparationOutput::Instrumental],
        quality: SeparationQuality::Fast,
    };
    let canceled = || {
        let said = pc.said().into_iter();
        said.filter(|(t, _)| t == "Una canción\nSin voz · Anulado")
            .count()
    };
    // The window asked for it first: there is only one, and it goes from both sides.
    let run = app.separations.start(request.clone()).await.unwrap();
    pc.asks_for(&song, "Sin voz").await;
    let (_, buttons) = pc.hears("Sin voz · Separando 50\u{a0}%").await;
    let runs = app.separations.list();
    assert_eq!((runs.len(), runs[0].run_id), (1, run.run_id));
    pc.ana_presses(&buttons[0]);
    eventually("it says so", || canceled() == 1).await;
    pc.has_no_errands().await;
    assert!(app.separations.list().is_empty());

    // From the window.
    pc.asks_for(&song, "Sin voz").await;
    eventually("it works", || !app.separations.list().is_empty()).await;
    let run = app.separations.list()[0].run_id;
    app.separations.cancel(&run);
    eventually("it says so too", || canceled() == 2).await;
    pc.has_no_errands().await;

    // While the captions get in the picture, and nobody else knows of it.
    let slow = format!("film\n{}", pc.script("slowly", "half"));
    let video = pc.shares(&app, "b.mp4", Some("es"), &slow).await;
    pc.asks_for(&video, "Subtítulos").await;
    let (_, buttons) = pc.hears("Poniendo los subtítulos 50\u{a0}%").await;
    pc.ana_presses(&buttons[0]);
    pc.hears("Subtítulos · Anulado").await;
    pc.has_no_errands().await;
    assert_eq!(pc.files().len(), 2);
    // That button is of no use any more.
    let data = buttons[0]["callback_data"].as_str().unwrap();
    assert_eq!(pc.notes_of(FILE, data).await, "Eso ya terminó.");
    close(app).await;
}

/// The work stops at once, and not when Telegram takes the message that says how it goes.
#[tokio::test(flavor = "multi_thread")]
async fn canceling_does_not_wait_for_telegram() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.install(DepId::Separator);
    let ready = SEPARATES.lines().next().unwrap();
    let script = format!("{ready}\n{}", pc.script("wait", "never"));
    let song = pc.shares(&app, "a.mp3", None, &script).await;
    // For longer than the test lasts.
    for _ in 0..40 {
        pc.server.next("sendMessage", Reply::Freeze(0));
    }
    pc.asks_for(&song, "Sin voz").await;
    let at_work = || !app.separations.list().is_empty();
    eventually("it works", at_work).await;
    let id = pc.notes()["chat"]["errands"][0]["id"].clone();
    let data = format!("cancel:{}", id.as_str().unwrap());
    assert_eq!(pc.notes_of(FILE, &data).await, Value::Null);
    eventually("it stops", || !at_work()).await;
    close(app).await;
}

/// The window asked for something else of the same file: it has its turn, and it is not stopped from
/// the chat.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_window_asked_for_is_left_alone() {
    let pc = Pc::new();
    let app = pc.linked().await;
    pc.install(DepId::Separator);
    let script = format!("{}\n{SEPARATES}", pc.script("wait", "go"));
    let song = pc.shares(&app, "a.mp3", None, &script).await;
    let request = SeparateRequest {
        item_id: song.item,
        outputs: vec![SeparationOutput::Vocals],
        quality: SeparationQuality::Fast,
    };
    let run = app.separations.start(request).await.unwrap();
    pc.asks_for(&song, "Sin voz").await;
    let (_, buttons) = pc.hears("Una canción\nSin voz · ").await;
    pc.ana_presses(&buttons[0]);
    pc.hears("Sin voz · Anulado").await;
    pc.quiet().await;
    let runs = app.separations.list();
    assert_eq!((runs.len(), runs[0].run_id), (1, run.run_id));

    pc.asks_for(&song, "Sin voz").await;
    pc.quiet().await;
    assert_eq!(app.separations.list().len(), 1);
    std::fs::write(pc.root.join("go"), "").unwrap();
    assert_eq!(pc.gets(2).await[1].1, "a (instrumental).mp3");
    pc.has_no_errands().await;
    assert!(song.path.with_file_name("a (voz).mp3").is_file());
    close(app).await;
}

/// F13.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_being_made_goes_on_when_ymd_opens() {
    let pc = Pc::new();
    let app = pc.linked().await;
    let slow = format!("film\n{}", pc.script("slowly", "half"));
    let video = pc.shares(&app, "b.mp4", Some("es"), &slow).await;
    pc.asks_for(&video, "Subtítulos").await;
    let half = pc.root.join("half");
    eventually("it is half way", || half.exists()).await;
    let message = || pc.notes()["chat"]["errands"][0]["message"].clone();
    eventually("its message is known", || message().is_i64()).await;
    let its = message();
    let first = pc.workshop();
    close(app).await;
    // Windows can take long to let go of it: here it is still there when ymd opens.
    eventually("its folder is gone", || !first.exists()).await;
    std::fs::create_dir(&first).unwrap();
    // The one that was waiting is gone with ymd.
    std::fs::remove_file(&half).unwrap();

    let app = pc.open(|_| {}).await;
    eventually("it begins again", || half.exists()).await;
    // It is not in the one that was on its way out, that could take its captions with it.
    assert_eq!(std::fs::read_dir(&first).unwrap().count(), 0);
    std::fs::remove_dir(&first).unwrap();
    assert_eq!(pc.files().len(), 1);
    std::fs::remove_file(&half).unwrap();
    assert_eq!(pc.gets(2).await[1].1, "b.es.mp4");
    pc.erased(1).await;
    pc.has_no_errands().await;
    // In the same message.
    let gone = pc.server.asked_for("deleteMessage").pop().unwrap();
    assert_eq!(gone.what["message_id"], its);
    close(app).await;
}

/// S4. What the catalog says can be of another file, and what is beside it, of the person.
#[tokio::test(flavor = "multi_thread")]
async fn only_what_belongs_to_it_is_sent() {
    let pc = Pc::new();
    let app = pc.linked().await;
    let song = pc.shares(&app, "a.m4a", Some("es"), "").await;
    // With the name it would have, but in another folder.
    let secret = pc.root.join("a.es.txt");
    std::fs::write(&secret, "SECRET").unwrap();
    app.core.history.set_transcript(song.item, &secret).unwrap();
    let theirs = song.path.with_extension("es.txt");
    std::fs::write(&theirs, "OF THE PERSON").unwrap();

    pc.asks_for(&song, "Letra").await;
    // It replaces nothing until somebody says so on the PC.
    let (text, _) = pc.hears("Ya hay un archivo con ese nombre").await;
    assert!(text.ends_with("Contesta en ymd si lo reemplaza."), "{text}");
    assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "OF THE PERSON");
    let run = app.transcripts.list()[0].run_id;
    app.transcripts.resolve(&run, true).await.unwrap();
    pc.hears("Hola a todos.").await;
    pc.has_no_errands().await;
    for asked in pc.server.asked() {
        let what = asked.what.to_string();
        assert!(
            !what.contains("SECRET") && !what.contains("OF THE"),
            "{what}"
        );
    }
    assert_eq!(pc.files().len(), 1);
    close(app).await;
}
