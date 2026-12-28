//! What ymd asks Telegram for, over its Bot API (<https://core.telegram.org/bots/api>).
//!
//! - The key of the bot is part of the address of every request, so nothing that comes from one
//!   goes out as it is: errors lose their address, and the key if it is still there.
//! - One server, always over TLS, and never through a redirect.
//! - An answer has a limit, and so has the silence before it.

use super::key::Key;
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
/// How often it looks how much has gone.
const TICK: Duration = Duration::from_millis(250);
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
    pub from: Option<Person>,
    pub chat: Chat,
    pub text: Option<String>,
    /// It is from another chat.
    pub forward_origin: Option<IgnoredAny>,
}

/// Something that happened to the bot. Without a message, ymd has no use for it.
#[derive(Debug)]
pub struct Update {
    pub id: i64,
    pub message: Option<Message>,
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

/// A file for a chat.
pub struct Parcel<'a> {
    pub chat: i64,
    /// `sendAudio`, `sendVideo` or `sendDocument`, and the field the file goes in.
    pub method: &'static str,
    pub field: &'static str,
    pub file: &'a std::path::Path,
    pub name: String,
    /// What Telegram should say of it.
    pub about: Vec<(&'static str, String)>,
    /// A JPEG.
    pub picture: Option<&'a [u8]>,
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
            "allowed_updates": ["message"],
        });
        let found: Vec<Value> = self.ask(key, "getUpdates", &what, wait + SHORT).await?;
        // One that makes no sense must not hide the others, nor come again.
        let updates = found.into_iter().filter_map(|mut update| {
            let id = update.get("update_id")?.as_i64()?;
            let message = update.get_mut("message").map(Value::take);
            let message = message.and_then(|m| serde_json::from_value(m).ok());
            Some(Update { id, message })
        });
        Ok(updates.collect())
    }

    /// As plain text: nothing in it is read as a format.
    pub async fn write(&self, key: &Key, chat: i64, text: &str) -> Result<(), Failure> {
        let what = json!({ "chat_id": chat, "text": text });
        self.do_it(key, "sendMessage", &what).await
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
        let mut form = Form::new().text("chat_id", parcel.chat.to_string());
        for (name, value) in &parcel.about {
            form = form.text(*name, value.clone());
        }
        if let Some(picture) = parcel.picture {
            let picture = Part::bytes(picture.to_vec()).file_name("cover.jpg");
            form = form.part("thumbnail", picture);
        }
        let file = Part::stream_with_length(body, size).file_name(parcel.name.clone());
        let request = self
            .post(key, parcel.method)
            .multipart(form.part(parcel.field, file));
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
            Failure::Wait(Duration::from_secs(asked.unwrap_or(1)))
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
