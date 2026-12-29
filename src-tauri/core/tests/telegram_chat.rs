//! Asking for downloads in the chat of the bot: ymd whole, with its queue and its catalog, against
//! a fake Telegram and `fake-ytdlp`. Only the keychain and the window are of the test.
#![cfg(feature = "test-support")]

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
use ymd_core::deps::Tools;
use ymd_core::history::History;
use ymd_core::model::{
    CmdResult, EnqueueRequest, ErrorCode, HistoryItem, HistoryQuery, Job, JobId, JobStage,
    Language, ProbeResult, Settings, SiteCredential, TelegramSend, TelegramStage, TelegramStatus,
};
use ymd_core::paths::{exe_name, AppPaths};
use ymd_core::telegram::key::{KeyStore, Secret};
use ymd_core::telegram::{Later, Pace, Places, Telegram, TelegramEnv};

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

    /// Nothing is left to do of what was asked for.
    async fn has_no_orders(&self) {
        eventually("nothing under way", || {
            self.notes()["chat"]["orders"] == json!([])
        })
        .await;
    }
}

fn catalog(app: &App) -> Vec<HistoryItem> {
    let all = HistoryQuery {
        search: None,
        kind: None,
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
    let before = pc.server.asked().len() - pc.server.asked_for("getUpdates").len();
    let from = |id: i64| json!({ "id": id, "is_bot": false, "first_name": "Ana" });
    let text = page("success");
    pc.server.person_says(78, &text);
    pc.server.person_says(78, "/formato");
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
            "id": "1", "from": who, "data": "format:best",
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
    assert!(app.jobs.list().is_empty());
    assert_eq!(pc.notes()["chat"]["preset"], Value::Null);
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
    let many: Vec<_> = (0..60).map(|n| page(&format!("hang?{n}"))).collect();
    pc.ana_says(&many.join(" "));
    pc.hears("Ya hay 50 pedidos sin terminar").await;
    assert_eq!(app.jobs.list().len(), 50);
    let refused = pc.said().into_iter().filter(|(t, _)| t.contains("Ya hay"));
    assert_eq!(refused.count(), 1, "it says it once");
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

// ───────────────────────────── The format ─────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn the_format_is_one_of_the_presets() {
    let pc = Pc::new();
    let own = |settings: &mut Settings| {
        let mut own = settings.presets[3].clone();
        (own.id, own.name, own.builtin) = ("custom-1".into(), "Para el carro".into(), false);
        settings.presets.push(own);
    };
    let app = pc.linked_with(own).await;
    pc.ana_says("/formato");
    let (text, buttons) = pc.hears("¿En qué formato").await;
    assert!(text.ends_with("Ahora es M4A (AAC)."), "{text}");
    let names: Vec<_> = buttons
        .iter()
        .map(|b| b["text"].as_str().unwrap())
        .collect();
    let expected = [
        "Mejor calidad",
        "MP4 1080p",
        "MP4 720p",
        "MP3 320 kbps",
        "M4A (AAC)",
        "Audio original",
        "Para el carro",
    ];
    assert_eq!(names, expected);

    pc.ana_presses(&buttons[6]);
    pc.hears("Listo: lo que pidas llegará en Para el carro.")
        .await;
    pc.ana_says(&page("success/one"));
    assert_eq!(pc.gets(1).await[0].1, "Fake Video.mp3");
    pc.has_no_orders().await;
    // It is only for the chat.
    assert_eq!(app.core.settings().default_preset_id, "best");
    close(app).await;

    // And it is remembered, for as long as there is one.
    let app = pc.open(own).await;
    pc.ana_says(&page("success/two"));
    assert_eq!(pc.gets(2).await[1].1, "Fake Video [two].mp3");
    pc.has_no_orders().await;
    close(app).await;
    let app = pc.open(|_| {}).await;
    pc.ana_says(&page("success/three"));
    assert_eq!(pc.gets(3).await[2].1, "Fake Video.m4a");
    close(app).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_button_of_no_use_says_so() {
    let pc = Pc::new();
    let app = pc.linked().await;
    let gone = JobId::new_v4();
    for data in [
        "format:none".to_owned(),
        format!("cancel:{gone}"),
        format!("smaller:{gone}:480"),
        "remove:everything".to_owned(),
    ] {
        pc.server.person_presses(ANA, 2, &data);
    }
    eventually("four notes", || {
        pc.server.asked_for("answerCallbackQuery").len() == 4
    })
    .await;
    for note in pc.server.asked_for("answerCallbackQuery") {
        assert_eq!(note.what["text"], "Eso ya terminó.");
    }
    assert!(app.jobs.list().is_empty());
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
    let app = pc.linked().await;
    pc.server.person_presses(ANA, 1, "format:mp4-1080");
    pc.hears("Listo: lo que pidas").await;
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
    let app = pc.linked().await;
    app.telegram.set_api("7654321", API_HASH).await.unwrap();
    pc.server.person_presses(ANA, 1, "format:mp4-1080");
    pc.hears("Listo: lo que pidas").await;
    pc.ana_says(&page("sized/50000001"));
    eventually("it arrives", || !pc.straight.messages().is_empty()).await;
    let names = pc.straight.names();
    assert_eq!(names, ["Fake Video.mp4"]);
    pc.has_no_orders().await;
    assert!(pc.files().is_empty());
    assert!(pc.said().iter().all(|(text, _)| !text.contains("Pesa")));
    close(app).await;
}

/// Until Telegram does not take them any more.
#[tokio::test(flavor = "multi_thread")]
async fn if_the_api_stops_working_it_is_offered_smaller() {
    let pc = Pc::new();
    let app = pc.linked().await;
    app.telegram.set_api("7654321", API_HASH).await.unwrap();
    for _ in 0..2 {
        let refusal = straight::Reply::Error(400, "CONNECTION_API_ID_INVALID");
        pc.straight.next(straight::HELLO, refusal);
    }
    pc.server.person_presses(ANA, 1, "format:mp4-1080");
    pc.hears("Listo: lo que pidas").await;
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
    let app = pc.linked().await;
    pc.server.person_presses(ANA, 1, "format:best");
    pc.hears("Listo: lo que pidas").await;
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
    let app = pc.linked_with(|s| s.use_download_archive = true).await;
    pc.server.person_presses(ANA, 1, "format:best");
    pc.hears("Listo: lo que pidas").await;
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

    let dressed = pc.server.asked_for("setMyCommands").len();
    let app = pc.open(|_| {}).await;
    eventually("it listens", || {
        let asked = pc.server.asked_for("getUpdates");
        asked.last().is_some_and(|a| a.what["timeout"] != 0)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(pc.files().len(), 2, "none is repeated");
    assert_eq!(pc.server.asked_for("setMyCommands").len(), dressed);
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
    let mut notes = pc.notes();
    let asked = notes["chat"]["orders"][0]["asked"].clone();
    notes["chat"]["next"] = json!(notes["chat"]["next"].as_i64().unwrap() - 1);
    let file = pc.root.join("data/auth/telegram.json");
    std::fs::write(file, notes.to_string()).unwrap();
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
            pc.server.person_presses(ANA, 2, "format:best");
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
