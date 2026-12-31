//! A Cloudflare for tests: speaks enough HTTP to answer what ymd asks its API, its sign-in and the
//! servers it has, and remembers what it was asked. Everything goes well unless it is told
//! otherwise.
//!
//! It is as strict as the real one with what ymd could get wrong: the header with the permission,
//! the migrations of a server and the code of a sign-in.

use base64::prelude::{Engine as _, BASE64_URL_SAFE_NO_PAD};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What it does with a request, instead of what it should.
#[derive(Debug, Clone)]
pub enum Reply {
    /// The status, and the number and the text of the error.
    Error(u16, u32, &'static str),
    /// The status and the body.
    Raw(u16, &'static str),
    /// Does what it should, and closes the connection without saying so.
    Silence,
    /// Says nothing until whoever asked leaves.
    Hold,
}

/// Something it was asked for.
#[derive(Debug, Clone)]
pub struct Asked {
    /// `PUT /accounts/<account>/workers/subdomain`, without what goes after a `?`.
    pub what: String,
    pub query: String,
    /// What came in the header of the permission.
    pub permission: Option<String>,
    pub body: Vec<u8>,
    pub kind: String,
    pub at: Instant,
}

impl Asked {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }

    /// A field of a form.
    pub fn field(&self, name: &str) -> Option<String> {
        let mut all = url::form_urlencoded::parse(&self.body);
        all.find(|(n, _)| n == name).map(|(_, v)| v.into_owned())
    }

    /// The parts of a multipart body: the name, what is said of it, and the text.
    pub fn parts(&self) -> Vec<(String, String, String)> {
        let boundary = self.kind.strip_prefix("multipart/form-data; boundary=");
        let mark = format!("--{}", boundary.expect("it has parts"));
        let body = String::from_utf8(self.body.clone()).unwrap();
        let parts = body.split(&mark).filter_map(|part| {
            let (head, text) = part.split_once("\r\n\r\n")?;
            let (_, name) = head.split_once("name=\"")?;
            let name = name.split('"').next()?.to_owned();
            Some((name, head.to_owned(), text.trim_end_matches("\r\n").into()))
        });
        parts.collect()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Script {
    pub name: String,
    pub tags: Vec<String>,
    pub migration: Option<String>,
    pub key: Option<String>,
    /// It has an address.
    pub on: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub subdomain: Option<String>,
    pub scripts: Vec<Script>,
}

#[derive(Default)]
struct State {
    asked: Vec<Asked>,
    connections: usize,
    accounts: Vec<Account>,
    /// The ones it takes, and the ones that were taken away.
    permissions: HashSet<String>,
    revoked: Vec<String>,
    replies: HashMap<String, VecDeque<Reply>>,
    always: HashMap<String, Reply>,
    /// Names that other people have.
    taken: usize,
    /// The code of each sign-in, with its challenge and its address.
    codes: HashMap<String, (String, String)>,
}

#[derive(Clone)]
pub struct Cloudflare {
    pub url: String,
    state: Arc<Mutex<State>>,
}

impl Cloudflare {
    /// With one account, that has a name for its servers and none of them.
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let me = Self {
            url: format!("http://{}", listener.local_addr().unwrap()),
            state: Arc::default(),
        };
        me.account(ONE, "Ana", Some("ana"));
        let server = me.clone();
        std::thread::spawn(move || {
            for connection in listener.incoming().flatten() {
                let server = server.clone();
                server.state.lock().unwrap().connections += 1;
                // An error is a client that left.
                std::thread::spawn(move || {
                    let _ = server.attend(connection);
                });
            }
        });
        me
    }

    pub fn account(&self, id: &str, name: &str, subdomain: Option<&str>) {
        let account = Account {
            id: id.into(),
            name: name.into(),
            subdomain: subdomain.map(Into::into),
            scripts: Vec::new(),
        };
        self.change(|state| state.accounts.push(account));
    }

    pub fn no_accounts(&self) {
        self.change(|state| state.accounts.clear());
    }

    pub fn allow(&self, permission: &str) {
        self.change(|state| state.permissions.insert(permission.into()));
    }

    /// The next time it is asked for `what`, it does this.
    pub fn next(&self, what: &str, reply: Reply) {
        self.change(|state| {
            let replies = state.replies.entry(what.into()).or_default();
            replies.push_back(reply);
        });
    }

    /// From now on, or until it is `None`.
    pub fn always(&self, what: &str, reply: Option<Reply>) {
        self.change(|state| match reply {
            Some(reply) => state.always.insert(what.into(), reply),
            None => state.always.remove(what),
        });
    }

    /// The next names that it is asked for are of somebody else.
    pub fn names_taken(&self, many: usize) {
        self.change(|state| state.taken = many);
    }

    pub fn put(&self, account: &str, script: Script) {
        self.change(|state| find(state, account).unwrap().scripts.push(script));
    }

    pub fn has(&self, account: &str) -> Account {
        self.change(|state| find(state, account).unwrap().clone())
    }

    pub fn asked(&self) -> Vec<Asked> {
        self.change(|state| state.asked.clone())
    }

    /// Only what, in order.
    pub fn whats(&self) -> Vec<String> {
        self.asked().into_iter().map(|a| a.what).collect()
    }

    pub fn asked_for(&self, what: &str) -> Vec<Asked> {
        let mut asked = self.asked();
        asked.retain(|a| a.what == what);
        asked
    }

    pub fn forget_asked(&self) {
        self.change(|state| state.asked.clear());
    }

    pub fn revoked(&self) -> Vec<String> {
        self.change(|state| state.revoked.clone())
    }

    /// How many ever came in.
    pub fn connections(&self) -> usize {
        self.change(|state| state.connections)
    }

    /// The person agrees in the page ymd opened: the address the browser goes to next.
    pub fn agree(&self, page: &str) -> String {
        let page = url::Url::parse(page).unwrap();
        let said: HashMap<String, String> = page.query_pairs().into_owned().collect();
        assert_eq!(said["response_type"], "code");
        assert_eq!(said["code_challenge_method"], "S256");
        let mut back = url::Url::parse(&said["redirect_uri"]).unwrap();
        let code = self.change(|state| {
            let code = format!("code-{}", state.codes.len());
            let its = (said["code_challenge"].clone(), said["redirect_uri"].clone());
            state.codes.insert(code.clone(), its);
            code
        });
        back.query_pairs_mut()
            .append_pair("code", &code)
            .append_pair("state", &said["state"]);
        back.into()
    }

    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        change(&mut self.state.lock().unwrap())
    }

    fn attend(&self, connection: TcpStream) -> std::io::Result<()> {
        let mut reader = BufReader::new(connection.try_clone()?);
        let mut writer = connection;
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let mut first = line.split(' ');
        let (method, target) = (first.next().unwrap(), first.next().unwrap_or_default());
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let what = format!("{method} {path}");
        let (mut length, mut kind, mut permission) = (0, String::new(), None);
        loop {
            let mut header = String::new();
            reader.read_line(&mut header)?;
            let Some((name, value)) = header.trim().split_once(": ") else {
                break;
            };
            match name.to_ascii_lowercase().as_str() {
                "content-length" => length = value.parse().unwrap(),
                "content-type" => kind = value.to_owned(),
                "authorization" => permission = value.strip_prefix("Bearer ").map(String::from),
                _ => {}
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body)?;
        let asked = Asked {
            what: what.clone(),
            query: query.to_owned(),
            permission,
            body,
            kind,
            at: Instant::now(),
        };
        let reply = self.change(|state| {
            state.asked.push(asked.clone());
            let next = state.replies.get_mut(&what).and_then(VecDeque::pop_front);
            match next.or_else(|| state.always.get(&what).cloned()) {
                // Now, and not later: who sees that it was asked also sees what came of it.
                None => Ok(answer(state, &asked)),
                Some(Reply::Silence) => {
                    answer(state, &asked);
                    Err(Reply::Silence)
                }
                Some(other) => Err(other),
            }
        });
        let (status, answer) = match reply {
            Ok(done) => done,
            Err(Reply::Error(status, code, why)) => failed(status, code, why),
            Err(Reply::Raw(status, body)) => (status, body.to_owned()),
            Err(Reply::Hold) => {
                // Until it leaves.
                writer.set_read_timeout(Some(Duration::from_secs(30)))?;
                let _ = reader.read(&mut [0]);
                return Ok(());
            }
            Err(Reply::Silence) => return Ok(()),
        };
        write!(
            writer,
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{answer}",
            answer.len()
        )
    }
}

pub const ONE: &str = "11111111111111111111111111111111";
pub const TWO: &str = "22222222222222222222222222222222";

fn find<'a>(state: &'a mut State, id: &str) -> Option<&'a mut Account> {
    state.accounts.iter_mut().find(|account| account.id == id)
}

fn done(result: Value) -> (u16, String) {
    let answer = json!({ "success": true, "errors": [], "messages": [], "result": result });
    (200, answer.to_string())
}

fn failed(status: u16, code: u32, why: &str) -> (u16, String) {
    let errors = json!([{ "code": code, "message": why }]);
    let answer = json!({ "success": false, "errors": errors, "messages": [], "result": null });
    (status, answer.to_string())
}

fn answer(state: &mut State, asked: &Asked) -> (u16, String) {
    let (method, path) = asked.what.split_once(' ').unwrap();
    let path: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match (method, path.as_slice()) {
        ("POST", ["oauth2", "token"]) => return token(state, asked),
        ("POST", ["oauth2", "revoke"]) => {
            let its = asked.field("token").unwrap();
            state.permissions.remove(&its);
            state.revoked.push(its);
            return (200, String::new());
        }
        // A server: its address is the first part.
        ("GET", [host, "v1"]) if host.ends_with(".workers.dev") => return hello(state, host),
        _ => {}
    }
    let its = asked.permission.as_deref().unwrap_or_default();
    if !state.permissions.contains(its) {
        return failed(401, 1000, "Invalid API Token");
    }
    if let ("GET", ["user", "tokens", "verify"]) = (method, path.as_slice()) {
        return done(json!({ "id": "1", "status": "active" }));
    }
    if let ("GET", ["accounts"]) = (method, path.as_slice()) {
        let all = state.accounts.iter();
        let all = all.map(|a| json!({ "id": a.id, "name": a.name, "type": "standard" }));
        return done(all.collect());
    }
    let ["accounts", id, "workers", rest @ ..] = path.as_slice() else {
        return failed(404, 7003, "Could not route");
    };
    let taken = state.taken > 0;
    let Some(account) = find(state, id) else {
        return failed(403, 9109, "Unauthorized to access requested resource");
    };
    match (method, rest) {
        ("GET", ["subdomain"]) => match &account.subdomain {
            Some(name) => done(json!({ "subdomain": name })),
            None => failed(404, 10007, "workers.dev subdomain not found"),
        },
        ("PUT", ["subdomain"]) if taken => {
            state.taken -= 1;
            failed(409, 10031, "Subdomain is unavailable")
        }
        ("PUT", ["subdomain"]) => {
            let name = asked.json()["subdomain"].as_str().unwrap().to_owned();
            account.subdomain = Some(name.clone());
            done(json!({ "subdomain": name }))
        }
        ("GET", ["scripts"]) => {
            let all = account.scripts.iter().map(|s| {
                json!({ "id": s.name, "tags": s.tags, "migration_tag": s.migration, "etag": "x" })
            });
            done(all.collect())
        }
        ("PUT", ["scripts", name]) => upload(account, name, asked),
        ("POST", ["scripts", name, "subdomain"]) => {
            let Some(script) = account.scripts.iter_mut().find(|s| s.name == *name) else {
                return failed(404, 10007, "This Worker does not exist on your account.");
            };
            script.on = asked.json()["enabled"] == json!(true);
            done(json!({ "enabled": script.on, "previews_enabled": false }))
        }
        ("DELETE", ["scripts", name]) => {
            let before = account.scripts.len();
            account.scripts.retain(|s| s.name != *name);
            match account.scripts.len() < before {
                // The real one says nothing.
                true => (200, String::new()),
                false => failed(404, 10007, "This Worker does not exist on your account."),
            }
        }
        _ => failed(404, 7003, "Could not route"),
    }
}

fn upload(account: &mut Account, name: &str, asked: &Asked) -> (u16, String) {
    let parts = asked.parts();
    let (_, _, metadata) = parts.iter().find(|(n, ..)| n == "metadata").unwrap();
    let metadata: Value = serde_json::from_str(metadata).unwrap();
    let main = metadata["main_module"].as_str().unwrap();
    if !parts.iter().any(|(name, ..)| name == main) {
        return failed(400, 10021, "No such module");
    }
    let old = account.scripts.iter().find(|s| s.name == name).cloned();
    let before = old.as_ref().and_then(|s| s.migration.clone());
    let new = metadata["migrations"]["new_tag"].as_str().map(String::from);
    if new.is_some() && before.is_some() {
        return failed(412, 10079, "Migration tag precondition failed");
    }
    if new.is_none() && before.is_none() {
        return failed(400, 10061, "Cannot create binding for class Room");
    }
    let tags = metadata["tags"].as_array().cloned().unwrap_or_default();
    let bindings = metadata["bindings"].as_array().unwrap();
    let key = bindings.iter().find(|b| b["name"] == "HOST_KEY");
    account.scripts.retain(|s| s.name != name);
    account.scripts.push(Script {
        name: name.to_owned(),
        tags: tags.iter().map(|t| t.as_str().unwrap().into()).collect(),
        migration: new.or(before),
        key: key.map(|b| b["text"].as_str().unwrap().to_owned()),
        on: old.is_some_and(|s| s.on),
    });
    done(json!({ "id": name, "startup_time_ms": 1 }))
}

fn hello(state: &State, host: &str) -> (u16, String) {
    let there = state.accounts.iter().any(|account| {
        let name = account.subdomain.as_deref().unwrap_or_default();
        let its = |s: &Script| s.on && format!("{}.{name}.workers.dev", s.name) == host;
        account.scripts.iter().any(its)
    });
    match there {
        true => (200, json!({ "ymd": "rooms", "version": 1 }).to_string()),
        false => (404, "error code: 1042".into()),
    }
}

/// A code is good once, for who has what its challenge was made with.
fn token(state: &mut State, asked: &Asked) -> (u16, String) {
    let field = |name: &str| asked.field(name).unwrap_or_default();
    let refused = |why: &str| (400, json!({ "error": why }).to_string());
    if asked.kind != "application/x-www-form-urlencoded"
        || field("grant_type") != "authorization_code"
        || field("client_id") != "ymd-test"
    {
        return refused("invalid_request");
    }
    let Some((challenge, address)) = state.codes.remove(&field("code")) else {
        return refused("invalid_grant");
    };
    let its = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(field("code_verifier")));
    if its != challenge || address != field("redirect_uri") {
        return refused("invalid_grant");
    }
    let permission = format!("cfoat_signed-in-{}", state.revoked.len());
    state.permissions.insert(permission.clone());
    let given = json!({ "access_token": permission, "token_type": "bearer", "expires_in": 3600 });
    (200, given.to_string())
}
