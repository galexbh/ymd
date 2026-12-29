//! Straight to Telegram's servers, as its own apps do, for the files its Bot API does not take
//! (<https://core.telegram.org/api/files>).
//!
//! - With the data of the person's own app ([`App`]) and as their bot, never as them.
//! - What protects it is not TLS, but the encryption of Telegram's own protocol, MTProto. It comes
//!   from `grammers`, with the addresses of the servers and the public keys that prove who they are.
//! - Being logged in ([`Login`]) is in memory, and ends when the bot is turned off or ymd closes.
//! - A connection ([`Wire`]) lasts as long as what it was opened for, and there is none in between.
//! - A file goes in parts of the same size, through a few connections. The ones Telegram has are not
//!   sent again after a cut, and the message has a number of its own ([`Upload::message`]): however
//!   many times it is asked for, it arrives once.
//!
//! Whoever is between ymd and Telegram can't read any of it nor change it, but can send anything
//! before there is a key, and `grammers` 0.12 does not take that well: it panics, waits for ever, or
//! goes round and round with no way out. So its pool of connections, which does all that by itself,
//! is not used: ymd agrees on the key step by step ([`agree`]), nothing waits without a limit, and a
//! panic is one more way to lose the connection ([`contained`]).

use super::api::{Button, Failure};
use super::app::App;
use super::key::Key;
use super::parcel::{Parcel, What};
use futures_util::future::{try_join_all, FutureExt};
use grammers_mtproto::{authentication, mtp, transport};
use grammers_mtsender::{InvocationError, RpcError, Sender, ServerAddr};
use grammers_session::SessionData;
use grammers_tl_types::{enums, functions, types, RemoteCall, LAYER};
use std::future::Future;
use std::io::{Error, ErrorKind, SeekFrom};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::Mutex;
use tokio::time::timeout;

/// The largest part Telegram takes.
const PART: u64 = 512 * 1024;
/// Connections a file goes through, each with a part at a time: while one waits for its answer,
/// another one sends. All of what a file takes in memory is in them.
const LANES: usize = 2;
/// For what is answered at once, connecting included.
const SHORT: Duration = Duration::from_secs(30);
/// Logging out is a courtesy, and somebody may be waiting for ymd to close.
const GOODBYE: Duration = Duration::from_secs(2);
/// Times longer that Telegram may take with a file it has whole.
const DIGEST: u32 = 5;
/// The server that is asked first. It says which one the bot is in.
const FIRST: i32 = 2;
/// The servers a login can be sent to, one after another.
const HOPS: usize = 3;
/// The numbers a server is known by are far larger (`agree`).
const SMALLEST: u64 = 1 << 32;
/// Times that a file can be turned down without a reason of its own.
const NOES: u32 = 5;
/// Characters of what is said of an error that are kept.
const DETAIL_CHARS: usize = 300;

/// Where Telegram's servers are: nothing for the real ones, that `grammers` knows. For tests, one of
/// their own, that shares [`STAND_IN_KEY`] with ymd from the beginning.
pub type Stage = Option<SocketAddrV4>;

/// Where there is nobody.
pub const NOWHERE: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 9);

/// A server for tests can't prove that it is Telegram, so it starts from after that.
#[cfg(any(debug_assertions, feature = "test-support"))]
pub const STAND_IN_KEY: [u8; 256] = [0x5a; 256];

/// A bot that is logged in. Whoever has it can use the bot, so there is no way to print it.
pub struct Login {
    server: SocketAddrV4,
    key: [u8; 256],
    clock: Clock,
    salt: i64,
    /// Telegram does not know it any more.
    stale: AtomicBool,
}

impl Login {
    pub async fn new(stage: Stage, app: &App, key: &Key) -> Result<Self, Failure> {
        contained(Self::ask_for(stage, app, key)).await
    }

    async fn ask_for(stage: Stage, app: &App, key: &Key) -> Result<Self, Failure> {
        let ask = functions::auth::ImportBotAuthorization {
            flags: 0,
            api_id: app.id(),
            api_hash: app.secret().to_owned(),
            bot_auth_token: key.secret().to_owned(),
        };
        let mut server = FIRST;
        for _ in 0..HOPS {
            let login = Self::to(stage, server).await.map_err(failure)?;
            let mut wire = Wire::open(&login, app).await.map_err(failure)?;
            match wire.ask(&ask, SHORT).await {
                Ok(enums::auth::Authorization::Authorization(_)) => return Ok(login),
                Ok(enums::auth::Authorization::SignUpRequired(_)) => {
                    return Err(Failure::Refused("it takes the bot for a person".into()));
                }
                Err(e) => server = elsewhere(&e).ok_or_else(|| failure(e))?,
            }
        }
        Err(Failure::Refused("it does not say where the bot is".into()))
    }

    /// Nobody yet, with a key of their own.
    async fn to(stage: Stage, server: i32) -> Result<Self, InvocationError> {
        #[cfg(any(debug_assertions, feature = "test-support"))]
        if let Some(server) = stage {
            return Ok(Self {
                server,
                key: STAND_IN_KEY,
                clock: Clock::new(0),
                salt: 1,
                stale: AtomicBool::new(false),
            });
        }
        // Only a build for tests looks at it.
        let _ = stage;
        let known = SessionData::default().dc_options;
        // Only one of those: where to connect is never up to what comes from the network.
        let server = known.get(&server).ok_or(InvocationError::InvalidDc)?.ipv4;
        let agreed = timeout(SHORT, agree(server))
            .await
            .map_err(|_| silence())??;
        Ok(Self {
            server,
            key: agreed.auth_key,
            clock: Clock::new(agreed.time_offset),
            salt: agreed.first_salt,
            stale: AtomicBool::new(false),
        })
    }

    /// Whether it is still of use.
    pub fn works(&self) -> bool {
        !self.stale.load(Ordering::Relaxed)
    }

    /// Tells Telegram to forget it. Without an answer it ends all the same: only this memory has
    /// what it takes to use it.
    pub async fn end(&self, app: &App) {
        let told = contained(async {
            let mut wire = Wire::open(self, app).await.map_err(failure)?;
            let told = wire.ask(&functions::auth::LogOut {}, GOODBYE).await;
            told.map_err(failure)
        });
        if !matches!(timeout(GOODBYE, told).await, Ok(Ok(_))) {
            log::info!("telegram: it was not told of the logout");
        }
    }

    /// Sends a file, from the part `upload` got to. `progress` gets the bytes Telegram has.
    pub async fn send(
        &self,
        app: &App,
        parcel: &Parcel<'_>,
        upload: &mut Upload,
        stall: Duration,
        progress: impl FnMut(u64) + Send,
    ) -> Result<(), Failure> {
        contained(async {
            let sent = async {
                let wires = (0..LANES).map(|_| Wire::open(self, app));
                let mut wires = try_join_all(wires).await?;
                upload.go(&mut wires, stall, progress).await?;
                let first = wires.first_mut().ok_or_else(silence)?;
                upload.deliver(first, parcel, stall).await
            };
            match sent.await {
                Ok(()) => Ok(()),
                Err(Trouble::Ours(failure)) => Err(failure),
                // An earlier try got there, and its answer did not.
                Err(Trouble::Theirs(e)) if e.is("RANDOM_ID_DUPLICATE") => Ok(()),
                Err(Trouble::Theirs(e)) if is_logged_out(&e) => {
                    // The next try logs in again.
                    self.stale.store(true, Ordering::Relaxed);
                    Err(upload.turned_down(explain(&e)))
                }
                Err(Trouble::NotKept) => Err(upload.turned_down("it did not keep a part".into())),
                Err(Trouble::Theirs(e)) if is_part_missing(&e) => {
                    Err(upload.start_over(explain(&e)))
                }
                Err(Trouble::Theirs(e)) => Err(failure(e)),
            }
        })
        .await
    }
}

/// The time at Telegram. It goes on whatever is done to the clock of the computer, which can be put
/// right while the login lasts: Telegram does not answer what comes from the future.
struct Clock {
    /// Seconds since 1970, at the moment of `since`.
    told: i64,
    since: Instant,
}

impl Clock {
    fn new(ahead: i32) -> Self {
        Self {
            told: now() + i64::from(ahead),
            since: Instant::now(),
        }
    }

    /// Seconds from the clock of the computer to that of Telegram.
    fn ahead(&self) -> i32 {
        ahead(self.told, self.since.elapsed(), now())
    }
}

fn ahead(told: i64, since: Duration, now: i64) -> i32 {
    let since = i64::try_from(since.as_secs()).unwrap_or_default();
    i32::try_from(told + since - now).unwrap_or_default()
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let since = since.map(|since| i64::try_from(since.as_secs()));
    since.map_or(0, Result::unwrap_or_default)
}

/// Does `work` in which `grammers` may panic: what it does not expect from Telegram can be of
/// whoever is in between.
async fn contained<T>(work: impl Future<Output = Result<T, Failure>>) -> Result<T, Failure> {
    // What it leaves half done goes with it: the connections are of `work`, and of an `Upload` only
    // numbers change.
    let ended = AssertUnwindSafe(work).catch_unwind().await;
    ended.unwrap_or_else(|_| Err(lost("what it answers makes no sense".into())))
}

fn lost(why: String) -> Failure {
    Failure::Unreachable { why, whole: false }
}

/// Agrees on a key with a server, which proves on the way that it is Telegram's
/// (<https://core.telegram.org/mtproto/auth_key>).
async fn agree(server: SocketAddrV4) -> Result<authentication::Finished, InvocationError> {
    let (transport, address) = (transport::Full::new(), address(server));
    let mut wire = Sender::connect(transport, mtp::Plain::new(), address).await?;
    let (ask, data) = authentication::step1()?;
    let answer = wire.invoke(&ask).await?;
    let enums::ResPq::Pq(proof) = &answer;
    if !proof.pq[..]
        .try_into()
        .is_ok_and(|pq| is_product(u64::from_be_bytes(pq)))
    {
        return Err(Error::new(ErrorKind::InvalidData, "it is not Telegram").into());
    }
    let (ask, data) = apart(move || authentication::step2(data, answer)).await??;
    let answer = wire.invoke(&ask).await?;
    let (ask, data) = apart(move || authentication::step3(data, answer)).await??;
    let answer = wire.invoke(&ask).await?;
    Ok(authentication::create_key(data, answer)?)
}

/// Does what takes the processor for a while.
async fn apart<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, Error> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(Error::other)
}

/// Whether `n` can be the product of two primes of about the same size, which is what Telegram
/// sends. `grammers` looks for them without asking: with a small one it never ends, and with a prime
/// it takes minutes.
fn is_product(n: u64) -> bool {
    n >= SMALLEST && n % 2 == 1 && !is_prime(n)
}

/// Miller-Rabin, with the bases that leave no doubt for a number of 64 bits. For `n` odd and larger
/// than all of them.
fn is_prime(n: u64) -> bool {
    let times = |a: u64, b: u64| {
        let rest = u128::from(a) * u128::from(b) % u128::from(n);
        u64::try_from(rest).unwrap_or_default()
    };
    let twos = (n - 1).trailing_zeros();
    let odd = (n - 1) >> twos;
    let power = |base: u64| {
        let (mut base, mut left, mut result) = (base, odd, 1);
        while left > 0 {
            if left % 2 == 1 {
                result = times(result, base);
            }
            base = times(base, base);
            left /= 2;
        }
        result
    };
    [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37]
        .iter()
        .all(|base| {
            let first = power(*base);
            let squares = std::iter::successors(Some(first), |x| Some(times(*x, *x)));
            first == 1 || (0..twos).zip(squares).any(|(_, x)| x == n - 1)
        })
}

/// What can go wrong with a file: on this side, or on Telegram's.
enum Trouble {
    Ours(Failure),
    Theirs(InvocationError),
    /// A part, and without saying why.
    NotKept,
}

impl From<InvocationError> for Trouble {
    fn from(error: InvocationError) -> Self {
        Self::Theirs(error)
    }
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        Self::Ours(Failure::File(error.kind().to_string()))
    }
}

/// A file, and how much of it Telegram has.
pub struct Upload {
    file: tokio::fs::File,
    size: u64,
    /// When it was changed, to tell whether it still is the same.
    modified: Option<SystemTime>,
    /// The number its parts have in common.
    id: i64,
    parts: i32,
    /// The first part that Telegram may not have.
    next: i32,
    /// The number of the message that brings it. Telegram makes one, however many times it is asked.
    message: i64,
    /// It had to start over once.
    again: bool,
    /// The message was asked for, and there was no answer: it may be in the chat.
    unanswered: bool,
    /// Times that Telegram answered no when it should not.
    noes: u32,
}

impl Upload {
    pub async fn open(path: &Path) -> Result<Self, Failure> {
        let unreadable = |e: Error| Failure::File(e.kind().to_string());
        let file = tokio::fs::File::open(path).await.map_err(unreadable)?;
        let about = file.metadata().await.map_err(unreadable)?;
        let size = about.len();
        Ok(Self {
            file,
            size,
            modified: about.modified().ok(),
            id: random()?,
            parts: i32::try_from(size.div_ceil(PART)).map_err(|_| Failure::TooLarge)?,
            next: 0,
            message: random()?,
            again: false,
            unanswered: false,
            noes: 0,
        })
    }

    /// Bytes that Telegram has.
    pub fn sent(&self) -> u64 {
        bytes(self.next).min(self.size)
    }

    /// Whether it may have arrived, though nobody said so.
    pub fn may_be_there(&self) -> bool {
        self.unanswered
    }

    /// Sends the parts that are missing.
    async fn go(
        &mut self,
        wires: &mut [Wire],
        stall: Duration,
        progress: impl FnMut(u64) + Send,
    ) -> Result<(), Trouble> {
        self.file.seek(SeekFrom::Start(self.sent())).await?;
        let (id, size, total) = (self.id, self.size, self.parts);
        let queue = Mutex::new(Queue {
            file: &mut self.file,
            left: size.saturating_sub(bytes(self.next)),
            next: self.next,
            total,
            going: Vec::with_capacity(LANES),
            progress,
        });
        let lanes = wires.iter_mut().map(|wire| async {
            loop {
                // On its own, so that it is only locked for as long as it takes to read a part.
                let part = queue.lock().await.take().await?;
                let Some((n, bytes)) = part else {
                    return Ok(());
                };
                let ask = functions::upload::SaveBigFilePart {
                    file_id: id,
                    file_part: n,
                    file_total_parts: total,
                    bytes,
                };
                if !wire.ask(&ask, stall).await? {
                    return Err(Trouble::NotKept);
                }
                queue.lock().await.kept(n, size);
            }
        });
        let result = try_join_all(lanes).await;
        self.next = queue.into_inner().missing();
        result.map(|_: Vec<()>| ())
    }

    /// Makes the message, once Telegram has the whole file.
    async fn deliver(
        &mut self,
        wire: &mut Wire,
        parcel: &Parcel<'_>,
        stall: Duration,
    ) -> Result<(), Trouble> {
        // Its parts can be of two versions of it.
        let about = self.file.metadata().await?;
        if (about.len(), about.modified().ok()) != (self.size, self.modified) {
            let why = "it changed while it was sent".into();
            return Err(Trouble::Ours(Failure::File(why)));
        }
        let thumb = match parcel.picture {
            Some(jpeg) => Some(cover(wire, jpeg).await?),
            None => None,
        };
        let file = types::InputFileBig {
            id: self.id,
            parts: self.parts,
            name: parcel.name.clone(),
        };
        let ask = message(parcel, file.into(), thumb, self.message);
        // What it answers is the message, and everything it knows of it: ymd has no use for it.
        let before = std::mem::replace(&mut self.unanswered, true);
        let answer = wire.ask(&ask, stall.saturating_mul(DIGEST)).await;
        // With an error of its own nobody knows, as without an answer.
        if matches!(&answer, Err(InvocationError::Rpc(e)) if (1..500).contains(&e.code)) {
            self.unanswered = before;
        }
        answer?;
        Ok(())
    }

    /// Each time there is a new login, or the same part goes again. It is of no use if it goes on.
    fn turned_down(&mut self, why: String) -> Failure {
        self.noes += 1;
        if self.noes > NOES {
            return Failure::Refused(why);
        }
        lost(why)
    }

    /// Telegram forgets the parts of a file that nobody finishes, after some hours at most. Once is
    /// bad luck; twice, it never had them.
    fn start_over(&mut self, why: String) -> Failure {
        if self.again {
            return Failure::Refused(why);
        }
        self.again = true;
        self.next = 0;
        match random() {
            Ok(id) => self.id = id,
            Err(failure) => return failure,
        }
        lost(why)
    }
}

/// The bytes of the first `parts`, if all of them were whole.
fn bytes(parts: i32) -> u64 {
    u64::from(parts.unsigned_abs()) * PART
}

/// The parts of a file that are left, for the connections that send them.
struct Queue<'a, P> {
    file: &'a mut tokio::fs::File,
    /// Bytes to read.
    left: u64,
    next: i32,
    total: i32,
    /// On their way.
    going: Vec<i32>,
    progress: P,
}

impl<P: FnMut(u64)> Queue<'_, P> {
    async fn take(&mut self) -> Result<Option<(i32, Vec<u8>)>, Trouble> {
        if self.next >= self.total {
            return Ok(None);
        }
        let n = self.next;
        self.next += 1;
        self.going.push(n);
        let size = self.left.min(PART);
        self.left -= size;
        // It is that of a part.
        let mut part = vec![0; usize::try_from(size).unwrap_or_default()];
        self.file.read_exact(&mut part).await?;
        Ok(Some((n, part)))
    }

    fn kept(&mut self, n: i32, size: u64) {
        self.going.retain(|going| *going != n);
        let done = self.next - i32::try_from(self.going.len()).unwrap_or_default();
        (self.progress)(bytes(done).min(size));
    }

    /// The first part that Telegram may not have.
    fn missing(&self) -> i32 {
        self.going.iter().copied().min().unwrap_or(self.next)
    }
}

/// The cover, that goes as a file of its own.
async fn cover(wire: &mut Wire, jpeg: &[u8]) -> Result<enums::InputFile, Trouble> {
    let id = random().map_err(Trouble::Ours)?;
    let ask = functions::upload::SaveFilePart {
        file_id: id,
        file_part: 0,
        bytes: jpeg.to_vec(),
    };
    wire.ask(&ask, SHORT).await?;
    let file = types::InputFile {
        id,
        parts: 1,
        name: "cover.jpg".into(),
        // Nothing to check it with: what brings it already does.
        md5_checksum: String::new(),
    };
    Ok(file.into())
}

/// The message that brings a file.
fn message(
    parcel: &Parcel<'_>,
    file: enums::InputFile,
    thumb: Option<enums::InputFile>,
    number: i64,
) -> functions::messages::SendMedia {
    let name = types::DocumentAttributeFilename {
        file_name: parcel.name.clone(),
    };
    let mut attributes = vec![name.into()];
    let mut caption = String::new();
    match &parcel.what {
        What::Song {
            title,
            performer,
            duration,
        } => attributes.push(
            types::DocumentAttributeAudio {
                voice: false,
                // Whole seconds, and far fewer than there is room for.
                duration: duration.unwrap_or_default().round() as i32,
                title: Some(title.clone()),
                performer: performer.clone(),
                waveform: None,
            }
            .into(),
        ),
        What::Video {
            caption: text,
            frame,
            duration,
        } => {
            caption.clone_from(text);
            let (w, h) = frame.unwrap_or_default();
            attributes.push(
                types::DocumentAttributeVideo {
                    round_message: false,
                    supports_streaming: true,
                    nosound: false,
                    duration: duration.unwrap_or_default(),
                    w: i32::try_from(w).unwrap_or_default(),
                    h: i32::try_from(h).unwrap_or_default(),
                    preload_prefix_size: None,
                    video_start_ts: None,
                    video_codec: None,
                }
                .into(),
            );
        }
        What::Document => {}
    }
    let media = types::InputMediaUploadedDocument {
        nosound_video: false,
        force_file: parcel.what == What::Document,
        spoiler: false,
        file,
        thumb,
        mime_type: mime(&parcel.name).to_owned(),
        attributes,
        stickers: None,
        video_cover: None,
        video_timestamp: None,
        ttl_seconds: None,
    };
    // A bot can write to whoever wrote to it with their number alone.
    let person = types::InputPeerUser {
        user_id: parcel.chat,
        access_hash: 0,
    };
    functions::messages::SendMedia {
        silent: false,
        background: false,
        clear_draft: false,
        noforwards: false,
        update_stickersets_order: false,
        invert_media: false,
        allow_paid_floodskip: false,
        peer: person.into(),
        reply_to: None,
        media: media.into(),
        message: caption,
        random_id: number,
        reply_markup: keyboard(&parcel.buttons),
        entities: None,
        schedule_date: None,
        schedule_repeat_period: None,
        send_as: None,
        quick_reply_shortcut: None,
        effect: None,
        allow_paid_stars: None,
        suggested_post: None,
    }
}

/// The buttons under a message. The bot hears of them like of the ones of the Bot API.
fn keyboard(rows: &[Vec<Button>]) -> Option<enums::ReplyMarkup> {
    if rows.is_empty() {
        return None;
    }
    let button = |button: &Button| {
        let callback = types::InlineButtonTypeCallback {
            requires_password: false,
            data: button.data.clone().into_bytes(),
        };
        let button = types::KeyboardInlineButton {
            style: None,
            text: button.text.clone(),
            r#type: callback.into(),
        };
        button.into()
    };
    let row = |row: &Vec<Button>| {
        let buttons = row.iter().map(button).collect();
        types::KeyboardInlineButtonRow { buttons }.into()
    };
    let markup = types::ReplyInlineMarkup {
        force_reply: false,
        rows: rows.iter().map(row).collect(),
    };
    Some(markup.into())
}

/// The kind of a file by its name, of the ones ymd makes.
fn mime(name: &str) -> &'static str {
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    match extension.to_ascii_lowercase().as_str() {
        "mp4" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "opus" | "ogg" => "audio/ogg",
        "wav" => "audio/x-wav",
        _ => "application/octet-stream",
    }
}

/// A connection of somebody who has a key. It is cut when this goes.
struct Wire(Sender<transport::Full, mtp::Encrypted>);

impl Wire {
    /// Connects and says who it is: ymd and its version, and nothing of the computer.
    async fn open(login: &Login, app: &App) -> Result<Self, InvocationError> {
        let me = mtp::Encrypted::build()
            .time_offset(login.clock.ahead())
            .first_salt(login.salt)
            // A video has nothing left to compress.
            .compression_threshold(None)
            .finish(login.key);
        let connected = Sender::connect(transport::Full::new(), me, address(login.server));
        let mut wire = Self(timeout(SHORT, connected).await.map_err(|_| silence())??);
        let hello = functions::InvokeWithLayer {
            layer: LAYER,
            query: functions::InitConnection {
                api_id: app.id(),
                device_model: "ymd".into(),
                system_version: std::env::consts::OS.into(),
                app_version: env!("CARGO_PKG_VERSION").into(),
                system_lang_code: "en".into(),
                lang_pack: String::new(),
                lang_code: "en".into(),
                proxy: None,
                params: None,
                query: functions::help::GetConfig {},
            },
        };
        wire.ask(&hello, SHORT).await?;
        Ok(wire)
    }

    /// What is written to the bot can come in between. It is thrown away: the one that reads it is
    /// `super::chat`.
    async fn ask<R: RemoteCall>(
        &mut self,
        what: &R,
        limit: Duration,
    ) -> Result<R::Return, InvocationError> {
        let answer = timeout(limit, self.0.invoke(what)).await;
        answer.unwrap_or_else(|_| Err(silence()))
    }
}

fn address(server: SocketAddrV4) -> ServerAddr {
    let address = server.into();
    ServerAddr::Tcp { address }
}

fn silence() -> InvocationError {
    Error::new(ErrorKind::TimedOut, "it does not answer").into()
}

/// Any number, and one that nobody else has.
fn random() -> Result<i64, Failure> {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).map_err(|e| Failure::Refused(e.to_string()))?;
    Ok(i64::from_ne_bytes(bytes))
}

/// The server the bot is in, if it is not this one.
fn elsewhere(error: &InvocationError) -> Option<i32> {
    match error {
        InvocationError::Rpc(e) if e.code == 303 => i32::try_from(e.value?).ok(),
        _ => None,
    }
}

/// Telegram ended the login by itself, or forgot the key of it.
fn is_logged_out(error: &InvocationError) -> bool {
    match error {
        InvocationError::Rpc(e) => e.code == 401 || e.is("AUTH_KEY_DUPLICATED"),
        InvocationError::Transport(transport::Error::BadStatus { status }) => *status == 404,
        _ => false,
    }
}

fn is_part_missing(error: &InvocationError) -> bool {
    let names = ["FILE_PART_MISSING", "FILE_PARTS_INVALID"];
    names.iter().any(|name| error.is(name))
}

/// None of these has the key of the bot nor the data of the app: Telegram answers with the name of
/// what is wrong, and `grammers` never says what it was sending.
fn failure(error: InvocationError) -> Failure {
    let why = explain(&error);
    match error {
        InvocationError::Rpc(e) => refusal(&e, why),
        InvocationError::InvalidDc | InvocationError::Session(_) => Failure::Refused(why),
        InvocationError::Io(_)
        | InvocationError::Deserialize(_)
        | InvocationError::Transport(_)
        | InvocationError::Dropped(_)
        | InvocationError::Authentication(_) => lost(why),
    }
}

fn refusal(error: &RpcError, why: String) -> Failure {
    let name = error.name.as_str();
    if ["API_ID", "API_HASH"].iter().any(|w| name.contains(w)) {
        return Failure::App;
    }
    match (error.code, name) {
        (_, "ACCESS_TOKEN_INVALID" | "ACCESS_TOKEN_EXPIRED") => Failure::Key,
        (403, _)
        | (
            _,
            "USER_IS_BLOCKED" | "PEER_ID_INVALID" | "USER_ID_INVALID" | "INPUT_USER_DEACTIVATED",
        ) => Failure::Blocked,
        (420, _) => {
            // Never less than a moment.
            Failure::Wait(Duration::from_secs(error.value.unwrap_or(0).max(1).into()))
        }
        (500.. | ..=0, _) => lost(why),
        _ => Failure::Refused(why),
    }
}

fn explain(error: &InvocationError) -> String {
    error.to_string().chars().take(DETAIL_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use grammers_tl_types::{Deserializable, Serializable};
    use pretty_assertions::assert_eq;
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpListener, TcpStream};

    #[test]
    fn only_a_product_of_large_primes_is_taken_apart() {
        // One that Telegram sent, from its own documentation.
        assert!(is_product(0x17ed_4894_1a08_f981));
        assert!(is_product(4_294_967_291 * 4_294_967_279));
        // The square of a prime, which finds its way too.
        assert!(is_product(4_294_967_291 * 4_294_967_291));
        for n in [
            0,
            1,
            15,
            SMALLEST - 1,
            SMALLEST,
            // Primes: the first one after the smallest, 2^61 - 1 and the largest of 64 bits.
            4_294_967_311,
            2_305_843_009_213_693_951,
            18_446_744_073_709_551_557,
        ] {
            assert!(!is_product(n), "{n}");
        }
    }

    /// Whoever is between ymd and Telegram, before there is a key: `pq` is what they say first, and
    /// `secret`, if they get to that, what should be encrypted.
    fn impostor(pq: Vec<u8>, secret: Vec<u8>) -> SocketAddrV4 {
        fn read(connection: &mut TcpStream) -> Vec<u8> {
            let mut size = [0; 4];
            connection.read_exact(&mut size).unwrap();
            let mut frame = vec![0; u32::from_le_bytes(size) as usize - 4];
            connection.read_exact(&mut frame).unwrap();
            // Without the numbers before it, and the checksum.
            frame[4 + 20..frame.len() - 4].to_vec()
        }
        fn write(connection: &mut TcpStream, sequence: u32, body: &[u8]) {
            let length = u32::try_from(body.len()).unwrap();
            let mut frame = (length + 32).to_le_bytes().to_vec();
            frame.extend(sequence.to_le_bytes());
            frame.extend([0; 8]);
            frame.extend(5_i64.to_le_bytes());
            frame.extend(length.to_le_bytes());
            frame.extend(body);
            let mut sum = flate2::Crc::new();
            sum.update(&frame);
            frame.extend(sum.sum().to_le_bytes());
            connection.write_all(&frame).unwrap();
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let SocketAddr::V4(address) = listener.local_addr().unwrap() else {
            unreachable!("it was asked for one of these")
        };
        std::thread::spawn(move || {
            let mut connection = listener.accept().unwrap().0;
            let nonce: [u8; 16] = read(&mut connection)[4..20].try_into().unwrap();
            let proof = types::ResPq {
                nonce,
                server_nonce: [7; 16],
                pq,
                // The key of the servers is public.
                server_public_key_fingerprints: vec![-3_414_540_481_677_951_611],
            };
            write(&mut connection, 0, &enums::ResPq::from(proof).to_bytes());
            let mut size = [0; 1];
            // The others leave here.
            if secret.is_empty() || connection.peek(&mut size).unwrap_or(0) == 0 {
                return;
            }
            read(&mut connection);
            let answer = types::ServerDhParamsOk {
                nonce,
                server_nonce: [7; 16],
                encrypted_answer: secret,
            };
            let answer = enums::ServerDhParams::from(answer);
            write(&mut connection, 1, &answer.to_bytes());
            // Until ymd leaves.
            let _ = connection.read(&mut size);
        });
        address
    }

    /// `grammers` goes round for ever with the first ones, and panics with the last ones.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_impostor_gets_nowhere() {
        let real = 0x17ed_4894_1a08_f981_u64.to_be_bytes().to_vec();
        for (pq, secret) in [
            (15_u64.to_be_bytes().to_vec(), vec![]),
            (
                18_446_744_073_709_551_557_u64.to_be_bytes().to_vec(),
                vec![],
            ),
            (vec![15], vec![]),
            (vec![], vec![]),
            (vec![9; 40], vec![]),
            (real.clone(), vec![1; 16]),
            (real.clone(), vec![1; 17]),
            (real, vec![1; 592]),
        ] {
            let server = impostor(pq, secret);
            let agreed = timeout(Duration::from_secs(10), agree(server)).await;
            let error = agreed.expect("it ends").expect_err("it is noticed");
            assert!(matches!(failure(error), Failure::Unreachable { .. }));
        }
    }

    /// The clock of the computer was an hour behind and is put right, or the other way round.
    #[test]
    fn the_time_at_telegram_goes_on_by_itself() {
        let minute = Duration::from_secs(60);
        assert_eq!(ahead(1_000_000, minute, 1_000_060), 0);
        assert_eq!(ahead(1_000_000, minute, 1_003_660), -3600);
        assert_eq!(ahead(1_000_000, minute, 996_460), 3600);
        assert_eq!(Clock::new(25).ahead(), 25);
    }

    #[tokio::test]
    async fn it_is_not_turned_down_for_ever() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut upload = Upload::open(file.path()).await.unwrap();
        for _ in 0..NOES {
            assert_eq!(upload.turned_down("no".into()), lost("no".into()));
        }
        let end = upload.turned_down("no".into());
        assert_eq!(end, Failure::Refused("no".into()));
    }

    #[tokio::test]
    async fn a_panic_is_one_more_cut() {
        let broken = contained::<()>(async { panic!("it was not expected") }).await;
        assert!(matches!(
            broken,
            Err(Failure::Unreachable { whole: false, .. })
        ));
    }

    /// With the real servers. Until there is a key, there is nothing of anybody in what is said.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "it needs the network"]
    async fn live_telegram_proves_who_it_is() {
        for server in 1..=5 {
            let login = Login::to(None, server).await;
            assert!(login.is_ok_and(|login| login.key != [0; 256]), "{server}");
        }
    }

    /// With the real servers, and data that are made up.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "it needs the network"]
    async fn live_telegram_refuses_made_up_data() {
        let app = App::parse("1", &"0".repeat(32)).unwrap();
        let key = Key::parse("123456789:AAExampleExampleExample-Example_Exa").unwrap();
        let refused = Login::new(None, &app, &key).await.err();
        assert_eq!(refused, Some(Failure::App));
    }

    #[test]
    fn each_kind_has_its_name() {
        for (name, kind) in [
            ("a.mp4", "video/mp4"),
            ("a.b.MKV", "video/x-matroska"),
            ("a.mp3", "audio/mpeg"),
            ("a.m4a", "audio/mp4"),
            ("mp4", "application/octet-stream"),
        ] {
            assert_eq!(mime(name), kind, "{name}");
        }
    }

    #[test]
    fn the_message_is_one_that_telegram_understands() {
        let button = |text: &str| Button {
            text: text.into(),
            data: format!("x:{text}"),
        };
        let parcel = Parcel {
            chat: 77,
            file: Path::new("a.mp3"),
            name: "a.mp3".into(),
            what: What::Song {
                title: "Una".into(),
                performer: Some("Ana".into()),
                duration: Some(59.6),
            },
            picture: None,
            buttons: vec![
                vec![button("Video"), button("Música")],
                vec![button("Otro")],
            ],
        };
        let file = types::InputFileBig {
            id: 1,
            parts: 2,
            name: "a.mp3".into(),
        };
        let said = message(&parcel, file.into(), None, 9).to_bytes();
        let read = functions::messages::SendMedia::from_bytes(&said[4..]).unwrap();
        let enums::InputMedia::UploadedDocument(media) = read.media else {
            panic!("it is not a file")
        };
        let song = types::DocumentAttributeAudio {
            voice: false,
            duration: 60,
            title: Some("Una".into()),
            performer: Some("Ana".into()),
            waveform: None,
        };
        assert_eq!(media.attributes[1], song.into());
        assert_eq!((read.random_id, read.message.as_str()), (9, ""));
        let Some(enums::ReplyMarkup::ReplyInlineMarkup(markup)) = read.reply_markup else {
            panic!("it has no buttons")
        };
        let said = |button: &enums::KeyboardInlineButton| {
            let enums::KeyboardInlineButton::Button(button) = button;
            let enums::InlineButtonType::Callback(callback) = &button.r#type else {
                panic!("it is of another kind")
            };
            let data = String::from_utf8(callback.data.clone()).unwrap();
            (button.text.clone(), data)
        };
        let rows = markup.rows.iter().map(|row| {
            let enums::KeyboardInlineButtonRow::Row(row) = row;
            row.buttons.iter().map(said).collect::<Vec<_>>()
        });
        let pair = |text: &str| (text.to_owned(), format!("x:{text}"));
        let expected = [vec![pair("Video"), pair("Música")], vec![pair("Otro")]];
        assert_eq!(rows.collect::<Vec<_>>(), expected);
    }
}
