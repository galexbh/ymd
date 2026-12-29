//! What ymd asks Telegram for, over its Bot API (<https://core.telegram.org/bots/api>).
//!
//! - The key of the bot is part of the address of every request, so nothing that comes from one
//!   goes out as it is: errors lose their address, and the key if it is still there.
//! - One server, always over TLS, and never through a redirect.
//! - An answer has a limit, and so has the silence before it.

use super::key::Key;
use super::parcel::{Parcel, What};
use futures_util::stream;
use reqwest::multipart::{Form, Part};
use reqwest::redirect::Policy;
use reqwest::{Body, RequestBuilder, Response};
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::Deserialize;
use serde_json::{json, Value};
use std::error::Error as _;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;

pub const SERVICE: &str = "https://api.telegram.org";

/// The most ymd reads of an answer.
const ANSWER_MAX: usize = 1024 * 1024;
/// How much of a file is in memory at a time.
const CHUNK: u64 = 64 * 1024;
const CONNECT: Duration = Duration::from_secs(20);
/// For what is answered at once.
const SHORT: Duration = Duration::from_secs(30);
/// Messages it takes at a time. Anybody can write to a bot, and one takes up to 256 KiB: with more,
/// the longest ones would not fit in [`ANSWER_MAX`], and nothing after them would be read.
const UPDATES: u32 = 3;
/// What Telegram may ask to wait, in seconds. It is never less than a moment.
const WAIT: std::ops::RangeInclusive<u64> = 1..=24 * 60 * 60;
/// How often it looks how much has gone.
const TICK: Duration = Duration::from_millis(250);
/// Characters of the note of a button.
const NOTE_CHARS: usize = 200;
/// Characters of what Telegram says of an error that are kept.
const DETAIL_CHARS: usize = 300;
/// Times longer that Telegram may take with a file it has whole.
const DIGEST: u32 = 5;

/// Why Telegram did not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// There is no way to it, or it is not well. `whole`: it had everything already, so nobody
    /// knows whether it did it.
    Unreachable {
        why: String,
        whole: bool,
    },
    /// It does not know the key.
    Key,
    /// Somebody else is getting the messages of the bot.
    Busy,
    /// The bot may not write to that person.
    Blocked,
    TooLarge,
    /// It does not accept the data of the person's app ([`super::app`]).
    App,
    /// It asks for some time.
    Wait(Duration),
    /// The file to send could not be read to its end.
    File(String),
    Refused(String),
}

#[derive(Debug, Deserialize)]
pub struct Bot {
    pub username: String,
}

#[derive(Deserialize)]
struct Webhook {
    #[serde(default)]
    url: String,
}

#[derive(Debug, Deserialize)]
pub struct Person {
    pub id: i64,
    pub is_bot: bool,
    #[serde(default)]
    pub first_name: String,
    pub last_name: Option<String>,
    pub username: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Chat {
    pub id: i64,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Deserialize)]
pub struct Message {
    #[serde(default, rename = "message_id")]
    pub id: i64,
    pub from: Option<Person>,
    pub chat: Chat,
    pub text: Option<String>,
    /// The text of one with a photo, a video or another file.
    pub caption: Option<String>,
    /// It is from another chat.
    pub forward_origin: Option<IgnoredAny>,
    /// It is one of several photos or videos sent together: each one comes on its own.
    pub media_group_id: Option<IgnoredAny>,
}

/// Somebody pressed a button of the bot.
#[derive(Debug, Deserialize)]
pub struct Press {
    /// To tell Telegram that it was heard.
    pub id: String,
    pub from: Person,
    /// The one with the button.
    pub message: Option<Message>,
    pub data: Option<String>,
}

/// Something that happened to the bot. ymd has no use for the ones without any of the two.
#[derive(Debug, Default)]
pub struct Update {
    pub id: i64,
    pub message: Option<Message>,
    pub press: Option<Press>,
}

/// It goes under a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    pub text: String,
    /// What Telegram says when it is pressed: 64 bytes at most.
    pub data: String,
}

#[derive(Deserialize)]
struct Written {
    message_id: i64,
}

#[derive(Deserialize)]
struct Answer {
    ok: bool,
    #[serde(default)]
    result: Value,
    #[serde(default)]
    error_code: u16,
    #[serde(default)]
    description: String,
    parameters: Option<Parameters>,
}

#[derive(Deserialize)]
struct Parameters {
    retry_after: Option<u64>,
}

pub struct Api {
    http: reqwest::Client,
    service: String,
    /// How long a file may go without moving.
    stall: Duration,
}

impl Api {
    /// `service` is only another one in tests.
    pub fn new(service: &str, stall: Duration) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .https_only(service.starts_with("https://"))
            .redirect(Policy::none())
            .connect_timeout(CONNECT)
            // Off, nothing may be left open. There are few requests to save on.
            .pool_max_idle_per_host(0)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            http,
            service: service.to_owned(),
            stall,
        })
    }

    pub async fn bot(&self, key: &Key) -> Result<Bot, Failure> {
        self.ask(key, "getMe", &json!({}), SHORT).await
    }

    /// Whether another program gets its messages at an address of its own.
    pub async fn has_webhook(&self, key: &Key) -> Result<bool, Failure> {
        let found: Webhook = self.ask(key, "getWebhookInfo", &json!({}), SHORT).await?;
        Ok(!found.url.is_empty())
    }

    /// What happened since `offset`, waiting up to `wait` for something to happen. Asking for the
    /// next one forgets those before it.
    pub async fn updates(
        &self,
        key: &Key,
        offset: i64,
        wait: Duration,
    ) -> Result<Vec<Update>, Failure> {
        let what = json!({
            "offset": offset,
            "timeout": wait.as_secs(),
            "limit": UPDATES,
            "allowed_updates": ["message", "callback_query"],
        });
        let found: Vec<Value> = self.ask(key, "getUpdates", &what, wait + SHORT).await?;
        // One that makes no sense must not hide the others, nor come again.
        let updates = found.into_iter().filter_map(|mut update| {
            let id = update.get("update_id")?.as_i64()?;
            let message = take(&mut update, "message");
            let press = take(&mut update, "callback_query");
            Some(Update { id, message, press })
        });
        Ok(updates.collect())
    }

    /// Writes to a chat, and returns the number of the message. As plain text: nothing in it is
    /// read as a format, and an address in it brings no picture.
    pub async fn write(
        &self,
        key: &Key,
        chat: i64,
        text: &str,
        buttons: &[Button],
    ) -> Result<i64, Failure> {
        let mut what = words(chat, text, buttons);
        what["link_preview_options"] = json!({ "is_disabled": true });
        let written: Written = self.ask(key, "sendMessage", &what, SHORT).await?;
        Ok(written.message_id)
    }

    /// Changes what a message says, and its buttons.
    pub async fn rewrite(
        &self,
        key: &Key,
        chat: i64,
        message: i64,
        text: &str,
        buttons: &[Button],
    ) -> Result<(), Failure> {
        let mut what = words(chat, text, buttons);
        what["message_id"] = message.into();
        what["link_preview_options"] = json!({ "is_disabled": true });
        self.do_it(key, "editMessageText", &what).await
    }

    /// Changes the buttons of a message, and nothing else of it. Without any, it has none.
    pub async fn rebutton(
        &self,
        key: &Key,
        chat: i64,
        message: i64,
        rows: &[Vec<Button>],
    ) -> Result<(), Failure> {
        let mut what = json!({ "chat_id": chat, "message_id": message });
        what["reply_markup"] = keyboard(rows.iter().map(Vec::as_slice));
        self.do_it(key, "editMessageReplyMarkup", &what).await
    }

    pub async fn erase(&self, key: &Key, chat: i64, message: i64) -> Result<(), Failure> {
        let what = json!({ "chat_id": chat, "message_id": message });
        self.do_it(key, "deleteMessage", &what).await
    }

    /// Tells that a button was heard, with a note that shows for a moment.
    pub async fn heard(&self, key: &Key, press: &str, note: Option<&str>) -> Result<(), Failure> {
        // With more, Telegram takes nothing.
        let note = note.map(|note| note.chars().take(NOTE_CHARS).collect::<String>());
        let what = json!({ "callback_query_id": press, "text": note });
        self.do_it(key, "answerCallbackQuery", &what).await
    }

    /// Takes the commands away that its chat offered.
    pub async fn no_commands(&self, key: &Key) -> Result<(), Failure> {
        self.do_it(key, "deleteMyCommands", &json!({})).await
    }

    /// What its profile and its empty chat say.
    pub async fn describe(&self, key: &Key, short: &str, long: &str) -> Result<(), Failure> {
        let what = json!({ "short_description": short });
        self.do_it(key, "setMyShortDescription", &what).await?;
        let what = json!({ "description": long });
        self.do_it(key, "setMyDescription", &what).await
    }

    /// Gives the bot its picture, a JPEG.
    pub async fn portrait(&self, key: &Key, jpeg: &'static [u8]) -> Result<(), Failure> {
        let photo = json!({ "type": "static", "photo": "attach://picture" });
        let form = Form::new()
            .text("photo", photo.to_string())
            .part("picture", Part::bytes(jpeg).file_name("ymd.jpg"));
        let request = self.post(key, "setMyProfilePhoto").multipart(form);
        let answer = self.answer(key, request.timeout(SHORT).send()).await?;
        let _: IgnoredAny = result(answer)?;
        Ok(())
    }

    /// Sends a file, read from the disk as it goes. `progress` gets the bytes that have gone.
    pub async fn send(
        &self,
        key: &Key,
        parcel: &Parcel<'_>,
        mut progress: impl FnMut(u64),
    ) -> Result<(), Failure> {
        let unreadable = |e: std::io::Error| Failure::File(e.kind().to_string());
        let file = tokio::fs::File::open(parcel.file)
            .await
            .map_err(unreadable)?;
        let size = file.metadata().await.map_err(unreadable)?.len();
        let gone = Arc::new(AtomicU64::new(0));
        let broken = Arc::new(AtomicBool::new(false));
        let body = read(file, size, Arc::clone(&gone), Arc::clone(&broken));
        // A request takes what it sends, and this one may have to be made again.
        let (method, field) = method(&parcel.what);
        let mut form = Form::new().text("chat_id", parcel.chat.to_string());
        for (name, value) in about(&parcel.what) {
            form = form.text(name, value);
        }
        if !parcel.buttons.is_empty() {
            let rows = keyboard(parcel.buttons.iter().map(Vec::as_slice));
            form = form.text("reply_markup", rows.to_string());
        }
        if let Some(picture) = parcel.picture {
            let picture = Part::bytes(picture.to_vec()).file_name("cover.jpg");
            form = form.part("thumbnail", picture);
        }
        let file = Part::stream_with_length(body, size).file_name(parcel.name.clone());
        let request = self.post(key, method).multipart(form.part(field, file));
        let asked = self.answer(key, request.send());
        tokio::pin!(asked);
        let mut tick = tokio::time::interval(TICK);
        let mut moved = (0, Instant::now());
        let whole = || gone.load(Ordering::Relaxed) >= size;
        let answer = loop {
            tokio::select! {
                answer = &mut asked => break answer,
                _ = tick.tick() => {
                    let now = gone.load(Ordering::Relaxed);
                    if now != moved.0 {
                        moved = (now, Instant::now());
                        progress(now);
                    } else if moved.1.elapsed() > self.stall * if whole() { DIGEST } else { 1 } {
                        let why = "it stopped half way".into();
                        return Err(Failure::Unreachable { why, whole: whole() });
                    }
                }
            }
        };
        if broken.load(Ordering::Relaxed) {
            return Err(Failure::File("it is shorter than it was".into()));
        }
        // It can also say itself that it is not well, and have delivered it.
        match answer.and_then(result::<IgnoredAny>) {
            Ok(_) => Ok(()),
            Err(Failure::Unreachable { why, .. }) => Err(Failure::Unreachable {
                why,
                whole: whole(),
            }),
            Err(failure) => Err(failure),
        }
    }

    fn post(&self, key: &Key, method: &str) -> RequestBuilder {
        let (service, key) = (&self.service, key.secret());
        self.http.post(format!("{service}/bot{key}/{method}"))
    }

    async fn ask<T: DeserializeOwned>(
        &self,
        key: &Key,
        method: &str,
        what: &Value,
        limit: Duration,
    ) -> Result<T, Failure> {
        let request = self.post(key, method).json(what).timeout(limit);
        result(self.answer(key, request.send()).await?)
    }

    async fn do_it(&self, key: &Key, method: &str, what: &Value) -> Result<(), Failure> {
        let _: IgnoredAny = self.ask(key, method, what, SHORT).await?;
        Ok(())
    }

    /// Everything that can go wrong with a request comes out of here, and without the key.
    async fn answer(
        &self,
        key: &Key,
        asked: impl std::future::Future<Output = reqwest::Result<Response>>,
    ) -> Result<Answer, Failure> {
        let lost = |e: reqwest::Error| Failure::Unreachable {
            why: explain(&e.without_url(), key),
            whole: false,
        };
        let mut response = asked.await.map_err(lost)?;
        let status = response.status();
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(lost)? {
            if body.len() + chunk.len() > ANSWER_MAX {
                return Err(Failure::Refused("it answers too much".into()));
            }
            body.extend_from_slice(&chunk);
        }
        match serde_json::from_slice::<Answer>(&body) {
            Ok(answer) => Ok(Answer {
                description: hide(&answer.description, key),
                ..answer
            }),
            // It is not the Bot API who answers: a server on the way, or one that is not well.
            Err(_) if status.is_server_error() => Err(Failure::Unreachable {
                why: status.to_string(),
                whole: false,
            }),
            Err(_) if status.as_u16() == 413 => Err(Failure::TooLarge),
            Err(_) => Err(Failure::Refused(format!("it answered {status}"))),
        }
    }
}

/// What sends it, and the field the file goes in.
fn method(what: &What) -> (&'static str, &'static str) {
    match what {
        What::Song { .. } => ("sendAudio", "audio"),
        What::Video { .. } => ("sendVideo", "video"),
        What::Document => ("sendDocument", "document"),
    }
}

/// What Telegram should say of it.
fn about(what: &What) -> Vec<(&'static str, String)> {
    let mut said = Vec::new();
    let duration = match what {
        What::Song {
            title,
            performer,
            duration,
        } => {
            said.push(("title", title.clone()));
            said.extend(performer.iter().map(|who| ("performer", who.clone())));
            duration
        }
        What::Video {
            caption,
            frame,
            duration,
        } => {
            said.push(("caption", caption.clone()));
            said.push(("supports_streaming", "true".into()));
            if let Some((width, height)) = frame {
                said.push(("width", width.to_string()));
                said.push(("height", height.to_string()));
            }
            duration
        }
        What::Document => &None,
    };
    said.extend(duration.map(|secs| ("duration", format!("{secs:.0}"))));
    said
}

/// A field of an update, if it is there and makes sense.
fn take<T: DeserializeOwned>(update: &mut Value, field: &str) -> Option<T> {
    serde_json::from_value(update.get_mut(field)?.take()).ok()
}

/// A message, with a button in each row.
fn words(chat: i64, text: &str, buttons: &[Button]) -> Value {
    json!({ "chat_id": chat, "text": text, "reply_markup": keyboard(buttons.chunks(1)) })
}

/// The buttons under a message, in rows.
fn keyboard<'a>(rows: impl Iterator<Item = &'a [Button]>) -> Value {
    let one = |b: &Button| json!({ "text": b.text, "callback_data": b.data });
    let row = |row: &[Button]| row.iter().map(one).collect::<Value>();
    json!({ "inline_keyboard": rows.map(row).collect::<Value>() })
}

/// What a request was for, or why there is nothing.
fn result<T: DeserializeOwned>(answer: Answer) -> Result<T, Failure> {
    if answer.ok {
        let senseless = |_| Failure::Refused("its answer makes no sense".into());
        return serde_json::from_value(answer.result).map_err(senseless);
    }
    let said = answer.description;
    Err(match answer.error_code {
        // The second one is for what doesn't even look like a key.
        401 | 404 => Failure::Key,
        403 => Failure::Blocked,
        409 => Failure::Busy,
        413 => Failure::TooLarge,
        429 => {
            let asked = answer.parameters.and_then(|p| p.retry_after);
            let asked = asked.unwrap_or_default();
            Failure::Wait(Duration::from_secs(asked.clamp(*WAIT.start(), *WAIT.end())))
        }
        400 if said.contains("chat not found") => Failure::Blocked,
        500.. => Failure::Unreachable {
            why: said,
            whole: false,
        },
        _ => Failure::Refused(said),
    })
}

/// An error and what caused it, without the key.
fn explain(error: &reqwest::Error, key: &Key) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(e) = cause {
        text += &format!(": {e}");
        cause = e.source();
    }
    hide(&text, key)
}

fn hide(text: &str, key: &Key) -> String {
    let clean = text.replace(key.secret(), "…");
    clean.chars().take(DETAIL_CHARS).collect()
}

/// The first `size` bytes of `file`, a little at a time. `gone` counts them, and `broken` tells
/// that there were fewer.
fn read(file: tokio::fs::File, size: u64, gone: Arc<AtomicU64>, broken: Arc<AtomicBool>) -> Body {
    let chunks = stream::try_unfold((file, size), move |(mut file, left)| {
        let (gone, broken) = (Arc::clone(&gone), Arc::clone(&broken));
        async move {
            if left == 0 {
                return Ok(None);
            }
            let next = left.min(CHUNK);
            let mut chunk = vec![0; next as usize];
            if let Err(e) = file.read_exact(&mut chunk).await {
                broken.store(true, Ordering::Relaxed);
                return Err(e);
            }
            gone.fetch_add(next, Ordering::Relaxed);
            Ok(Some((chunk, (file, left - next))))
        }
    });
    Body::wrap_stream(chunks)
}
