//! The connection with the server of a room.
//!
//! - It begins as a request of HTTP with the client that ymd uses for everything, so it has its same
//!   TLS and goes through the same proxy, and it follows nobody anywhere else.
//! - If it is lost it comes back by itself, each time after a longer wait, until there is no place to
//!   come back to. Whoever leaves says so, and it closes at once.
//! - The server can lose the room and start it again. Then a guest has no place in it, and knocks
//!   again; and who has each number is somebody else, so what was counted of them is forgotten.
//! - What goes out is sealed here, and what comes in is opened here: nobody else has the keys.
//! - What makes no sense is as if it had not come. No log gets any of it.

use super::accept::accept;
use super::beat::{self, Go};
use super::invite::{encode, Door};
use super::limit;
use super::queue::{Out, Queue};
use super::say::{Card, Order, Said};
use super::seal::{Opener, RoomKey, Sealer};
use super::wire::{self, Channel, FromServer, Seat, ToServer, MESSAGE_MAX};
use crate::karaoke::share::Beat;
use crate::model::{CmdResult, CommandError, ErrorCode};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::{DateTime, Utc};
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use reqwest::header::{
    HeaderValue, AUTHORIZATION, CONNECTION, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY,
    SEC_WEBSOCKET_VERSION, UPGRADE,
};
use reqwest::redirect::Policy;
use reqwest::{StatusCode, Upgraded};
use std::future::Future;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{interval_at, sleep, timeout, Instant, MissedTickBehavior};
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

/// What came and nobody took yet. With more, it is not read.
const NEWS: usize = 256;
/// The largest answer that is read when it is not a connection.
const ANSWER_MAX: usize = 4096;

/// How long everything can take.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    /// To connect, with all that it takes.
    pub connect: Duration,
    /// Without saying anything, ymd says that it is there.
    pub heartbeat: Duration,
    /// Without hearing anything, there is nobody at the other end.
    pub silence: Duration,
    /// Before the first time that it looks for a lost connection. Each wait is twice the last one.
    pub wait: Duration,
    pub longest_wait: Duration,
    /// How long it looks for one: what a place waits.
    pub lost: Duration,
    /// To say that somebody leaves.
    pub goodbye: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(20),
            heartbeat: Duration::from_secs(15),
            silence: Duration::from_secs(40),
            wait: Duration::from_millis(500),
            longest_wait: Duration::from_secs(15),
            lost: Duration::from_secs(120),
            goodbye: Duration::from_secs(2),
        }
    }
}

/// How somebody comes into a room. No `Debug`.
pub enum Entry {
    /// With the key of the server.
    Host(String),
    /// Through the door, with who they are.
    Guest(Door, Card),
}

/// What there is to know of the connection. No `Debug`.
pub enum News {
    /// There is one.
    Up,
    Server(FromServer),
    /// Somebody is at the door, with their card if it could be opened.
    Knock(u32, Option<Card>),
    Said(u8, Said),
    Ordered(u8, Order),
    Beat(u8, Go, Beat),
    /// It is being looked for.
    Lost,
    /// There is none, and there will be none.
    Gone(Refused),
}

/// Why there is no connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// There is no such room, or the door is no longer good.
    NotFound,
    /// The key of the server is another one.
    Key,
    /// All that is free in a day is gone, until then.
    Limit(DateTime<Utc>),
    Unreachable(&'static str),
}

impl Refused {
    pub fn error(self) -> CommandError {
        match self {
            Self::NotFound => CommandError::new(ErrorCode::RoomNotFound, "there is no such room"),
            Self::Key => {
                let why = "the server does not take the key that there is of it";
                CommandError::new(ErrorCode::RoomServerMissing, why)
            }
            Self::Limit(until) => CommandError::new(ErrorCode::RoomLimit, until.to_rfc3339()),
            Self::Unreachable(why) => CommandError::new(ErrorCode::RoomUnreachable, why),
        }
    }
}

type Socket = WebSocketStream<Upgraded>;

pub struct Link {
    leaving: watch::Sender<bool>,
    task: JoinHandle<()>,
}

/// Whoever leaves without a word is no longer there either.
impl Drop for Link {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Link {
    /// Connects with the room at `address`, and says how it goes.
    pub fn open(
        address: String,
        entry: Entry,
        key: Arc<RoomKey>,
        queue: Arc<Queue>,
        patience: Patience,
    ) -> CmdResult<(Self, mpsc::Receiver<News>)> {
        let http = reqwest::Client::builder()
            .user_agent(concat!(
                "ymd v",
                env!("CARGO_PKG_VERSION"),
                " (https://github.com/Sakuori/ymd)"
            ))
            // Tests serve plain HTTP from this computer.
            .https_only(address.starts_with("https:"))
            .http1_only()
            .redirect(Policy::none())
            .build()
            .map_err(CommandError::unknown)?;
        let (news, heard) = mpsc::channel(NEWS);
        let (leaving, leaves) = watch::channel(false);
        let line = Line {
            http,
            address,
            entry,
            seat: None,
            me: AtomicU8::new(wire::HOST),
            sealer: Sealer::new(Arc::clone(&key)),
            opener: Opener::new(Arc::clone(&key)),
            key,
            queue,
            news,
            leaves,
            patience,
        };
        let task = tokio::spawn(line.run());
        Ok((Self { leaving, task }, heard))
    }

    /// Says that somebody leaves, and closes. It does not wait for long.
    pub fn leave(self) -> impl Future<Output = ()> + Send {
        self.leaving.send_replace(true);
        async move {
            let mut link = self;
            // How it ended is of no use to anybody.
            let _ = (&mut link.task).await;
        }
    }
}

struct Line {
    http: reqwest::Client,
    address: String,
    entry: Entry,
    seat: Option<Seat>,
    /// The number of whoever is here.
    me: AtomicU8,
    sealer: Sealer,
    opener: Opener,
    key: Arc<RoomKey>,
    queue: Arc<Queue>,
    news: mpsc::Sender<News>,
    leaves: watch::Receiver<bool>,
    patience: Patience,
}

/// Somebody left, or nobody listens.
struct Left;

/// Until whoever is here leaves.
async fn left(leaves: &mut watch::Receiver<bool>) {
    // It only fails when whoever opened the connection is gone, which is the same.
    let _ = leaves.wait_for(|leaves| *leaves).await;
}

impl Line {
    async fn run(mut self) {
        let mut leaves = self.leaves.clone();
        let mut lost: Option<Instant> = None;
        let mut wait = self.patience.wait;
        loop {
            let refused = tokio::select! {
                biased;
                () = left(&mut leaves) => return,
                socket = timeout(self.patience.connect, self.connect()) => match socket {
                    Ok(Ok(socket)) => {
                        let since = Instant::now();
                        let talked = self.talk(socket).await;
                        self.queue.down();
                        if talked.is_err() {
                            return;
                        }
                        // One that goes right away is still the same trouble.
                        if since.elapsed() >= self.patience.silence {
                            (lost, wait) = (None, self.patience.wait);
                        }
                        lost.get_or_insert_with(Instant::now);
                        Refused::Unreachable("the connection does not last")
                    }
                    Ok(Err(refused)) => refused,
                    Err(_) => Refused::Unreachable("the server takes too long to answer"),
                },
            };
            // The host can still open the room again, if the server lost it.
            let guest = matches!(self.entry, Entry::Guest(..));
            let looks = match refused {
                Refused::Unreachable(_) => true,
                Refused::NotFound => guest,
                Refused::Key | Refused::Limit(_) => false,
            };
            let time = lost.is_some_and(|lost| lost.elapsed() + wait < self.patience.lost);
            if !looks || !time {
                // Nobody listens any more, or they know.
                let _ = self.news.send(News::Gone(refused)).await;
                return;
            }
            if refused == Refused::NotFound && self.seat.take().is_some() {
                self.opener = Opener::new(Arc::clone(&self.key));
            }
            tokio::select! {
                () = left(&mut leaves) => return,
                () = sleep(wait) => {}
            }
            wait = (wait * 2).min(self.patience.longest_wait);
        }
    }

    async fn connect(&self) -> Result<Socket, Refused> {
        let mut random = [0; 16];
        getrandom::fill(&mut random).map_err(|_| Refused::Unreachable("nothing is random"))?;
        let key = STANDARD.encode(random);
        let who = match (&self.entry, &self.seat) {
            (Entry::Host(key), _) => format!("Host {key}"),
            (Entry::Guest(..), Some(seat)) => format!("Seat {}", seat.text()),
            (Entry::Guest(door, _), None) => format!("Door {}", door.text()),
        };
        let mut who = HeaderValue::from_str(&who).map_err(|_| Refused::Key)?;
        who.set_sensitive(true);
        let asked = self
            .http
            .get(&self.address)
            .header(CONNECTION, "Upgrade")
            .header(UPGRADE, "websocket")
            .header(SEC_WEBSOCKET_VERSION, "13")
            .header(SEC_WEBSOCKET_KEY, &key)
            .header(AUTHORIZATION, who);
        // What it says has the address.
        let unreachable = |_| Refused::Unreachable("there is no way to the server");
        let answer = asked.send().await.map_err(unreachable)?;
        if answer.status() != StatusCode::SWITCHING_PROTOCOLS {
            return Err(refused(answer).await);
        }
        let header = |name| answer.headers().get(name).map(HeaderValue::as_bytes);
        let websocket = header(UPGRADE).is_some_and(|to| to.eq_ignore_ascii_case(b"websocket"));
        if !websocket || header(SEC_WEBSOCKET_ACCEPT) != Some(accept(&key).as_bytes()) {
            return Err(Refused::Unreachable("the server does not speak WebSocket"));
        }
        let socket = answer.upgrade().await.map_err(unreachable)?;
        let limits = WebSocketConfig::default()
            .read_buffer_size(8 * 1024)
            .write_buffer_size(0)
            .max_write_buffer_size(16 * MESSAGE_MAX)
            .max_message_size(Some(MESSAGE_MAX))
            .max_frame_size(Some(MESSAGE_MAX));
        Ok(WebSocketStream::from_raw_socket(socket, Role::Client, Some(limits)).await)
    }

    /// Talks until the connection is lost, or somebody leaves.
    async fn talk(&mut self, socket: Socket) -> Result<(), Left> {
        let (mut sink, stream) = socket.split();
        self.queue.up(Instant::now());
        self.news.send(News::Up).await.map_err(|_| Left)?;
        if let (Entry::Guest(_, card), None) = (&self.entry, &self.seat) {
            let card = serde_json::to_vec(card).map_err(|_| Left)?;
            let card = encode(&self.key.seal_card(&card).map_err(|_| Left)?);
            self.queue.push(Out::Ask(ToServer::Knock { card }));
        }
        let says = Says {
            sealer: &mut self.sealer,
            queue: &self.queue,
            me: &self.me,
        };
        let hears = Hears {
            key: &self.key,
            opener: &mut self.opener,
            me: &self.me,
            seat: &mut self.seat,
            news: &self.news,
        };
        let ended = tokio::select! {
            biased;
            () = left(&mut self.leaves) => Err(Left),
            () = says.all(&mut sink, self.patience.heartbeat) => Ok(()),
            heard = hears.all(stream, self.patience.silence) => heard,
        };
        match ended {
            Ok(()) => self.news.send(News::Lost).await.map_err(|_| Left),
            Err(Left) => {
                // If there is no time for it, the server sees that there is nobody.
                let _ = timeout(self.patience.goodbye, goodbye(&mut sink)).await;
                Err(Left)
            }
        }
    }
}

/// What the server answered instead of a connection.
async fn refused(mut answer: reqwest::Response) -> Refused {
    let status = answer.status();
    let mut body = Vec::new();
    while let Ok(Some(some)) = answer.chunk().await {
        body.extend_from_slice(&some);
        if body.len() >= ANSWER_MAX {
            break;
        }
    }
    let body = String::from_utf8_lossy(&body);
    if let Some(until) = limit::renews(status.as_u16(), &body, Utc::now()) {
        return Refused::Limit(until);
    }
    match status {
        StatusCode::NOT_FOUND => Refused::NotFound,
        StatusCode::FORBIDDEN => Refused::Key,
        _ => Refused::Unreachable("the server answers something else"),
    }
}

type Sink = SplitSink<Socket, Message>;

async fn goodbye(sink: &mut Sink) -> Option<()> {
    let leave = serde_json::to_string(&ToServer::Leave).ok()?;
    sink.send(Message::text(leave)).await.ok()?;
    sink.close().await.ok()
}

struct Says<'a> {
    sealer: &'a mut Sealer,
    queue: &'a Queue,
    me: &'a AtomicU8,
}

impl Says<'_> {
    /// Sends what there is until it cannot. The heartbeat goes even while there is a lot to say: its
    /// answer can be all that somebody who sings gets.
    async fn all(mut self, sink: &mut Sink, heartbeat: Duration) {
        let mut beats = interval_at(Instant::now() + heartbeat, heartbeat);
        beats.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            let next = tokio::select! {
                biased;
                _ = beats.tick() => Out::Ask(ToServer::Here),
                next = self.queue.wait() => next,
            };
            // What cannot be written is as if nobody had said it.
            if let Some(message) = self.message(&next) {
                if sink.send(message).await.is_err() {
                    return;
                }
            }
        }
    }

    fn message(&mut self, out: &Out) -> Option<Message> {
        match out {
            Out::Ask(asked) => Some(Message::text(serde_json::to_string(asked).ok()?)),
            Out::Say(channel, to, plain) => {
                let me = self.me.load(Ordering::Relaxed);
                let sealed = self.sealer.seal(*channel, me, plain).ok()?;
                Some(Message::binary(wire::frame(*channel, *to, &sealed)))
            }
        }
    }
}

struct Hears<'a> {
    key: &'a Arc<RoomKey>,
    opener: &'a mut Opener,
    me: &'a AtomicU8,
    seat: &'a mut Option<Seat>,
    news: &'a mpsc::Sender<News>,
}

impl Hears<'_> {
    /// Hears what there is until there is no more.
    async fn all(mut self, mut stream: SplitStream<Socket>, silence: Duration) -> Result<(), Left> {
        while let Ok(Some(Ok(message))) = timeout(silence, stream.next()).await {
            let news = match message {
                Message::Text(text) => self.server(&text),
                Message::Binary(bytes) => self.sealed(&bytes),
                Message::Close(_) => return Ok(()),
                Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => None,
            };
            if let Some(news) = news {
                self.news.send(news).await.map_err(|_| Left)?;
            }
        }
        Ok(())
    }

    fn server(&mut self, text: &str) -> Option<News> {
        let said = FromServer::read(text)?;
        match &said {
            FromServer::In { you, seat, .. } => {
                self.me.store(*you, Ordering::Relaxed);
                let had = self.seat.replace(seat.clone());
                if had.is_some_and(|had| had != *seat) {
                    *self.opener = Opener::new(Arc::clone(self.key));
                }
            }
            FromServer::Knock { call, card } => {
                return Some(News::Knock(*call, self.card(card)));
            }
            _ => {}
        }
        Some(News::Server(said))
    }

    fn card(&self, card: &str) -> Option<Card> {
        let sealed = URL_SAFE_NO_PAD.decode(card).ok()?;
        serde_json::from_slice(&self.key.open_card(&sealed)?).ok()
    }

    fn sealed(&mut self, frame: &[u8]) -> Option<News> {
        let (channel, from, sealed) = wire::read(frame)?;
        let plain = self.opener.open(channel, from, sealed)?;
        Some(match channel {
            Channel::Said => News::Said(from, serde_json::from_slice(&plain).ok()?),
            Channel::Orders => News::Ordered(from, serde_json::from_slice(&plain).ok()?),
            Channel::Voice => {
                let (go, beat) = beat::read(&plain)?;
                News::Beat(from, go, beat)
            }
        })
    }
}
