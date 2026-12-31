//! The connection with the server of a room.
//!
//! - It begins as a request of HTTP with the client that ymd uses for everything, so it has its same
//!   TLS and goes through the same proxy, and it follows nobody anywhere else.
//! - If it is lost it comes back by itself, each time after a longer wait, until there is no place to
//!   come back to. That is counted from the last time that there was one, and it tries once more right
//!   at the end. Whoever leaves says so, and it closes at once.
//! - The server can lose the room and start it again. Then a guest has no place in it, and knocks
//!   again. What was heard before is still not heard again: a server can say that it is another room.
//! - What goes out is sealed here, and what comes in is opened here: nobody else has the keys.
//! - What was said and nobody answered yet has a limit ([`super::flight`]).
//! - While somebody sings here it is known soon that nothing comes from the server. They are told, and
//!   nothing else changes: most networks that stand still go on by themselves.
//! - A server that says more than what a room can is left for good, as one that does not work.
//! - What makes no sense is as if it had not come. No log gets any of it.

use super::accept::accept;
use super::beat::{self, Go};
use super::cloud::limit;
use super::flight::Flight;
use super::invite::{encode, Door};
use super::pace::{Pace, Paced};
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
use std::io::ErrorKind;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{sleep, sleep_until, timeout, Instant};
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Error, Message};
use tokio_tungstenite::WebSocketStream;

/// What came and nobody took yet. With more, it is not read.
const NEWS: usize = 256;
/// The largest answer that is read when it is not a connection.
const ANSWER_MAX: usize = 4096;

/// What a server can say in a second, and at once after a while without a word. Seven people that say
/// all that it lets them are 140 each second, and a network that stops for ten seconds gives them
/// together. In bytes it is as if each message were the largest.
const HEARD_EVERY_SECOND: f64 = 200.0;
const HEARD_AT_ONCE: f64 = 2000.0;

/// How long everything can take.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    /// To connect, with all that it takes.
    pub connect: Duration,
    /// How often ymd says that it is there, if it says nothing else.
    pub heartbeat: Duration,
    /// Without hearing anything, there is nobody at the other end.
    pub silence: Duration,
    /// The same while somebody sings here for the others: they believe that they are heard.
    pub sung_silence: Duration,
    /// Before that, how long until they are told that they may not be.
    pub sung_quiet: Duration,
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
            sung_silence: Duration::from_secs(20),
            sung_quiet: Duration::from_secs(6),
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
    /// While somebody sings here, nothing comes from the server. Or it does again.
    Quiet(bool),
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
    /// There is no server where the host has theirs.
    NoServer,
    /// All that is free in a day is gone, until then.
    Limit(DateTime<Utc>),
    /// There are eight people already, or too many call.
    Full,
    /// The server says more than what a room can.
    TooMuch,
    Unreachable(&'static str),
}

impl Refused {
    pub fn error(self) -> CommandError {
        let unreachable = |why| CommandError::new(ErrorCode::RoomUnreachable, why);
        match self {
            Self::NotFound => CommandError::new(ErrorCode::RoomNotFound, "there is no such room"),
            Self::Key => {
                let why = "the server does not take the key that there is of it";
                CommandError::new(ErrorCode::RoomServerMissing, why)
            }
            Self::NoServer => {
                let why = "there is no server where it was";
                CommandError::new(ErrorCode::RoomServerMissing, why)
            }
            Self::Limit(until) => CommandError::new(ErrorCode::RoomLimit, until.to_rfc3339()),
            Self::Full => unreachable("there is no place in the room"),
            Self::TooMuch => unreachable("the server says too much"),
            Self::Unreachable(why) => unreachable(why),
        }
    }
}

type Socket = WebSocketStream<Paced<Upgraded>>;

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
            was_there: false,
            me: AtomicU8::new(wire::HOST),
            sealer: Sealer::new(Arc::clone(&key))?,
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
    /// The server had a place for them in this connection, inside or at the door.
    was_there: bool,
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

/// How a connection ended.
enum Ended {
    /// It was lost, and it can come back.
    Lost,
    /// The server says more than what a room can, or makes ymd say it.
    TooMuch,
    /// Somebody left, or nobody listens.
    Left,
}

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
                        let ended = self.talk(socket).await;
                        self.queue.down();
                        // Their place waits for all of its time again.
                        if std::mem::take(&mut self.was_there) {
                            lost = None;
                        }
                        lost.get_or_insert_with(Instant::now);
                        // One that goes right away is still the same trouble.
                        if since.elapsed() >= self.patience.longest_wait {
                            wait = self.patience.wait;
                        }
                        match ended {
                            Ended::Lost => Refused::Unreachable("the connection does not last"),
                            Ended::TooMuch => Refused::TooMuch,
                            Ended::Left => return,
                        }
                    }
                    Ok(Err(refused)) => refused,
                    Err(_) => Refused::Unreachable("the server takes too long to answer"),
                },
            };
            let guest = matches!(self.entry, Entry::Guest(..));
            let refused = match refused {
                // A server always opens the room for its host: it is Cloudflare who says that there
                // is none.
                Refused::NotFound if !guest => Refused::NoServer,
                refused => refused,
            };
            let looks = match refused {
                Refused::Unreachable(_) | Refused::NotFound => true,
                Refused::Key
                | Refused::NoServer
                | Refused::Limit(_)
                | Refused::Full
                | Refused::TooMuch => false,
            };
            let time = lost.map(|lost| self.patience.lost.saturating_sub(lost.elapsed()));
            let Some(time) = time.filter(|time| looks && !time.is_zero()) else {
                // Nobody listens any more, or they know.
                let _ = self.news.send(News::Gone(refused)).await;
                return;
            };
            if refused == Refused::NotFound {
                self.seat = None;
            }
            tokio::select! {
                () = left(&mut leaves) => return,
                () = sleep(wait.min(time)) => {}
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
        // Counted before anything looks at it: a piece of a message costs the server nothing.
        let largest = MESSAGE_MAX as f64;
        let pace = Pace::new(HEARD_EVERY_SECOND * largest, HEARD_AT_ONCE * largest);
        let socket = Paced::new(socket, pace);
        Ok(WebSocketStream::from_raw_socket(socket, Role::Client, Some(limits)).await)
    }

    /// Talks until the connection is lost, or somebody leaves.
    async fn talk(&mut self, socket: Socket) -> Ended {
        let (mut sink, mut stream) = socket.split();
        self.queue.up(Instant::now());
        if self.news.send(News::Up).await.is_err() {
            return Ended::Left;
        }
        if let (Entry::Guest(_, card), None) = (&self.entry, &self.seat) {
            let Some(card) = self.sealed_card(card) else {
                return Ended::Left;
            };
            self.queue.ask(ToServer::Knock { card });
        }
        let flight = Flight::default();
        let says = Says {
            sealer: &mut self.sealer,
            queue: &self.queue,
            flight: &flight,
            me: &self.me,
        };
        let hears = Hears {
            key: &self.key,
            opener: &mut self.opener,
            me: &self.me,
            seat: &mut self.seat,
            was_there: &mut self.was_there,
            queue: &self.queue,
            flight: &flight,
            quiet: false,
            news: &self.news,
        };
        let ended = tokio::select! {
            biased;
            () = left(&mut self.leaves) => Ended::Left,
            ended = says.all(&mut sink, self.patience.heartbeat) => ended,
            ended = hears.all(&mut stream, &self.patience) => ended,
        };
        match ended {
            Ended::Lost if self.news.send(News::Lost).await.is_err() => Ended::Left,
            Ended::Lost | Ended::TooMuch => ended,
            Ended::Left => {
                // If there is no time for it, the server sees that there is nobody.
                let _ = timeout(self.patience.goodbye, goodbye(&mut sink, &mut stream)).await;
                ended
            }
        }
    }

    fn sealed_card(&self, card: &Card) -> Option<String> {
        let card = serde_json::to_vec(card).ok()?;
        Some(encode(&self.key.seal_card(&card).ok()?))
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
        StatusCode::CONFLICT => Refused::Full,
        _ => Refused::Unreachable("the server answers something else"),
    }
}

type Sink = SplitSink<Socket, Message>;

async fn goodbye(sink: &mut Sink, stream: &mut SplitStream<Socket>) -> Option<()> {
    let leave = serde_json::to_string(&ToServer::Leave).ok()?;
    sink.send(Message::text(leave)).await.ok()?;
    sink.close().await.ok()?;
    // The server closes when it has read it. To close before, with something that was not heard, is to
    // cut the connection: what was just said can be lost, and the others wait for whoever left.
    while let Some(Ok(_)) = stream.next().await {}
    Some(())
}

struct Says<'a> {
    sealer: &'a mut Sealer,
    queue: &'a Queue,
    flight: &'a Flight,
    me: &'a AtomicU8,
}

impl Says<'_> {
    /// Sends what there is until it cannot. The heartbeat goes even while there is a lot to say: its
    /// answer can be all that somebody who sings gets.
    async fn all(mut self, sink: &mut Sink, heartbeat: Duration) -> Ended {
        let mut last = Instant::now();
        loop {
            let wait = if self.flight.asks() {
                Duration::ZERO
            } else {
                heartbeat
            };
            let next = tokio::select! {
                biased;
                () = sleep_until(last + wait) => {
                    last = Instant::now();
                    Some(Out::Ask(ToServer::Here))
                }
                next = async {
                    self.flight.place().await;
                    self.queue.wait().await
                } => next,
            };
            let Some(next) = next else {
                return Ended::TooMuch;
            };
            self.flight.goes(matches!(next, Out::Ask(ToServer::Here)));
            // What cannot be written is as if nobody had said it.
            if let Some(message) = self.message(&next) {
                if sink.send(message).await.is_err() {
                    return Ended::Lost;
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
    was_there: &'a mut bool,
    queue: &'a Queue,
    flight: &'a Flight,
    /// Whoever sings was told that nothing comes.
    quiet: bool,
    news: &'a mpsc::Sender<News>,
}

impl Hears<'_> {
    /// Hears what there is until there is no more, or there is too much.
    async fn all(mut self, stream: &mut SplitStream<Socket>, patience: &Patience) -> Ended {
        let mut pace = Pace::new(HEARD_EVERY_SECOND, HEARD_AT_ONCE);
        loop {
            let message = tokio::select! {
                biased;
                message = stream.next() => message,
                () = self.nobody(patience) => return Ended::Lost,
            };
            let message = match message {
                Some(Ok(message)) => message,
                Some(Err(Error::Io(e))) if e.kind() == ErrorKind::QuotaExceeded => {
                    return Ended::TooMuch;
                }
                Some(Err(_)) | None => return Ended::Lost,
            };
            if !pace.take(1.0, Instant::now()) {
                return Ended::TooMuch;
            }
            if std::mem::take(&mut self.quiet) && self.news.send(News::Quiet(false)).await.is_err()
            {
                return Ended::Left;
            }
            let news = match message {
                Message::Text(text) => self.server(&text),
                Message::Binary(bytes) => self.sealed(&bytes),
                Message::Close(_) => return Ended::Lost,
                Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => None,
            };
            if let Some(news) = news {
                if self.news.send(news).await.is_err() {
                    return Ended::Left;
                }
            }
        }
    }

    /// Until nothing is heard for so long that there is nobody. Whoever sings is told before.
    async fn nobody(&mut self, patience: &Patience) {
        let heard = Instant::now();
        loop {
            let now = Instant::now();
            // Before the song the server was not asked so often.
            let sung = self.queue.sung_since(now).map(|since| since.max(heard));
            let end = heard + patience.silence;
            let end = sung.map_or(end, |sung| end.min(sung + patience.sung_silence));
            if end <= now {
                return;
            }
            // Somebody can begin to sing meanwhile.
            let mut next = end.min(now + patience.sung_quiet);
            if let Some(sung) = sung.filter(|_| !self.quiet) {
                let quiet = sung + patience.sung_quiet;
                if quiet <= now {
                    // If nobody listens, there is nobody to tell.
                    let _ = self.news.send(News::Quiet(true)).await;
                    self.quiet = true;
                    continue;
                }
                next = next.min(quiet);
            }
            sleep_until(next).await;
        }
    }

    fn server(&mut self, text: &str) -> Option<News> {
        let said = FromServer::read(text)?;
        match &said {
            FromServer::In { you, seat, .. } => {
                self.me.store(*you, Ordering::Relaxed);
                (*self.seat, *self.was_there) = (Some(seat.clone()), true);
            }
            FromServer::Wait => *self.was_there = true,
            FromServer::Here => self.flight.lands(),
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
