//! A Telegram for tests: speaks enough HTTP to answer the Bot API, and remembers what it was
//! asked. Everything goes well unless it is told otherwise.

use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long it leaves a body unread before it hangs up. Closed at once, Windows can still take
/// 8 MB for nobody, and ymd does not send again what may have arrived. Unread, whoever sends has to
/// stop: the system keeps 1.5 MB at most.
const UNREAD: Duration = Duration::from_millis(200);

/// What it does with a request, instead of what it should.
pub enum Reply {
    /// Any other result.
    Result(Value),
    Error(u16, &'static str),
    /// It asks to wait these seconds.
    Later(u64),
    /// A whole HTTP answer.
    Raw(String),
    /// Closes the connection after reading this many bytes of the body.
    HangUp(usize),
    /// Reads everything and closes the connection.
    Silence,
    /// Reads this many bytes of the body, and no more.
    Freeze(usize),
}

/// Something it was asked for.
#[derive(Debug, Clone)]
pub struct Asked {
    pub key: String,
    pub method: String,
    pub what: Value,
    /// Name of the field, name of the file and what it has.
    pub files: Vec<(String, String, Vec<u8>)>,
    /// All of it arrived.
    pub whole: bool,
}

#[derive(Default)]
struct State {
    asked: Vec<Asked>,
    replies: HashMap<&'static str, VecDeque<Reply>>,
    updates: VecDeque<(i64, Value)>,
    next_update: i64,
    /// How many it wrote.
    messages: i64,
    /// Connections that are open.
    open: usize,
    /// What it takes to answer, except to who waits for messages.
    delay: Duration,
}

#[derive(Clone)]
pub struct Telegram {
    pub url: String,
    state: Arc<Mutex<State>>,
}

impl Telegram {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let me = Self {
            url: format!("http://{}", listener.local_addr().unwrap()),
            state: Arc::default(),
        };
        let server = me.clone();
        std::thread::spawn(move || {
            for connection in listener.incoming().flatten() {
                let server = server.clone();
                // Here, and not in its thread: one that is yet to start has somebody too.
                server.state.lock().unwrap().open += 1;
                // An error is a client that left.
                std::thread::spawn(move || {
                    let _ = server.attend(&connection);
                    // Before it closes: who sees it closed does not find it in the count.
                    server.state.lock().unwrap().open -= 1;
                });
            }
        });
        me
    }

    /// The next time it is asked for `method`, it does this.
    pub fn next(&self, method: &'static str, reply: Reply) {
        let mut state = self.state.lock().unwrap();
        state.replies.entry(method).or_default().push_back(reply);
    }

    /// From now on, it takes this long to answer what it already did.
    pub fn answers_after(&self, delay: Duration) {
        self.state.lock().unwrap().delay = delay;
    }

    pub fn asked(&self) -> Vec<Asked> {
        self.state.lock().unwrap().asked.clone()
    }

    pub fn asked_for(&self, method: &str) -> Vec<Asked> {
        let mut asked = self.asked();
        asked.retain(|a| a.method == method);
        asked
    }

    /// How many are open, with those that had arrived and nobody had taken yet: they are taken in
    /// order, and this one goes after them.
    pub fn connections(&self) -> usize {
        let mut last = TcpStream::connect(self.url.trim_start_matches("http://")).unwrap();
        last.shutdown(Shutdown::Write).unwrap();
        // It ends when somebody takes it: it asks for nothing.
        let _ = last.read(&mut [0]);
        self.state.lock().unwrap().open
    }

    /// Somebody writes to the bot.
    pub fn message(&self, message: Value) {
        self.happens("message", message);
    }

    fn happens(&self, kind: &'static str, what: Value) {
        let mut state = self.state.lock().unwrap();
        state.next_update += 1;
        let id = 1000 + state.next_update;
        state
            .updates
            .push_back((id, json!({ "update_id": id, kind: what })));
    }

    /// The person `id` presses the button of a message of their chat.
    pub fn person_presses(&self, id: i64, message: i64, data: &str) {
        self.press(json!({
            "id": "press-1", "data": data, "chat_instance": "1",
            "from": { "id": id, "is_bot": false, "first_name": "Ana" },
            "message": {
                "message_id": message, "date": 0, "text": "x",
                "from": { "id": 5, "is_bot": true, "first_name": "ymd" },
                "chat": { "id": id, "type": "private" },
            },
        }));
    }

    pub fn press(&self, press: Value) {
        self.happens("callback_query", press);
    }

    /// What nobody took yet.
    pub fn waiting(&self) -> usize {
        self.state.lock().unwrap().updates.len()
    }

    /// The person `id` writes `text` in their chat with the bot.
    pub fn person_says(&self, id: i64, text: &str) {
        let number = self.state.lock().unwrap().next_update;
        self.message(json!({
            "message_id": number, "date": 0, "text": text,
            "from": { "id": id, "is_bot": false, "first_name": "Ana", "last_name": "Demo" },
            "chat": { "id": id, "type": "private" },
        }));
    }

    fn attend(&self, connection: &TcpStream) -> std::io::Result<()> {
        let mut reader = BufReader::new(connection);
        let mut writer = connection;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line)? == 0 {
                return Ok(());
            }
            let path = line.split(' ').nth(1).unwrap_or_default().to_owned();
            let (mut length, mut kind) = (0, String::new());
            loop {
                let mut header = String::new();
                reader.read_line(&mut header)?;
                let Some((name, value)) = header.trim().split_once(": ") else {
                    break;
                };
                match name.to_ascii_lowercase().as_str() {
                    "content-length" => length = value.parse().unwrap(),
                    "content-type" => kind = value.to_owned(),
                    _ => {}
                }
            }
            let (key, method) = path.trim_start_matches("/bot").split_once('/').unwrap();
            let reply = {
                let mut state = self.state.lock().unwrap();
                state.replies.get_mut(method).and_then(VecDeque::pop_front)
            };
            let most = match &reply {
                Some(Reply::HangUp(bytes) | Reply::Freeze(bytes)) => length.min(*bytes),
                _ => length,
            };
            let mut body = vec![0; most];
            reader.read_exact(&mut body)?;
            let (what, files) = parse(&kind, &body);
            let number = |name: &str| what[name].as_i64();
            let poll = Poll {
                offset: number("offset").unwrap_or(0),
                limit: number("limit").map_or(100, |n| usize::try_from(n).unwrap()),
                patience: Duration::from_secs(what["timeout"].as_u64().unwrap_or(0)),
            };
            let delay = {
                let mut state = self.state.lock().unwrap();
                state.asked.push(Asked {
                    key: key.to_owned(),
                    method: method.to_owned(),
                    what,
                    files,
                    whole: most == length,
                });
                state.delay
            };
            if method != "getUpdates" {
                std::thread::sleep(delay);
            }
            let answer = match reply {
                Some(Reply::HangUp(_)) => {
                    if most < length {
                        std::thread::sleep(UNREAD);
                    }
                    return Ok(());
                }
                Some(Reply::Silence) => return Ok(()),
                Some(Reply::Freeze(_)) => {
                    std::thread::sleep(Duration::from_secs(30));
                    return Ok(());
                }
                Some(Reply::Raw(raw)) => {
                    writer.write_all(raw.as_bytes())?;
                    return Ok(());
                }
                Some(Reply::Result(result)) => json!({ "ok": true, "result": result }),
                Some(Reply::Error(code, why)) => {
                    json!({ "ok": false, "error_code": code, "description": why })
                }
                Some(Reply::Later(seconds)) => json!({
                    "ok": false, "error_code": 429, "description": "Too Many Requests",
                    "parameters": { "retry_after": seconds },
                }),
                None => {
                    json!({ "ok": true, "result": self.result(method, &poll, writer) })
                }
            };
            let text = answer.to_string();
            let status = answer["error_code"].as_u64().unwrap_or(200);
            write!(
                writer,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{text}",
                text.len()
            )?;
        }
    }

    fn result(&self, method: &str, poll: &Poll, client: &TcpStream) -> Value {
        match method {
            "getMe" => json!({ "id": 5, "is_bot": true, "username": "ymd_test_bot" }),
            "getWebhookInfo" => json!({ "url": "", "pending_update_count": 0 }),
            "getUpdates" => self.updates(poll, client),
            "sendMessage" => {
                let mut state = self.state.lock().unwrap();
                state.messages += 1;
                json!({ "message_id": state.messages, "date": 0 })
            }
            _ => json!(true),
        }
    }

    /// Like the real one: a negative offset keeps only the last ones, any other forgets those
    /// before it. It waits while there is somebody to answer.
    fn updates(&self, poll: &Poll, client: &TcpStream) -> Value {
        let offset = poll.offset;
        let started = Instant::now();
        loop {
            {
                let mut state = self.state.lock().unwrap();
                if offset < 0 {
                    let keep = usize::try_from(-offset).unwrap().min(state.updates.len());
                    let forget = state.updates.len() - keep;
                    state.updates.drain(..forget);
                } else {
                    state.updates.retain(|(id, _)| *id >= offset);
                }
                let found = state.updates.iter().take(poll.limit);
                let found = found.map(|(_, update)| update.clone());
                let found: Vec<Value> = found.collect();
                if !found.is_empty() || started.elapsed() >= poll.patience || is_gone(client) {
                    return Value::from(found);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// How somebody asks for what is written to the bot.
struct Poll {
    offset: i64,
    limit: usize,
    patience: Duration,
}

fn is_gone(client: &TcpStream) -> bool {
    client.set_nonblocking(true).unwrap();
    let left = match client.peek(&mut [0]) {
        Ok(read) => read == 0,
        Err(e) => e.kind() != std::io::ErrorKind::WouldBlock,
    };
    client.set_nonblocking(false).unwrap();
    left
}

type Files = Vec<(String, String, Vec<u8>)>;

/// The fields of a request, and its files.
fn parse(kind: &str, body: &[u8]) -> (Value, Files) {
    let Some(boundary) = kind.strip_prefix("multipart/form-data; boundary=") else {
        return (serde_json::from_slice(body).unwrap_or_default(), Vec::new());
    };
    let mark = format!("--{boundary}");
    let (mut fields, mut files) = (serde_json::Map::new(), Vec::new());
    for part in split(body, mark.as_bytes()).skip(1) {
        // The last one is what closes it.
        let Some(at) = find(part, b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&part[..at]).into_owned();
        let what = &part[at + 4..];
        let what = what.strip_suffix(b"\r\n").unwrap_or(what);
        let named = |name: &str| {
            let (_, rest) = head.split_once(&format!("; {name}=\""))?;
            Some(rest.split('"').next()?.to_owned())
        };
        let name = named("name").expect("a field has a name");
        match named("filename") {
            Some(file) => files.push((name, file, what.to_vec())),
            None => {
                fields.insert(name, String::from_utf8_lossy(what).into());
            }
        }
    }
    (Value::Object(fields), files)
}

fn find(all: &[u8], what: &[u8]) -> Option<usize> {
    // A file of 50 MB: only where it can begin.
    let mut from = 0;
    while let Some(at) = all[from..].iter().position(|b| *b == what[0]) {
        if all[from + at..].starts_with(what) {
            return Some(from + at);
        }
        from += at + 1;
    }
    None
}

fn split<'a>(mut all: &'a [u8], mark: &'a [u8]) -> impl Iterator<Item = &'a [u8]> {
    let mut over = false;
    std::iter::from_fn(move || {
        if over {
            return None;
        }
        match find(all, mark) {
            Some(at) => {
                let part = &all[..at];
                all = &all[at + mark.len()..];
                Some(part)
            }
            None => {
                over = true;
                Some(all)
            }
        }
    })
}
