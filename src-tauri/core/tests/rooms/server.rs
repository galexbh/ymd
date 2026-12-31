//! The server of the rooms, as `docs/specs/salas.md` describes it: what `rooms/server.js` does in
//! Cloudflare, here in this computer. It keeps everything that goes through it, so that a test can
//! look for what should not be there.
//!
//! Like the real one, it does one thing at a time: only [`Room::run`] touches what a room is.

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::protocol::Role;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;
use ymd_core::rooms::accept::accept;

/// The key of whoever has the server: 43 letters.
pub const KEY: &str = "k3yk3yk3yk3yk3yk3yk3yk3yk3yk3yk3yk3yk3yk3yk";

const HOST: u8 = 0;
const EVERYBODY: u8 = 255;
const PEOPLE: usize = 8;
const CALLERS: usize = 4;
const PER_SECOND: f64 = 20.0;
const MARGIN: f64 = 60.0;
const COMING_IN: f64 = 15.0;
const MESSAGE_BYTES: usize = 4096;
const PLACE_WAITS: Duration = Duration::from_secs(120);

/// Something that went through the server.
#[derive(Debug, Clone)]
pub struct Passed {
    /// Its number, or nothing at the door.
    pub from: Option<u8>,
    pub text: Option<String>,
    pub sealed: Option<Vec<u8>>,
    pub at: Instant,
}

/// What it answers to whoever comes, in the place of a connection.
#[derive(Debug, Clone)]
pub struct Answer {
    pub status: u16,
    pub headers: String,
    pub body: String,
}

#[derive(Default)]
struct Shared {
    /// How many times somebody connected, even if they asked for nothing.
    connections: usize,
    passed: Vec<Passed>,
    /// The head of every request.
    requests: Vec<String>,
    answer: Option<Answer>,
    /// Nobody comes in: the connection closes.
    down: bool,
    /// It hears, and says nothing.
    dumb: bool,
    /// Why somebody was cut.
    cuts: Vec<String>,
}

#[derive(Clone)]
pub struct Server {
    port: u16,
    shared: Arc<Mutex<Shared>>,
    asks: mpsc::UnboundedSender<Happens>,
}

enum Happens {
    Comes(TcpStream, String),
    Says(u64, Message),
    Gone(u64),
    /// The connection of somebody is cut, as when the network fails.
    Cut(u8, oneshot::Sender<()>),
    /// The object of the room starts again, and nothing of it is left.
    Forget(oneshot::Sender<()>),
}

fn budget() -> (f64, Instant) {
    (MARGIN, Instant::now())
}

fn spend(budget: &mut (f64, Instant), cost: f64) -> bool {
    let now = Instant::now();
    let since = now.duration_since(budget.1).as_secs_f64();
    *budget = ((budget.0 + since * PER_SECOND).min(MARGIN), now);
    let can = budget.0 >= cost;
    if can {
        budget.0 -= cost;
    }
    can
}

struct Member {
    id: Option<u8>,
    call: u32,
    card: String,
    seat: String,
    /// The number of their connection, and where to write to it.
    socket: Option<(u64, mpsc::UnboundedSender<Message>)>,
    /// When they lost the last one.
    gone: Instant,
    budget: (f64, Instant),
}

impl Member {
    /// The seconds that their place still waits.
    fn left(&self) -> u64 {
        let left = PLACE_WAITS.saturating_sub(self.gone.elapsed());
        left.as_millis().div_ceil(1000) as u64
    }
}

#[derive(Default)]
struct Room {
    shared: Arc<Mutex<Shared>>,
    /// Who is inside, and who is away.
    people: BTreeMap<u8, Member>,
    callers: BTreeMap<u32, Member>,
    door: String,
    singer: Option<u8>,
    last_number: u8,
    last_call: u32,
    last_socket: u64,
    seats: u32,
}

impl Server {
    pub async fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let shared = Arc::<Mutex<Shared>>::default();
        let (asks, asked) = mpsc::unbounded_channel();
        let (its, ask) = (Arc::clone(&shared), asks.clone());
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                its.lock().unwrap().connections += 1;
                tokio::spawn(meet(stream, Arc::clone(&its), ask.clone()));
            }
        });
        let room = Room {
            shared: Arc::clone(&shared),
            ..Room::default()
        };
        tokio::spawn(room.run(asked, asks.downgrade()));
        Self { port, shared, asks }
    }

    pub fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// From now on it answers this, or lets everybody in again.
    pub fn answers(&self, answer: Option<Answer>) {
        self.shared.lock().unwrap().answer = answer;
    }

    /// Whether there is no way to it.
    pub fn is_down(&self, down: bool) {
        self.shared.lock().unwrap().down = down;
    }

    /// Whether it is there and answers nothing, as when the network is gone and nobody closed it.
    pub fn is_dumb(&self, dumb: bool) {
        self.shared.lock().unwrap().dumb = dumb;
    }

    pub async fn cut(&self, id: u8) {
        let (done, is_done) = oneshot::channel();
        self.asks.send(Happens::Cut(id, done)).ok().unwrap();
        is_done.await.unwrap();
    }

    pub async fn forgets(&self) {
        let (done, is_done) = oneshot::channel();
        self.asks.send(Happens::Forget(done)).ok().unwrap();
        is_done.await.unwrap();
    }

    pub fn passed(&self) -> Vec<Passed> {
        self.shared.lock().unwrap().passed.clone()
    }

    /// How many times somebody connected, whatever they asked for.
    pub fn connections(&self) -> usize {
        self.shared.lock().unwrap().connections
    }

    pub fn requests(&self) -> Vec<String> {
        self.shared.lock().unwrap().requests.clone()
    }

    /// Who was cut, and why. There should be nobody.
    pub fn cuts(&self) -> Vec<String> {
        self.shared.lock().unwrap().cuts.clone()
    }
}

/// What somebody who comes asks for, if they get to say it.
async fn head_of(stream: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(stream.read_u8().await.ok()?);
    }
    Some(String::from_utf8(head).unwrap())
}

async fn welcome(mut stream: TcpStream, head: &str) -> WebSocketStream<TcpStream> {
    let accept = accept(header(head, "Sec-WebSocket-Key").unwrap());
    let text = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    let _ = stream.write_all(text.as_bytes()).await;
    WebSocketStream::from_raw_socket(stream, Role::Server, None).await
}

/// A server for one person, that says a lot at once and takes its time to read. It ends with whether
/// they said that they leave.
pub async fn late_reader() -> (String, JoinHandle<bool>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let reads = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let head = head_of(&mut stream).await.unwrap();
        let mut socket = welcome(stream, &head).await;
        let long = json!({ "t": "here", "more": "x".repeat(1000) }).to_string();
        // More than what ymd keeps for whoever looks at it.
        for _ in 0..400 {
            socket.send(Message::text(&*long)).await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        while let Some(Ok(said)) = socket.next().await {
            if said == Message::text(r#"{"t":"leave"}"#) {
                return true;
            }
        }
        false
    });
    (origin, reads)
}

/// Reads who comes, and answers or lets them in.
async fn meet(
    mut stream: TcpStream,
    shared: Arc<Mutex<Shared>>,
    asks: mpsc::UnboundedSender<Happens>,
) {
    let Some(head) = head_of(&mut stream).await else {
        return;
    };
    let answer = {
        let mut shared = shared.lock().unwrap();
        if shared.down {
            return;
        }
        shared.requests.push(head.clone());
        shared.answer.clone()
    };
    if let Some(answer) = answer {
        return refuse(stream, answer).await;
    }
    // Nobody waits for it once the server is gone.
    let _ = asks.send(Happens::Comes(stream, head));
}

async fn refuse(mut stream: TcpStream, answer: Answer) {
    let Answer {
        status,
        headers,
        body,
    } = answer;
    let long = body.len();
    let text =
        format!("HTTP/1.1 {status} No\r\n{headers}Content-Length: {long}\r\nConnection: close\r\n\r\n{body}");
    let _ = stream.write_all(text.as_bytes()).await;
    let _ = stream.shutdown().await;
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

fn is_word(text: &str, long: std::ops::RangeInclusive<usize>) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    long.contains(&text.len()) && text.bytes().all(plain)
}

impl Room {
    async fn run(
        mut self,
        mut asked: mpsc::UnboundedReceiver<Happens>,
        asks: mpsc::WeakUnboundedSender<Happens>,
    ) {
        while let Some(happens) = asked.recv().await {
            match happens {
                Happens::Comes(stream, head) => {
                    let Some(asks) = asks.upgrade() else { return };
                    self.comes(stream, &head, asks).await;
                }
                Happens::Says(socket, message) => self.hears(socket, message),
                Happens::Gone(socket) => {
                    if let Some(id) = self.inside(socket) {
                        self.drops(id, None);
                    } else if let Some(call) = self.at_the_door(socket) {
                        self.leaves_door(call, None);
                    }
                }
                Happens::Cut(id, done) => {
                    self.drops(id, None);
                    let _ = done.send(());
                }
                Happens::Forget(done) => {
                    let shared = Arc::clone(&self.shared);
                    let (last_socket, seats) = (self.last_socket, self.seats);
                    self = Self {
                        shared,
                        last_socket,
                        seats,
                        ..Self::default()
                    };
                    let _ = done.send(());
                }
            }
        }
    }

    fn inside(&self, socket: u64) -> Option<u8> {
        let of = |member: &Member| {
            member
                .socket
                .as_ref()
                .is_some_and(|(its, _)| *its == socket)
        };
        let mut people = self.people.iter();
        people.find(|(_, m)| of(m)).map(|(id, _)| *id)
    }

    fn at_the_door(&self, socket: u64) -> Option<u32> {
        let of = |member: &Member| {
            member
                .socket
                .as_ref()
                .is_some_and(|(its, _)| *its == socket)
        };
        let mut callers = self.callers.iter();
        callers.find(|(_, m)| of(m)).map(|(call, _)| *call)
    }

    fn member(&mut self, id: Option<u8>) -> Member {
        self.seats += 1;
        Member {
            id,
            call: 0,
            card: String::new(),
            seat: format!("seat-{:017}", self.seats),
            socket: None,
            gone: Instant::now(),
            budget: budget(),
        }
    }

    // ───────────── Coming in ─────────────

    async fn comes(&mut self, stream: TcpStream, head: &str, asks: mpsc::UnboundedSender<Happens>) {
        let no = |status| Answer {
            status,
            headers: String::new(),
            body: String::new(),
        };
        let path = head.split(' ').nth(1).unwrap_or_default();
        let room = path.strip_prefix("/v1/rooms/");
        if !head.starts_with("GET ") || !room.is_some_and(|room| is_word(room, 22..=22)) {
            return refuse(stream, no(404)).await;
        }
        if header(head, "Upgrade") != Some("websocket") {
            return refuse(stream, no(426)).await;
        }
        let who = header(head, "Authorization").unwrap_or_default();
        let (kind, secret) = who.split_once(' ').unwrap_or_default();
        let of_seat = |m: &&Member| m.id != Some(HOST) && kind == "Seat" && m.seat == secret;
        let seated = self.people.values().find(of_seat).and_then(|m| m.id);
        let is_door = kind == "Door" && !self.door.is_empty() && self.door == secret;
        let status = match kind {
            _ if !is_word(secret, 22..=43) => 404,
            "Host" if secret == KEY => 101,
            "Host" => 403,
            "Seat" if seated.is_some() => 101,
            "Door" if is_door => 101,
            _ => 404,
        };
        let full = self.people.len() >= PEOPLE || self.callers.len() >= CALLERS;
        let status = if is_door && full { 409 } else { status };
        if status != 101 {
            return refuse(stream, no(status)).await;
        }
        let socket = self.connects(stream, head, asks).await;
        if is_door {
            return self.calls(socket);
        }
        let id = seated.unwrap_or(HOST);
        if !self.people.contains_key(&id) {
            // The room opens. It has no door until the host says which one.
            let host = self.member(Some(HOST));
            self.people.insert(HOST, host);
        }
        self.cuts(id, Some("replaced"));
        let person = self.people.get_mut(&id).unwrap();
        person.socket = Some(socket);
        if !spend(&mut person.budget, COMING_IN) {
            return self.drops(id, Some("rude"));
        }
        self.welcomes(id);
        self.tells(&json!({ "t": "back", "id": id }), id);
        if id == HOST {
            let calls: Vec<_> = self.callers.keys().copied().collect();
            for call in calls {
                self.announces(call);
            }
        }
    }

    async fn connects(
        &mut self,
        stream: TcpStream,
        head: &str,
        asks: mpsc::UnboundedSender<Happens>,
    ) -> (u64, mpsc::UnboundedSender<Message>) {
        let socket = welcome(stream, head).await;
        let (mut sink, mut said) = socket.split();
        let (send, mut sends) = mpsc::unbounded_channel::<Message>();
        self.last_socket += 1;
        let number = self.last_socket;
        // Without anybody who can write to it, both ends close.
        let (closed, mut closes) = mpsc::channel::<()>(1);
        tokio::spawn(async move {
            while let Some(message) = sends.recv().await {
                if sink.send(message).await.is_err() {
                    break;
                }
            }
            drop(closed);
        });
        tokio::spawn(async move {
            loop {
                let message = tokio::select! {
                    message = said.next() => message,
                    _ = closes.recv() => break,
                };
                match message {
                    Some(Ok(message)) => {
                        let _ = asks.send(Happens::Says(number, message));
                    }
                    Some(Err(_)) | None => break,
                }
            }
            let _ = asks.send(Happens::Gone(number));
        });
        (number, send)
    }

    fn calls(&mut self, socket: (u64, mpsc::UnboundedSender<Message>)) {
        let mut caller = self.member(None);
        caller.socket = Some(socket);
        self.last_call += 1;
        caller.call = self.last_call;
        self.callers.insert(self.last_call, caller);
    }

    fn welcomes(&mut self, id: u8) {
        let away = self.people.iter().filter(|(_, m)| m.socket.is_none());
        let away: Vec<_> = away
            .map(|(id, member)| json!({ "id": id, "left": member.left() }))
            .collect();
        let people: Vec<_> = self.people.keys().copied().collect();
        let member = &self.people[&id];
        let welcome = json!({ "t": "in", "you": id, "seat": member.seat, "left": 14_400,
            "people": people, "away": away });
        Self::send(member, &welcome);
    }

    fn announces(&self, call: u32) {
        let card = &self.callers[&call].card;
        if let Some(host) = self.people.get(&HOST).filter(|_| !card.is_empty()) {
            Self::send(host, &json!({ "t": "knock", "call": call, "card": card }));
        }
    }

    // ───────────── What they say ─────────────

    fn hears(&mut self, socket: u64, message: Message) {
        if self.shared.lock().unwrap().dumb {
            return;
        }
        let (id, call) = (self.inside(socket), self.at_the_door(socket));
        let member = match (id, call) {
            (Some(id), _) => self.people.get_mut(&id),
            (_, Some(call)) => self.callers.get_mut(&call),
            _ => None,
        };
        let Some(member) = member else { return };
        let (text, sealed) = match message {
            Message::Text(text) => (Some(text.to_string()), None),
            Message::Binary(bytes) => (None, Some(bytes.to_vec())),
            _ => return,
        };
        let long = text.as_ref().map_or(0, String::len) + sealed.as_ref().map_or(0, Vec::len);
        let allowed = long <= MESSAGE_BYTES && spend(&mut member.budget, 1.0);
        self.shared.lock().unwrap().passed.push(Passed {
            from: id,
            text: text.clone(),
            sealed: sealed.clone(),
            at: Instant::now(),
        });
        let allowed = allowed
            && match (text, sealed) {
                (Some(text), _) => self.obeys(id, call, &text),
                (_, Some(bytes)) => id.is_some_and(|id| self.passes(id, bytes)),
                _ => false,
            };
        if !allowed {
            match (id, call) {
                (Some(id), _) => self.drops(id, Some("rude")),
                (_, Some(call)) => self.leaves_door(call, Some("rude")),
                _ => {}
            }
        }
    }

    fn passes(&mut self, from: u8, mut message: Vec<u8>) -> bool {
        let (Some(&channel), Some(&to)) = (message.first(), message.get(1)) else {
            return false;
        };
        match channel {
            3 if to != EVERYBODY => return false,
            3 if self.singer != Some(from) => return true,
            3 | 1 => {}
            2 if from == HOST => {}
            _ => return false,
        }
        message[1] = from;
        for (id, person) in &self.people {
            if *id != from && (to == EVERYBODY || to == *id) {
                Self::write(person, Message::binary(message.clone()));
            }
        }
        true
    }

    fn obeys(&mut self, id: Option<u8>, call: Option<u32>, text: &str) -> bool {
        let Ok(asked) = serde_json::from_str::<Value>(text) else {
            return false;
        };
        let door = asked["door"].as_str().unwrap_or_default().to_owned();
        let is_door = is_word(&door, 22..=22);
        let who = asked["id"].as_u64().and_then(|id| u8::try_from(id).ok());
        let which = asked["call"].as_u64().and_then(|c| u32::try_from(c).ok());
        let which = which.filter(|call| self.callers.get(call).is_some_and(|c| !c.card.is_empty()));
        match (asked["t"].as_str().unwrap_or_default(), id, call) {
            ("leave", Some(HOST), _) => self.ends(),
            ("leave", Some(id), _) => self.removes(id, None),
            ("leave", _, Some(call)) => self.leaves_door(call, None),
            ("here", Some(id), _) => Self::send(&self.people[&id], &json!({ "t": "here" })),
            ("here", _, Some(call)) if !self.callers[&call].card.is_empty() => {
                Self::send(&self.callers[&call], &json!({ "t": "here" }));
            }
            ("knock", None, Some(call)) => {
                let card = asked["card"].as_str().unwrap_or_default();
                let caller = self.callers.get_mut(&call).unwrap();
                if !caller.card.is_empty() || !is_word(card, 1..=1024) {
                    return false;
                }
                caller.card = card.to_owned();
                Self::send(caller, &json!({ "t": "wait" }));
                self.announces(call);
            }
            ("open", Some(HOST), _) if is_door => self.changes_door(door),
            ("admit", Some(HOST), _) => {
                if let Some(call) = which {
                    self.admits(call);
                }
            }
            ("refuse", Some(HOST), _) => {
                if let Some(call) = which {
                    self.leaves_door(call, Some("refused"));
                }
            }
            ("put_out", Some(HOST), _) if is_door => {
                if let Some(id) = who.filter(|id| *id != HOST && self.people.contains_key(id)) {
                    self.removes(id, Some("put_out"));
                }
                self.changes_door(door);
            }
            ("singer", Some(HOST), _) => {
                self.singer = who.filter(|id| self.people.contains_key(id));
            }
            _ => return false,
        }
        true
    }

    fn admits(&mut self, call: u32) {
        if self.people.len() >= PEOPLE {
            return self.leaves_door(call, Some("full"));
        }
        let mut person = self.callers.remove(&call).unwrap();
        self.last_number += 1;
        let id = self.last_number;
        person.id = Some(id);
        self.people.insert(id, person);
        self.welcomes(id);
        self.tells(&json!({ "t": "joined", "id": id, "call": call }), id);
    }

    fn changes_door(&mut self, door: String) {
        if door == self.door {
            return;
        }
        self.door = door;
        let calls: Vec<_> = self.callers.keys().copied().collect();
        for call in calls {
            self.leaves_door(call, Some("refused"));
        }
    }

    // ───────────── What they are told, and going out ─────────────

    fn write(member: &Member, message: Message) {
        if let Some((_, socket)) = &member.socket {
            let _ = socket.send(message);
        }
    }

    fn send(member: &Member, said: &Value) {
        Self::write(member, Message::text(said.to_string()));
    }

    fn tells(&self, said: &Value, except: u8) {
        for (_, person) in self.people.iter().filter(|(id, _)| **id != except) {
            Self::send(person, said);
        }
    }

    fn goodbye(member: &mut Member, why: Option<&str>) {
        if let Some(why) = why {
            Self::send(member, &json!({ "t": "out", "why": why }));
            Self::write(member, Message::Close(None));
        }
        (member.socket, member.gone) = (None, Instant::now());
    }

    fn cuts(&mut self, id: u8, why: Option<&str>) {
        if let Some(why) = why.filter(|why| matches!(*why, "rude" | "slow")) {
            let mut shared = self.shared.lock().unwrap();
            shared.cuts.push(format!("{id}: {why}"));
        }
        let member = self.people.get_mut(&id);
        if let Some(member) = member.filter(|member| member.socket.is_some()) {
            Self::goodbye(member, why);
        }
    }

    fn drops(&mut self, id: u8, why: Option<&str>) {
        if why == Some("rude") && id != HOST {
            return self.removes(id, why);
        }
        self.cuts(id, why);
        self.tells(&json!({ "t": "away", "id": id }), id);
    }

    fn removes(&mut self, id: u8, why: Option<&str>) {
        self.cuts(id, why);
        self.people.remove(&id);
        self.tells(&json!({ "t": "left", "id": id }), id);
    }

    fn leaves_door(&mut self, call: u32, why: Option<&str>) {
        let Some(mut caller) = self.callers.remove(&call) else {
            return;
        };
        Self::goodbye(&mut caller, why);
        if let Some(host) = self.people.get(&HOST).filter(|_| !caller.card.is_empty()) {
            Self::send(host, &json!({ "t": "unknock", "call": call }));
        }
    }

    fn ends(&mut self) {
        for member in self.people.values_mut().chain(self.callers.values_mut()) {
            Self::goodbye(member, Some("over"));
        }
        self.people.clear();
        self.callers.clear();
        (self.door, self.singer) = (String::new(), None);
    }
}

/// Waits a little, for what goes from one to another.
pub async fn a_moment() {
    tokio::time::sleep(Duration::from_millis(10)).await;
}
