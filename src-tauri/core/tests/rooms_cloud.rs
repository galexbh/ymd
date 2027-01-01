//! The server of the rooms end to end, against a Cloudflare of its own
//! (`tests/support/cloudflare.rs`), with a fake browser, clipboard and keychain.
#![cfg(feature = "test-support")]

#[path = "support/cloudflare.rs"]
mod server;

use base64::prelude::{Engine as _, BASE64_URL_SAFE_NO_PAD};
use pretty_assertions::assert_eq;
use serde_json::{json, Value};
use server::{Cloudflare, Reply, Script, ONE, TWO};
use sha2::{Digest, Sha256};
use std::future::Future;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use ymd_core::auth::vault::Vault;
use ymd_core::model::{
    CmdResult, CommandError, ErrorCode, JobError, RoomAccount, RoomServer,
    RoomServerState as Shown, RoomServerStep as Step,
};
use ymd_core::rooms::cloud::{Client, Cloud, CloudEnv, Pace, Places, ENTRY};

/// A permission made by hand. In two pieces, so that nobody takes it for a real one that got out.
const MADE: &str = concat!("cfut_", "ExampleExampleExampleExampleExampleExamp1a2b3c4d");
const HOST: &str = "ymd-rooms.ana.workers.dev";
const KEYS_PAGE: &str = "https://dash.cloudflare.com/profile/api-tokens";

const VERIFY: &str = "GET /user/tokens/verify";
const ACCOUNTS: &str = "GET /accounts";
const TOKEN: &str = "POST /oauth2/token";
const REVOKE: &str = "POST /oauth2/revoke";
const HELLO: &str = "GET /ymd-rooms.ana.workers.dev/v1";

/// What it is asked of an account.
fn of(method: &str, account: &str, what: &str) -> String {
    format!("{method} /accounts/{account}/workers/{what}")
}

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
struct FakeStore {
    kept: Mutex<Option<String>>,
    looks: AtomicUsize,
    locked: AtomicBool,
    /// It takes its time to change, until this is off again.
    slow: AtomicBool,
    changing: AtomicBool,
}

impl FakeStore {
    fn open(&self) -> anyhow::Result<()> {
        let locked = self.locked.load(Ordering::SeqCst);
        anyhow::ensure!(!locked, "the keychain is locked");
        Ok(())
    }

    fn change(&self, server: Option<&str>) -> anyhow::Result<()> {
        self.open()?;
        self.changing.store(true, Ordering::SeqCst);
        while self.slow.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(1));
        }
        *self.kept.lock().unwrap() = server.map(Into::into);
        self.changing.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn json(&self) -> Option<Value> {
        let kept = self.kept.lock().unwrap();
        kept.as_deref().map(|s| serde_json::from_str(s).unwrap())
    }

    fn key(&self) -> Option<String> {
        Some(self.json()?["key"].as_str().unwrap().to_owned())
    }
}

impl Vault for FakeStore {
    fn get(&self, entry: &str) -> anyhow::Result<Option<String>> {
        assert_eq!(entry, ENTRY);
        self.looks.fetch_add(1, Ordering::SeqCst);
        self.open()?;
        Ok(self.kept.lock().unwrap().clone())
    }
    fn set(&self, entry: &str, server: &str) -> anyhow::Result<()> {
        assert_eq!(entry, ENTRY);
        self.change(Some(server))
    }
    fn delete(&self, entry: &str) -> anyhow::Result<()> {
        assert_eq!(entry, ENTRY);
        self.change(None)
    }
    fn list(&self) -> anyhow::Result<Vec<String>> {
        panic!("it only needs its own")
    }
}

#[derive(Default)]
struct FakeEnv {
    english: AtomicBool,
    store: FakeStore,
    clipboard: Mutex<Option<String>>,
    /// Times somebody looked at it.
    looks: AtomicUsize,
    no_browser: AtomicBool,
    pages: Mutex<Vec<String>>,
    told: Mutex<Vec<RoomServer>>,
}

impl CloudEnv for FakeEnv {
    fn english(&self) -> bool {
        self.english.load(Ordering::SeqCst)
    }
    fn vault(&self) -> &dyn Vault {
        &self.store
    }
    fn clipboard(&self) -> Option<String> {
        self.looks.fetch_add(1, Ordering::SeqCst);
        self.clipboard.lock().unwrap().clone()
    }
    fn clear_clipboard(&self) {
        *self.clipboard.lock().unwrap() = None;
    }
    fn open_page(&self, page: &str) -> CmdResult<()> {
        let none = self.no_browser.load(Ordering::SeqCst);
        if none {
            let why = format!("there is no browser for {page}");
            return Err(CommandError::unknown(why));
        }
        self.pages.lock().unwrap().push(page.into());
        Ok(())
    }
    fn changed(&self, server: &RoomServer) {
        self.told.lock().unwrap().push(server.clone());
    }
}

struct Home {
    cloudflare: Cloudflare,
    env: Arc<FakeEnv>,
    cloud: Arc<Cloud>,
    signs_in: bool,
}

fn pace() -> Pace {
    Pace {
        sign_in: Duration::from_secs(20),
        by_hand: Duration::from_secs(20),
        choice: Duration::from_secs(20),
        request: Duration::from_secs(10),
        settle: Duration::ZERO,
        start: Duration::from_secs(20),
        poll: Duration::from_millis(5),
    }
}

impl Home {
    /// ymd is registered in Cloudflare.
    fn signs_in() -> Self {
        Self::with(true, pace())
    }

    /// It is not: the person makes the permission.
    fn by_hand() -> Self {
        Self::with(false, pace())
    }

    fn with(signs_in: bool, pace: Pace) -> Self {
        logged();
        let cloudflare = Cloudflare::start();
        cloudflare.allow(MADE);
        let env = Arc::<FakeEnv>::default();
        let cloud = open(&cloudflare, &env, signs_in, pace);
        Self {
            cloudflare,
            env,
            cloud,
            signs_in,
        }
    }

    /// ymd closes and opens again.
    fn reopened(self) -> Self {
        let cloud = open(&self.cloudflare, &self.env, self.signs_in, pace());
        Self { cloud, ..self }
    }

    async fn status(&self) -> RoomServer {
        self.cloud.status().await.unwrap()
    }

    /// Where the permission is given, once ymd waits for it.
    async fn page(&self) -> String {
        until(|| async {
            let RoomServer { state, page, .. } = self.status().await;
            page.filter(|_| matches!(state, Shown::Making { .. }))
        })
        .await
    }

    /// The person gives the permission there.
    async fn give(&self) {
        let page = self.page().await;
        if self.signs_in {
            let (status, _) = go(&self.cloudflare.agree(&page));
            assert_eq!(status, 200);
        } else {
            self.copy(MADE);
        }
    }

    fn copy(&self, text: &str) {
        *self.env.clipboard.lock().unwrap() = Some(text.into());
    }

    /// Asks for the server, gives the permission and waits for the end.
    async fn make(&self) -> RoomServer {
        self.cloud.make(None, false).await.unwrap();
        self.give().await;
        self.ended().await
    }

    async fn ended(&self) -> RoomServer {
        until(|| async {
            let status = self.status().await;
            (!matches!(status.state, Shown::Making { .. })).then_some(status)
        })
        .await
    }

    async fn asked(&self, what: &str, many: usize) {
        until(|| async { (self.cloudflare.asked_for(what).len() >= many).then_some(()) }).await;
    }

    /// The steps the window saw, without repeating them.
    fn steps(&self) -> Vec<Step> {
        let told = self.env.told.lock().unwrap();
        let mut steps: Vec<Step> = told
            .iter()
            .filter_map(|told| match told.state {
                Shown::Making { step } => Some(step),
                _ => None,
            })
            .collect();
        steps.dedup();
        steps
    }
}

fn open(cloudflare: &Cloudflare, env: &Arc<FakeEnv>, signs_in: bool, pace: Pace) -> Arc<Cloud> {
    let places = Places {
        api: cloudflare.url.clone(),
        dash: cloudflare.url.clone(),
        servers: Some(cloudflare.url.clone()),
    };
    let client = signs_in.then(|| Client {
        id: "ymd-test".into(),
    });
    Cloud::at(env.clone(), places, pace, client)
}

async fn until<T, F: Future<Output = Option<T>>>(mut look: impl FnMut() -> F) -> T {
    let wait = async {
        loop {
            if let Some(found) = look().await {
                return found;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    };
    let found = tokio::time::timeout(Duration::from_secs(15), wait).await;
    found.expect("it never came")
}

fn ready() -> Shown {
    Shown::Ready {
        name: HOST.into(),
        outdated: false,
    }
}

fn failure(server: &RoomServer) -> ErrorCode {
    match &server.state {
        Shown::Failed { error, .. } => error.code,
        other => panic!("it did not fail: {other:?}"),
    }
}

fn code<T>(result: CmdResult<T>) -> Option<ErrorCode> {
    result.err().map(|e: CommandError| e.code)
}

/// The browser goes to an address.
fn go(address: &str) -> (u16, String) {
    let host = url::Url::parse(address).unwrap();
    let host = format!("127.0.0.1:{}", host.port().unwrap());
    let target = address.split_once(&host).unwrap().1;
    visit(
        &host,
        &format!(
            "GET {target} HTTP/1.1\r\nHost: {host}\r\nSec-Fetch-Mode: navigate\r\n\
             Sec-Fetch-Dest: document\r\nCookie: a=b\r\n\r\n"
        ),
    )
    .expect("nobody is there")
}

/// Says `request` as it is. Nothing if the address is closed.
fn visit(host: &str, request: &str) -> Option<(u16, String)> {
    let mut visitor = TcpStream::connect(host).ok()?;
    let limit = Some(Duration::from_secs(10));
    visitor.set_read_timeout(limit).unwrap();
    visitor.write_all(request.as_bytes()).ok()?;
    let mut answer = String::new();
    visitor.read_to_string(&mut answer).ok()?;
    let status = answer.split(' ').nth(1)?.parse().ok()?;
    Some((status, answer))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_server_deploys_itself() {
    for home in [Home::signs_in(), Home::by_hand()] {
        assert_eq!(home.status().await.signs_in, home.signs_in);
        let server = home.make().await;
        assert_eq!(server.state, ready());
        let first = match home.signs_in {
            true => Step::Browser,
            false => Step::Token,
        };
        assert_eq!(
            home.steps(),
            [
                first,
                Step::Account,
                Step::Address,
                Step::Upload,
                Step::Starting,
                Step::GivingBack,
            ]
        );
        let scripts = of("GET", ONE, "scripts");
        let upload = of("PUT", ONE, "scripts/ymd-rooms");
        let on = of("POST", ONE, "scripts/ymd-rooms/subdomain");
        let mut whats = vec![
            ACCOUNTS.to_owned(),
            of("GET", ONE, "subdomain"),
            scripts,
            upload.clone(),
            on.clone(),
            HELLO.to_owned(),
        ];
        match home.signs_in {
            true => {
                whats.insert(0, TOKEN.into());
                whats.push(REVOKE.into());
            }
            false => whats.insert(0, VERIFY.into()),
        }
        assert_eq!(home.cloudflare.whats(), whats);

        let parts = home.cloudflare.asked_for(&upload)[0].parts();
        let [(_, _, metadata), (module, about, source)] = parts.as_slice() else {
            panic!("{parts:?}");
        };
        let mut metadata: Value = serde_json::from_str(metadata).unwrap();
        let key = metadata["bindings"][1]["text"].take();
        assert_eq!(
            metadata,
            json!({
                "main_module": "server.js",
                "compatibility_date": "2026-12-01",
                "tags": ["ymd"],
                "observability": { "enabled": false },
                "bindings": [
                    { "type": "durable_object_namespace", "name": "ROOMS", "class_name": "Room" },
                    { "type": "secret_text", "name": "HOST_KEY", "text": null },
                ],
                "migrations": { "new_tag": "v1", "new_sqlite_classes": ["Room"] },
            })
        );
        assert_eq!(module, "server.js");
        assert!(about.contains("filename=\"server.js\""), "{about}");
        assert!(about.contains("application/javascript+module"), "{about}");
        let real = include_str!("../../../rooms/server.js");
        assert_eq!(source.trim_end(), real.trim_end());
        assert_eq!(
            home.cloudflare.asked_for(&on)[0].json(),
            json!({ "enabled": true, "previews_enabled": false })
        );
        // The key is 32 bytes, and the one that opens rooms from now on.
        let key = key.as_str().unwrap();
        assert_eq!(BASE64_URL_SAFE_NO_PAD.decode(key).unwrap().len(), 32);
        assert_eq!(
            home.env.store.json().unwrap(),
            json!({ "host": HOST, "key": key, "account": ONE, "version": 1 })
        );
        let server = home.cloud.server().await.unwrap();
        assert_eq!((server.host.as_str(), server.key.secret()), (HOST, key));
        // Nobody is asked for anything the server does not need.
        let hello = &home.cloudflare.asked_for(HELLO)[0];
        assert_eq!(hello.permission, None);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_permission_is_given_back() {
    let home = Home::signs_in();
    let server = home.make().await;
    assert!(!server.leftover);
    let used = "cfoat_signed-in-0";
    assert_eq!(home.cloudflare.revoked(), [used]);
    // Also when something fails, and when Cloudflare has to be told twice.
    let upload = of("PUT", ONE, "scripts/ymd-rooms");
    let wrong = Reply::Error(400, 10021, "Uncaught SyntaxError");
    home.cloudflare.next(&upload, wrong.clone());
    home.cloudflare.next(REVOKE, Reply::Raw(503, ""));
    let server = home.make().await;
    assert_eq!(failure(&server), ErrorCode::CloudflareFailed);
    assert_eq!((server.leftover, server.page), (false, None));
    assert_eq!(home.cloudflare.revoked().len(), 2);
    // It is not told that it failed until then.
    let told: Vec<Shown> = {
        let told = home.env.told.lock().unwrap();
        told.iter().map(|told| told.state.clone()).collect()
    };
    let failed = |state: &Shown| matches!(state, Shown::Failed { .. });
    let before = told.iter().position(failed).unwrap() - 1;
    let step = Step::GivingBack;
    assert_eq!(told[before], Shown::Making { step });

    // When there is no way, it says so, and where the person takes it away.
    home.cloudflare.always(REVOKE, Some(Reply::Raw(503, "")));
    let server = home.make().await;
    assert_eq!(server.state, ready());
    assert_eq!((server.leftover, server.by_hand), (true, false));
    let its = "https://dash.cloudflare.com/?to=/profile/access-management/authorization";
    assert_eq!(server.page.as_deref(), Some(its));
    // Until the person says that they did, whatever else they do.
    home.cloudflare.always(REVOKE, None);
    home.cloud.cancel();
    assert!(home.status().await.leftover);
    let server = home.make().await;
    assert_eq!((server.state, server.leftover), (ready(), true));
    assert_eq!(server.page.as_deref(), Some(its));
    home.cloud.forget_permission();
    let server = home.status().await;
    assert_eq!((server.state, server.leftover), (ready(), false));
    assert_eq!(server.page, None);

    // One made by hand can only be deleted by the person, whatever happened.
    let home = Home::by_hand();
    let server = home.make().await;
    assert_eq!((server.state, server.leftover), (ready(), true));
    assert_eq!(server.page.as_deref(), Some(KEYS_PAGE));
    home.cloud.forget_permission();
    home.cloudflare.next(&upload, wrong);
    let server = home.make().await;
    assert_eq!(failure(&server), ErrorCode::CloudflareFailed);
    assert_eq!((server.leftover, server.by_hand), (true, true));
    assert_eq!(server.page.as_deref(), Some(KEYS_PAGE));
    home.cloud.forget_permission();
    // What failed is another thing.
    let server = home.status().await;
    assert_eq!(failure(&server), ErrorCode::CloudflareFailed);
    assert!(!server.leftover);
    // ymd does not open that page: the window does, once it has said why.
    assert_eq!(home.env.pages.lock().unwrap().len(), 0);

    // It is nowhere: not in the keychain, nor in what the window gets.
    let kept = home.env.store.json().unwrap().to_string();
    let told = serde_json::to_string(&*home.env.told.lock().unwrap()).unwrap();
    let key = home.env.store.key().unwrap();
    for secret in [MADE, used] {
        assert!(!kept.contains(secret) && !told.contains(secret));
    }
    assert!(!told.contains(&key), "the key of the owner");
}

#[tokio::test(flavor = "multi_thread")]
async fn it_is_given_back_when_ymd_closes() {
    let home = Home::signs_in();
    home.cloudflare.next(ACCOUNTS, Reply::Hold);
    home.cloud.make(None, false).await.unwrap();
    home.give().await;
    home.asked(ACCOUNTS, 1).await;
    home.cloud.shutdown().await;
    assert_eq!(home.cloudflare.revoked().len(), 1);
    assert_eq!(home.status().await.state, Shown::None);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_log_has_what_is_secret() {
    let home = Home::by_hand();
    home.cloudflare.account(TWO, "Beto Demo", Some("beto"));
    home.cloudflare.next(ACCOUNTS, Reply::Error(500, 1, "Beto"));
    home.cloud.make(None, false).await.unwrap();
    home.give().await;
    until(|| async { (!home.status().await.accounts.is_empty()).then_some(()) }).await;
    home.cloud.make(Some(TWO.into()), false).await.unwrap();
    home.ended().await;
    let upload = of("PUT", TWO, "scripts/ymd-rooms");
    let why = Reply::Error(400, 10021, "it is in ymd-rooms.beto.workers.dev");
    home.cloudflare.next(&upload, why);
    failure(&home.make().await);

    let signs_in = Home::signs_in();
    signs_in.make().await;
    let key = home.env.store.key().unwrap();
    let log = logged().0.lock().unwrap().clone();
    assert!(log.contains("rooms: the server: refused"), "{log}");
    for secret in [
        MADE,
        &key,
        "cfoat_",
        "code-0",
        "Beto",
        "beto",
        TWO,
        "workers.dev",
    ] {
        let line = log.lines().find(|line| line.contains(secret));
        assert_eq!(line, None, "{secret}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_foreign_answer_is_refused() {
    let home = Home::signs_in();
    home.cloud.make(None, false).await.unwrap();
    let page = home.page().await;
    let good = home.cloudflare.agree(&page);
    let address = url::Url::parse(&good).unwrap();
    // Nobody outside this computer can bring one.
    assert_eq!(address.host_str(), Some("127.0.0.1"));
    let host = format!("127.0.0.1:{}", address.port().unwrap());
    let target = good.split_once(&host).unwrap().1;

    let (_, state) = good.rsplit_once("state=").unwrap();
    assert_eq!(BASE64_URL_SAFE_NO_PAD.decode(state).unwrap().len(), 32);
    // Another number, none, or another path.
    for (foreign, status) in [
        (good.replace(state, &"A".repeat(43)), 403),
        (good.replace(&format!("&state={state}"), ""), 403),
        (good.replace("/cloudflare", "/"), 404),
        (good.replace("code=", "kode="), 400),
        (format!("http://{host}/favicon.ico"), 404),
    ] {
        assert_eq!(go(&foreign).0, status, "{foreign}");
    }
    // A page that is open in the browser and asks from inside, or under another name.
    let asked = format!("GET {target} HTTP/1.1\r\nHost: {host}\r\n");
    for (request, status) in [
        (format!("{asked}Origin: https://evil.example\r\n\r\n"), 403),
        (format!("{asked}Sec-Fetch-Mode: no-cors\r\n\r\n"), 403),
        (format!("{asked}Sec-Fetch-Dest: iframe\r\n\r\n"), 403),
        (asked.replace(&host, "evil.example") + "\r\n", 403),
        (asked.replace("GET", "POST") + "\r\n", 405),
        // More than is read: who says it still has to hear the answer.
        (format!("{asked}X: {}", "a".repeat(1024 * 1024)), 431),
    ] {
        let (answered, _) = visit(&host, &request).expect("it is open");
        assert_eq!(answered, status, "{request}");
    }
    // One that says nothing does not stop the others.
    let silent = TcpStream::connect(&host).unwrap();
    // None of them was of use, nor ended the wait.
    assert_eq!(home.cloudflare.asked_for(TOKEN).len(), 0);
    let waiting = Shown::Making {
        step: Step::Browser,
    };
    assert_eq!(home.status().await.state, waiting);

    let (status, said) = go(&good);
    assert_eq!(status, 200);
    assert!(said.contains("Ya puedes volver a ymd"), "{said}");
    assert!(said.contains("Referrer-Policy: no-referrer"), "{said}");
    // Only one is heard.
    until(|| async { TcpStream::connect(&host).is_err().then_some(()) }).await;
    drop(silent);
    assert_eq!(home.ended().await.state, ready());
    assert_eq!(home.cloudflare.asked_for(TOKEN).len(), 1);
    // What only ymd knows goes with the code, and Cloudflare had its print.
    let verifier = home.cloudflare.asked_for(TOKEN)[0].field("code_verifier");
    let print = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.unwrap()));
    assert!(page.contains(&format!("code_challenge={print}")), "{page}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_has_five_minutes() {
    assert_eq!(Pace::default().sign_in, Duration::from_secs(5 * 60));
    let short = Pace {
        sign_in: Duration::from_millis(300),
        ..pace()
    };
    let home = Home::with(true, short);
    home.cloud.make(None, false).await.unwrap();
    let late = home.cloudflare.agree(&home.page().await);
    let server = home.ended().await;
    assert_eq!(failure(&server), ErrorCode::CloudflareDenied);
    let late = url::Url::parse(&late).unwrap();
    let late = format!("127.0.0.1:{}", late.port().unwrap());
    assert!(TcpStream::connect(late).is_err(), "it is still open");
    assert_eq!(home.cloudflare.connections(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_person_can_say_no() {
    let home = Home::signs_in();
    home.env.english.store(true, Ordering::SeqCst);
    home.cloud.make(None, false).await.unwrap();
    let yes = url::Url::parse(&home.cloudflare.agree(&home.page().await)).unwrap();
    let mut no = yes.clone();
    let state = yes.query_pairs().find(|(name, _)| name == "state").unwrap();
    no.set_query(Some(&format!("error=access_denied&state={}", state.1)));
    let (_, said) = go(no.as_str());
    assert!(said.contains("did not get the permission"), "{said}");
    let server = home.ended().await;
    assert_eq!(failure(&server), ErrorCode::CloudflareDenied);
    assert_eq!(home.cloudflare.connections(), 0);
    // Nothing to give back, nor to delete.
    assert!(!server.leftover);

    // A code that Cloudflare does not take.
    home.cloudflare
        .next(TOKEN, Reply::Raw(400, r#"{"error":"invalid_grant"}"#));
    let server = home.make().await;
    assert_eq!(failure(&server), ErrorCode::CloudflareFailed);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_server_can_be_removed() {
    let home = Home::signs_in();
    let its_own = Script {
        name: "my-page".into(),
        ..Script::default()
    };
    home.cloudflare.put(ONE, its_own);
    assert_eq!(home.make().await.state, ready());
    home.cloudflare.forget_asked();
    home.env.told.lock().unwrap().clear();

    // It asks for permission again.
    home.cloud.remove(false).await.unwrap();
    home.give().await;
    let server = home.ended().await;
    assert_eq!((server.state, server.leftover), (Shown::None, false));
    assert_eq!(
        home.steps(),
        [Step::Browser, Step::Account, Step::GivingBack]
    );
    let delete = of("DELETE", ONE, "scripts/ymd-rooms");
    let scripts = of("GET", ONE, "scripts");
    let whats = [TOKEN.into(), scripts.clone(), delete.clone(), REVOKE.into()];
    assert_eq!(home.cloudflare.whats(), whats);
    assert_eq!(home.cloudflare.asked_for(&delete)[0].query, "force=true");
    let left = home.cloudflare.has(ONE).scripts;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].name, "my-page");
    assert_eq!(home.env.store.json(), None);
    let missing = Some(ErrorCode::RoomServerMissing);
    assert_eq!(code(home.cloud.server().await), missing);
    assert_eq!(code(home.cloud.remove(false).await), missing);

    // The person deleted it in Cloudflare, before or just now: ymd forgets it.
    let gone = Reply::Error(404, 10007, "This Worker does not exist on your account.");
    for (what, reply, deletes) in [(&scripts, Reply::Raw(200, EMPTY), 1), (&delete, gone, 2)] {
        home.make().await;
        home.cloudflare.next(what, reply);
        home.cloud.remove(false).await.unwrap();
        home.give().await;
        assert_eq!(home.ended().await.state, Shown::None);
        assert_eq!(home.cloudflare.asked_for(&delete).len(), deletes);
        assert_eq!(home.env.store.json(), None);
    }
}

const EMPTY: &str = r#"{"success":true,"errors":[],"messages":[],"result":[]}"#;

fn scripts_reply() -> String {
    of("GET", ONE, "scripts")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removal_that_fails_keeps_the_server() {
    let home = Home::signs_in();
    home.make().await;
    let delete = of("DELETE", ONE, "scripts/ymd-rooms");
    let failed = Reply::Error(400, 10064, "still in use");
    home.cloudflare.next(&delete, failed);
    home.cloud.remove(false).await.unwrap();
    home.give().await;
    let server = home.ended().await;
    assert_eq!(failure(&server), ErrorCode::CloudflareFailed);
    assert!(home.cloud.server().await.is_ok());
    // What went wrong is forgotten once the person says so, and the server is there.
    home.cloud.cancel();
    assert_eq!(home.status().await.state, ready());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_server_is_brought_up_to_date() {
    let home = Home::signs_in();
    home.make().await;
    let key = home.env.store.key().unwrap();
    let mut older = home.env.store.json().unwrap();
    older["version"] = json!(0);
    *home.env.store.kept.lock().unwrap() = Some(older.to_string());
    let connections = home.cloudflare.connections();

    // It knows without asking anybody.
    let home = home.reopened();
    let outdated = Shown::Ready {
        name: HOST.into(),
        outdated: true,
    };
    assert_eq!(home.status().await.state, outdated);
    assert_eq!(home.cloudflare.connections(), connections);

    let upload = of("PUT", ONE, "scripts/ymd-rooms");
    home.cloudflare
        .next(&upload, Reply::Error(400, 10021, "no"));
    let server = home.make().await;
    assert_eq!(failure(&server), ErrorCode::CloudflareFailed);
    // The one there was goes on, with its key.
    let old = home.cloud.server().await.unwrap();
    assert_eq!(old.key.secret(), key);
    assert_eq!(home.cloudflare.has(ONE).scripts[0].key.as_ref(), Some(&key));
    home.cloud.cancel();
    assert_eq!(home.status().await.state, outdated);

    // One that does not get to its end has changed the server, and the key still opens it.
    let on = of("POST", ONE, "scripts/ymd-rooms/subdomain");
    home.cloudflare.next(&on, Reply::Error(400, 10064, "no"));
    failure(&home.make().await);
    assert_eq!(home.cloudflare.has(ONE).scripts[0].key.as_ref(), Some(&key));
    assert_eq!(home.env.store.key().as_ref(), Some(&key));

    assert_eq!(home.make().await.state, ready());
    assert_eq!(home.env.store.json().unwrap()["version"], json!(1));
    assert_eq!(home.reopened().status().await.state, ready());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_half_made_server_is_mended() {
    let short = Pace {
        start: Duration::from_millis(300),
        ..pace()
    };
    let home = Home::with(true, short);
    // It is put there, and nobody can reach it.
    home.cloudflare
        .always(HELLO, Some(Reply::Raw(530, "error code: 1016")));
    let server = home.make().await;
    let Shown::Failed { error, .. } = server.state else {
        panic!("{:?}", server.state);
    };
    assert_eq!(error.code, ErrorCode::CloudflareFailed);
    assert!(error.detail.contains("does not answer yet"), "{error:?}");
    assert_eq!(home.cloudflare.has(ONE).scripts.len(), 1);
    // Nobody keeps the key of one that did not answer.
    assert_eq!(home.env.store.json(), None);
    let missing = Some(ErrorCode::RoomServerMissing);
    assert_eq!(code(home.cloud.server().await), missing);

    home.cloudflare.always(HELLO, None);
    let home = home.reopened();
    assert_eq!(home.make().await.state, ready());
    let its = home.cloudflare.has(ONE).scripts;
    assert_eq!(its.len(), 1);
    assert_eq!(its[0].key, home.env.store.key());

    // One of ymd whose rooms Cloudflare does not know yet.
    let home = Home::signs_in();
    let half = Script {
        name: "ymd-rooms".into(),
        tags: vec!["ymd".into()],
        ..Script::default()
    };
    home.cloudflare.put(ONE, half);
    assert_eq!(home.make().await.state, ready());

    // The answer to the upload is lost: what arrived is told apart from what did not.
    let home = Home::signs_in();
    let upload = of("PUT", ONE, "scripts/ymd-rooms");
    home.cloudflare.next(&upload, Reply::Silence);
    assert_eq!(home.make().await.state, ready());
    let uploads = home.cloudflare.asked_for(&upload);
    let new: Vec<bool> = uploads
        .iter()
        .map(|asked| asked.parts()[0].2.contains("new_sqlite_classes"))
        .collect();
    assert_eq!(new, [true, false]);
    assert_eq!(
        home.cloudflare.has(ONE).scripts[0].key,
        home.env.store.key()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_connects_by_itself() {
    for home in [Home::signs_in(), Home::by_hand()] {
        home.copy(MADE);
        assert_eq!(home.env.store.looks.load(Ordering::SeqCst), 0);
        assert_eq!(home.status().await.state, Shown::None);
        let missing = Some(ErrorCode::RoomServerMissing);
        assert_eq!(code(home.cloud.server().await), missing);
        assert_eq!(code(home.cloud.remove(false).await), missing);
        home.cloud.cancel();
        home.cloud.shutdown().await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(home.cloudflare.connections(), 0);
        assert_eq!(home.env.pages.lock().unwrap().len(), 0);
        assert_eq!(home.env.looks.load(Ordering::SeqCst), 0);
        // It asks the keychain once.
        assert_eq!(home.env.store.looks.load(Ordering::SeqCst), 1);

        // Nor does it go on once it is done.
        home.make().await;
        let connections = home.cloudflare.connections();
        let looks = home.env.looks.load(Ordering::SeqCst);
        home.status().await;
        home.cloud.server().await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(home.cloudflare.connections(), connections);
        assert_eq!(home.env.looks.load(Ordering::SeqCst), looks);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_permission_is_taken_from_the_clipboard() {
    let home = Home::by_hand();
    home.copy("https://www.youtube.com/watch?v=jNQXAC9IVRw");
    home.cloud.make(None, false).await.unwrap();
    let page = home.page().await;
    assert!(page.starts_with(&format!("{KEYS_PAGE}?permissionGroupKeys=")));
    until(|| async { (home.env.looks.load(Ordering::SeqCst) > 3).then_some(()) }).await;
    // Anything else that is copied stays there, and nobody is told of it.
    let copied = home.env.clipboard.lock().unwrap().clone();
    assert!(copied.is_some_and(|text| text.contains("youtube")));
    assert_eq!(home.cloudflare.connections(), 0);

    home.copy(&format!(" {MADE}\n"));
    assert_eq!(home.ended().await.state, ready());
    assert_eq!(*home.env.clipboard.lock().unwrap(), None);
    let used = home.cloudflare.asked_for(VERIFY)[0].permission.clone();
    assert_eq!(used.as_deref(), Some(MADE));

    // One that Cloudflare does not know, and one that is not in use any more.
    let old = r#"{"success":true,"errors":[],"messages":[],"result":{"status":"expired"}}"#;
    let unknown = Reply::Error(401, 1000, "Invalid API Token");
    for reply in [unknown, Reply::Raw(200, old)] {
        home.cloudflare.next(VERIFY, reply);
        let server = home.make().await;
        assert_eq!(failure(&server), ErrorCode::CloudflarePermission);
    }

    // And nobody waits for ever.
    let short = Pace {
        by_hand: Duration::from_millis(50),
        ..pace()
    };
    let home = Home::with(false, short);
    home.cloud.make(None, false).await.unwrap();
    let server = home.ended().await;
    assert_eq!(failure(&server), ErrorCode::CloudflareDenied);
    assert!(!server.leftover);
}

/// Not every computer lets a program read the clipboard.
#[tokio::test(flavor = "multi_thread")]
async fn a_permission_can_be_pasted() {
    // The clipboard is looked at much later.
    let slow = Pace {
        poll: Duration::from_secs(5),
        ..pace()
    };
    let home = Home::with(false, slow);
    let early = home.cloud.paste(MADE);
    assert_eq!(code(early), Some(ErrorCode::Unknown), "nobody waits for it");
    home.cloud.make(None, false).await.unwrap();
    home.page().await;
    let other = home.cloud.paste("hunter2");
    assert_eq!(code(other), Some(ErrorCode::CloudflarePermission));
    home.copy(MADE);
    home.cloud.paste(&format!("{MADE}\n")).unwrap();
    let server = home.ended().await;
    assert_eq!((server.state, server.leftover), (ready(), true));
    let used = home.cloudflare.asked_for(VERIFY)[0].permission.clone();
    assert_eq!(used.as_deref(), Some(MADE));
    // It does not stay where it came from.
    assert_eq!(*home.env.clipboard.lock().unwrap(), None);
}

/// For who does not want to sign in from ymd, or cannot.
#[tokio::test(flavor = "multi_thread")]
async fn the_permission_can_be_made_by_hand_although_there_is_a_button() {
    let home = Home::signs_in();
    home.cloud.make(None, true).await.unwrap();
    let page = home.page().await;
    assert!(page.starts_with(KEYS_PAGE), "{page}");
    let server = home.status().await;
    let step = Step::Token;
    assert_eq!(server.state, Shown::Making { step });
    assert_eq!((server.signs_in, server.by_hand), (true, true));
    home.copy(MADE);
    let server = home.ended().await;
    assert_eq!((server.state, server.by_hand), (ready(), true));
    assert_eq!(home.cloudflare.asked_for(TOKEN).len(), 0);
    assert_eq!(home.cloudflare.revoked().len(), 0);

    // The other way does not take what is copied.
    home.copy(MADE);
    let looks = home.env.looks.load(Ordering::SeqCst);
    home.cloud.make(None, false).await.unwrap();
    home.page().await;
    let step = Step::Browser;
    assert_eq!(home.status().await.state, Shown::Making { step });
    assert!(home.cloud.paste(MADE).is_err());
    home.give().await;
    assert_eq!(home.ended().await.state, ready());
    assert_eq!(home.env.looks.load(Ordering::SeqCst), looks);

    // Without the one that is still copied, which would be taken at once.
    home.env.clear_clipboard();
    home.cloud.remove(true).await.unwrap();
    assert!(home.page().await.starts_with(KEYS_PAGE));
    home.cloud.paste(MADE).unwrap();
    assert_eq!(home.ended().await.state, Shown::None);
}

#[tokio::test(flavor = "multi_thread")]
async fn another_server_with_its_name_is_not_touched() {
    let home = Home::signs_in();
    let other = Script {
        name: "ymd-rooms".into(),
        tags: vec!["ymd-other".into()],
        key: Some("its own".into()),
        ..Script::default()
    };
    home.cloudflare.put(ONE, other);
    let server = home.make().await;
    assert_eq!(failure(&server), ErrorCode::CloudflareNameTaken);
    let upload = of("PUT", ONE, "scripts/ymd-rooms");
    assert_eq!(home.cloudflare.asked_for(&upload).len(), 0);
    let left = home.cloudflare.has(ONE).scripts;
    assert_eq!(left[0].key.as_deref(), Some("its own"));

    // Nor when it is taken away: somebody put it in the place of the one ymd had.
    let home = Home::signs_in();
    home.make().await;
    let theirs = r#"{"success":true,"result":[{"id":"ymd-rooms","tags":null}]}"#;
    home.cloudflare
        .next(&scripts_reply(), Reply::Raw(200, theirs));
    home.cloud.remove(false).await.unwrap();
    home.give().await;
    let server = home.ended().await;
    assert_eq!(failure(&server), ErrorCode::CloudflareNameTaken);
    assert_eq!(home.cloudflare.has(ONE).scripts.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn with_several_accounts_the_person_chooses() {
    let home = Home::signs_in();
    home.cloudflare.account(TWO, "Beto", Some("beto"));
    home.cloud.make(None, false).await.unwrap();
    home.give().await;
    let asks = until(|| async {
        let status = home.status().await;
        (!status.accounts.is_empty()).then_some(status)
    })
    .await;
    assert_eq!(asks.state, Shown::Making { step: Step::Choice });
    let account = |id: &str, name: &str| RoomAccount {
        id: id.into(),
        name: name.into(),
    };
    assert_eq!(asks.accounts, [account(ONE, "Ana"), account(TWO, "Beto")]);
    assert_eq!(asks.account, None);
    // Asking again changes nothing, and it has to be one of them.
    home.cloud.make(None, false).await.unwrap();
    assert!(home.cloud.make(Some("3".into()), false).await.is_err());
    home.cloud.make(Some(TWO.into()), false).await.unwrap();
    let server = home.ended().await;
    let name = "ymd-rooms.beto.workers.dev".into();
    let there = Shown::Ready {
        name,
        outdated: false,
    };
    assert_eq!(server.state, there);
    assert_eq!(server.accounts, []);
    assert_eq!(home.cloudflare.has(ONE).scripts.len(), 0);

    // The next time it goes where it was, without asking.
    assert_eq!(home.make().await.state, there);
    // Also if it is told another one: there are never two.
    home.cloud.make(Some(ONE.into()), false).await.unwrap();
    home.give().await;
    assert_eq!(home.ended().await.state, there);
    assert_eq!(home.cloudflare.has(ONE).scripts.len(), 0);
    assert_eq!(home.cloudflare.has(TWO).scripts.len(), 1);
}

/// F8: a server is not left working in an account while ymd forgets its key.
#[tokio::test(flavor = "multi_thread")]
async fn the_server_of_another_account_is_not_left_behind() {
    let home = Home::signs_in();
    assert_eq!(home.make().await.state, ready());
    let kept = home.env.store.json();
    // The permission is for another account, and only for it.
    let accounts = json!([{ "id": TWO, "name": "Beto", "type": "standard" }]);
    let body = json!({ "success": true, "errors": [], "messages": [], "result": accounts });
    home.cloudflare.account(TWO, "Beto", Some("beto"));
    let only = || Reply::Raw(200, body.to_string().leak());
    home.cloudflare.next("GET /accounts", only());
    let server = home.make().await;
    assert_eq!(failure(&server), ErrorCode::CloudflarePermission);
    assert_eq!(home.env.store.json(), kept);
    assert_eq!(home.cloudflare.has(TWO).scripts.len(), 0);
    // Nor if there is no answer.
    home.cloudflare.next("GET /accounts", only());
    home.cloudflare.next(HELLO, Reply::Raw(503, ""));
    let server = home.make().await;
    assert_eq!(failure(&server), ErrorCode::CloudflarePermission);
    // Once it is not there, ymd leaves nothing behind.
    home.cloudflare.next("GET /accounts", only());
    home.cloudflare
        .next(HELLO, Reply::Raw(404, "error code: 1042"));
    let name = "ymd-rooms.beto.workers.dev".into();
    let outdated = false;
    assert_eq!(home.make().await.state, Shown::Ready { name, outdated });
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_without_a_name_gets_one() {
    let home = Home::signs_in();
    home.cloudflare.no_accounts();
    home.cloudflare.account(ONE, "Ana", None);
    // The first one it thinks of is of somebody else.
    home.cloudflare.names_taken(1);
    let name = of("PUT", ONE, "subdomain");
    let page = {
        home.cloud.make(None, false).await.unwrap();
        home.give().await;
        home.asked(&name, 2).await;
        home.cloudflare.has(ONE).subdomain.unwrap()
    };
    let letters = page.strip_prefix("ymd-").unwrap();
    assert_eq!(letters.len(), 8);
    assert!(letters.bytes().all(|b| b.is_ascii_lowercase()));
    let server = home.ended().await;
    let host = format!("ymd-rooms.{page}.workers.dev");
    let there = Shown::Ready {
        name: host,
        outdated: false,
    };
    assert_eq!(server.state, there);

    let home = Home::signs_in();
    home.cloudflare.no_accounts();
    home.cloudflare.account(ONE, "Ana", None);
    home.cloudflare.names_taken(100);
    assert_eq!(
        failure(&home.make().await),
        ErrorCode::CloudflareFailed,
        "it does not try for ever"
    );
}

/// Who asks for a name before it is known is told for a long time that it does not exist.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_name_is_not_looked_for_too_soon() {
    let settle = Duration::from_millis(1500);
    let home = Home::with(true, Pace { settle, ..pace() });
    // One that is there already is looked for at once.
    assert_eq!(home.make().await.state, ready());
    let at = |what: &str| home.cloudflare.asked_for(what)[0].at;
    let on = of("POST", ONE, "scripts/ymd-rooms/subdomain");
    assert!(at(HELLO) - at(&on) < settle);

    let home = Home::with(true, Pace { settle, ..pace() });
    home.cloudflare.no_accounts();
    home.cloudflare.account(ONE, "Ana", None);
    assert!(matches!(home.make().await.state, Shown::Ready { .. }));
    let name = home.cloudflare.has(ONE).subdomain.unwrap();
    let hello = format!("GET /ymd-rooms.{name}.workers.dev/v1");
    let at = |what: &str| home.cloudflare.asked_for(what)[0].at;
    // The clock starts when the answer comes, which is later.
    assert!(at(&hello) - at(&of("PUT", ONE, "subdomain")) >= settle);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_cloudflare_refuses_is_told_apart() {
    let subdomain = of("GET", ONE, "subdomain");
    let upload = of("PUT", ONE, "scripts/ymd-rooms");
    let on = of("POST", ONE, "scripts/ymd-rooms/subdomain");
    let email = Reply::Error(403, 10034, "You need to verify your email address");
    let small = Reply::Error(403, 10000, "Authentication error");
    let other = Reply::Error(403, 9109, "Unauthorized to access requested resource");
    let html = Reply::Raw(400, "<html>");
    let none = Reply::Raw(200, EMPTY);
    use ErrorCode::{
        CloudflareEmail as Email, CloudflareFailed as Failed, CloudflarePermission as Unfit,
    };
    for (what, reply, code, at) in [
        (upload.as_str(), email.clone(), Email, Step::Upload),
        (&subdomain, email, Email, Step::Address),
        (ACCOUNTS, small.clone(), Unfit, Step::Account),
        (ACCOUNTS, none, Unfit, Step::Account),
        (&subdomain, small.clone(), Unfit, Step::Address),
        (&scripts_reply(), other, Unfit, Step::Upload),
        (&upload, small, Unfit, Step::Upload),
        (&on, html, Failed, Step::Starting),
        (ACCOUNTS, Reply::Raw(200, "[]"), Failed, Step::Account),
    ] {
        let home = Home::signs_in();
        home.cloudflare.next(what, reply.clone());
        let server = home.make().await;
        assert_eq!(failure(&server), code, "{what} {reply:?}");
        // What went well until then is still told.
        let Shown::Failed { step, .. } = server.state else {
            unreachable!();
        };
        assert_eq!(step, at, "{what}");
        let account = server.account.map(|account| account.name);
        let known = at != Step::Account;
        assert_eq!(account, known.then(|| "Ana".into()), "{what}");
        let known = known && at != Step::Address;
        assert_eq!(server.address, known.then(|| HOST.into()), "{what}");
        assert_eq!(home.cloudflare.revoked().len(), 1, "{what}");
        assert_eq!(home.env.store.json(), None, "{what}");
        // The next time it goes well, and there is nothing else to tell.
        let server = home.make().await;
        assert_eq!(server.state, ready(), "{what}");
        assert_eq!((server.account, server.address), (None, None));
        // Nor was there when it began.
        for told in home.env.told.lock().unwrap().iter() {
            let step = Step::Browser;
            if told.state == (Shown::Making { step }) {
                assert_eq!((&told.account, &told.address), (&None, &None));
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_way_to_cloudflare_it_says_so() {
    let home = Home::signs_in();
    home.cloudflare.always(ACCOUNTS, Some(Reply::Silence));
    let server = home.make().await;
    assert_eq!(failure(&server), ErrorCode::CloudflareUnreachable);
    assert_eq!(home.cloudflare.asked_for(ACCOUNTS).len(), 3);
    // The number of the account is in the addresses, and no address is told.
    home.cloudflare.always(ACCOUNTS, None);
    let name = of("GET", ONE, "subdomain");
    home.cloudflare.always(&name, Some(Reply::Silence));
    let Shown::Failed { error, .. } = home.make().await.state else {
        panic!("it did not fail");
    };
    assert_eq!(error.code, ErrorCode::CloudflareUnreachable);
    assert!(!error.detail.contains(ONE), "{error:?}");
    assert!(!error.detail.contains("127.0.0.1"), "{error:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn it_asks_again_when_cloudflare_is_not_well() {
    let home = Home::signs_in();
    let steps = [
        ACCOUNTS.to_owned(),
        of("GET", ONE, "subdomain"),
        scripts_reply(),
        of("PUT", ONE, "scripts/ymd-rooms"),
        of("POST", ONE, "scripts/ymd-rooms/subdomain"),
        HELLO.to_owned(),
    ];
    for what in &steps {
        home.cloudflare
            .next(what, Reply::Error(500, 10013, "An unknown error"));
        home.cloudflare.next(what, Reply::Raw(502, "<html>"));
    }
    assert_eq!(home.make().await.state, ready());
    // But not for ever.
    home.cloudflare.always(ACCOUNTS, Some(Reply::Raw(502, "")));
    let before = home.cloudflare.asked_for(ACCOUNTS).len();
    let server = home.make().await;
    assert_eq!(failure(&server), ErrorCode::CloudflareFailed);
    assert_eq!(home.cloudflare.asked_for(ACCOUNTS).len(), before + 3);
}

/// The account has nothing left for today: Cloudflare says it instead of the server, so it is there.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_ran_out_of_its_day_is_there() {
    let home = Home::signs_in();
    let limit = Reply::Raw(429, "error code: 1027");
    home.cloudflare.always(HELLO, Some(limit));
    assert_eq!(home.make().await.state, ready());
    // What the server itself answers has no page.
    let home = Home::signs_in();
    home.cloudflare.always(HELLO, Some(Reply::Raw(429, "")));
    assert_eq!(home.make().await.state, ready());
}

#[tokio::test(flavor = "multi_thread")]
async fn it_can_be_canceled_in_every_step() {
    let steps = [
        (ACCOUNTS.to_owned(), Step::Account),
        (of("GET", ONE, "subdomain"), Step::Address),
        (scripts_reply(), Step::Upload),
        (of("PUT", ONE, "scripts/ymd-rooms"), Step::Upload),
        (
            of("POST", ONE, "scripts/ymd-rooms/subdomain"),
            Step::Starting,
        ),
        (HELLO.to_owned(), Step::Starting),
    ];
    for (what, step) in steps {
        let home = Home::signs_in();
        home.cloudflare.next(&what, Reply::Hold);
        home.cloud.make(None, false).await.unwrap();
        home.give().await;
        home.asked(&what, 1).await;
        assert_eq!(home.status().await.state, Shown::Making { step }, "{what}");
        home.cloud.cancel();
        let server = home.ended().await;
        assert_eq!(server.state, Shown::None, "{what}");
        assert!(!server.leftover, "{what}");
        // The permission does not stay behind.
        assert_eq!(home.cloudflare.revoked().len(), 1, "{what}");
        assert_eq!(home.env.store.json(), None, "{what}");
        assert_eq!(home.make().await.state, ready(), "{what}");
    }

    // Before there is a permission, there is nothing to give back.
    for home in [Home::signs_in(), Home::by_hand()] {
        home.cloud.make(None, false).await.unwrap();
        let page = home.page().await;
        home.cloud.cancel();
        let server = home.ended().await;
        assert_eq!((server.state, server.leftover), (Shown::None, false));
        assert_eq!(home.cloudflare.connections(), 0);
        let looks = home.env.looks.load(Ordering::SeqCst);
        home.copy(MADE);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(home.env.looks.load(Ordering::SeqCst), looks);
        if home.signs_in {
            let back = url::Url::parse(&home.cloudflare.agree(&page)).unwrap();
            let back = format!("127.0.0.1:{}", back.port().unwrap());
            assert!(TcpStream::connect(back).is_err());
        }
    }

    // While the person thinks which account it is.
    let home = Home::by_hand();
    home.cloudflare.account(TWO, "Beto", Some("beto"));
    home.cloud.make(None, false).await.unwrap();
    home.give().await;
    until(|| async { (!home.status().await.accounts.is_empty()).then_some(()) }).await;
    home.cloud.cancel();
    let server = home.ended().await;
    assert_eq!((server.state, server.leftover), (Shown::None, true));
    assert_eq!(server.accounts, []);

    // While the code is changed for a permission: there is one, and it is given back.
    let home = Home::signs_in();
    home.cloud.make(None, false).await.unwrap();
    let good = home.cloudflare.agree(&home.page().await);
    go(&good);
    home.cloud.cancel();
    assert_eq!(home.ended().await.state, Shown::None);
    let given = home.cloudflare.asked_for(TOKEN).len();
    assert_eq!(home.cloudflare.revoked().len(), given);
}

/// The one that was stopped may still be giving its permission back.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_cancel_another_can_begin_at_once() {
    let home = Home::signs_in();
    home.cloudflare.next(ACCOUNTS, Reply::Hold);
    home.cloud.make(None, false).await.unwrap();
    home.give().await;
    home.asked(ACCOUNTS, 1).await;
    home.cloud.cancel();
    home.cloud.make(None, false).await.unwrap();
    assert_eq!(home.cloudflare.revoked().len(), 1);
    home.give().await;
    assert_eq!(home.ended().await.state, ready());
    assert_eq!(home.cloudflare.revoked().len(), 2);
    // Nothing is left as if it were still going.
    home.cloud.shutdown().await;
    assert_eq!(home.status().await.state, ready());
}

/// What was done in Cloudflare cannot be stopped any more: the window and the keychain say the same.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_done_already_is_not_canceled() {
    let home = Home::signs_in();
    let cancel_while_it_is_kept = || async {
        home.give().await;
        until(|| async { home.env.store.changing.load(Ordering::SeqCst).then_some(()) }).await;
        home.cloud.cancel();
        // For a cancel that is heard at once to be seen.
        tokio::time::sleep(Duration::from_millis(50)).await;
        home.env.store.slow.store(false, Ordering::SeqCst);
        home.ended().await.state
    };
    home.env.store.slow.store(true, Ordering::SeqCst);
    home.cloud.make(None, false).await.unwrap();
    assert_eq!(cancel_while_it_is_kept().await, ready());
    assert!(home.env.store.json().is_some());

    home.env.store.slow.store(true, Ordering::SeqCst);
    home.cloud.remove(false).await.unwrap();
    assert_eq!(cancel_while_it_is_kept().await, Shown::None);
    assert_eq!(home.env.store.json(), None);
    assert_eq!(home.cloudflare.revoked().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_browser_it_says_so() {
    let home = Home::signs_in();
    home.env.no_browser.store(true, Ordering::SeqCst);
    home.cloud.make(None, false).await.unwrap();
    let server = home.ended().await;
    assert_eq!(failure(&server), ErrorCode::CloudflareFailed);
    // The page has the number of the request.
    let told = serde_json::to_string(&server).unwrap();
    assert!(!told.contains("http"), "{told}");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_keychain_it_lasts_until_ymd_closes() {
    let home = Home::signs_in();
    home.env.store.locked.store(true, Ordering::SeqCst);
    assert_eq!(home.status().await.state, Shown::None);
    assert_eq!(home.make().await.state, ready());
    assert!(home.cloud.server().await.is_ok());
    let first = home.cloudflare.has(ONE).scripts[0].key.clone();
    let home = home.reopened();
    assert_eq!(home.status().await.state, Shown::None);
    // Once it is open, the server is put there again, with a key that is kept.
    home.env.store.locked.store(false, Ordering::SeqCst);
    assert_eq!(home.make().await.state, ready());
    let second = home.cloudflare.has(ONE).scripts[0].key.clone();
    assert_ne!(first, second);
    assert_eq!(home.env.store.key(), second);
}

/// What the window reads.
#[test]
fn the_window_understands_it() {
    let account = RoomAccount {
        id: ONE.into(),
        name: "Ana".into(),
    };
    let server = RoomServer {
        state: Shown::Making { step: Step::Choice },
        signs_in: true,
        by_hand: false,
        accounts: vec![account.clone()],
        account: Some(account),
        address: Some(HOST.into()),
        page: Some(KEYS_PAGE.into()),
        leftover: false,
    };
    assert_eq!(
        serde_json::to_value(&server).unwrap(),
        json!({
            "state": { "kind": "making", "step": "choice" },
            "signsIn": true,
            "byHand": false,
            "accounts": [{ "id": ONE, "name": "Ana" }],
            "account": { "id": ONE, "name": "Ana" },
            "address": HOST,
            "page": KEYS_PAGE,
            "leftover": false,
        })
    );
    assert_eq!(
        serde_json::to_value(ready()).unwrap(),
        json!({ "kind": "ready", "name": HOST, "outdated": false })
    );
    let failed = Shown::Failed {
        step: Step::GivingBack,
        error: JobError {
            code: ErrorCode::CloudflareNameTaken,
            detail: "why".into(),
        },
    };
    assert_eq!(
        serde_json::to_value(failed).unwrap(),
        json!({
            "kind": "failed",
            "step": "giving_back",
            "error": { "code": "cloudflare_name_taken", "detail": "why" },
        })
    );
}
