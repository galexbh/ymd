//! What ymd asks Cloudflare for, over its public API (<https://developers.cloudflare.com/api>).
//!
//! - The permission goes in a header, to one server, always over TLS and never through a redirect.
//!   Nothing that comes from a request goes out with it, nor with the address of the request.
//! - An answer has a limit, and so has the wait for it. What was not well is asked for again.
//! - The names of the accounts and of what they have stay here: no error has them.

use super::permission::Permission;
use super::{limit, Pace, Places};
use crate::model::RoomAccount;
use reqwest::header::CONTENT_TYPE;
use reqwest::multipart::{Form, Part};
use reqwest::redirect::Policy;
use reqwest::{Method, RequestBuilder, Response};
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::Deserialize;
use serde_json::{json, Value};
use std::error::Error as _;
use std::future::Future;
use std::time::Duration;
use url::form_urlencoded;

/// The most ymd reads of an answer. The list of what an account has can be long.
const ANSWER_MAX: usize = 4 * 1024 * 1024;
const CONNECT: Duration = Duration::from_secs(20);
/// How many times it asks for something that is not well.
const TRIES: u32 = 3;
/// Characters of what Cloudflare says of an error that are kept.
const DETAIL_CHARS: usize = 300;
/// Accounts asked for at once, which is all it gives.
const ACCOUNTS: &str = "50";

/// The name of the server in the account.
pub(super) const NAME: &str = "ymd-rooms";
/// What ymd writes on the server, to know that it is its own.
const TAG: &str = "ymd";
/// The server itself.
pub(super) const SOURCE: &str = include_str!("../../../../../rooms/server.js");
const MODULE: &str = "server.js";
/// The behavior of Cloudflare that the server was written for.
const COMPATIBILITY: &str = "2026-12-01";
/// The last change to the storage of the rooms. They keep nothing, but Cloudflare wants to know
/// that the class is there.
const MIGRATION: &str = "v1";

/// The numbers Cloudflare gives to what matters here.
mod code {
    /// There is no name for the servers of the account, or no server with that one.
    pub const NOT_FOUND: u32 = 10007;
    /// Another account has the name.
    pub const TAKEN: u32 = 10031;
    /// The address of the account was not confirmed.
    pub const EMAIL: u32 = 10034;
    /// The permission is not good, or not for this.
    pub const DENIED: [u32; 4] = [1000, 9109, 10000, 10001];
}

/// Why Cloudflare did not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// There is no way to it.
    Unreachable(String),
    /// It is not well.
    Unwell(String),
    /// The person did not give the permission.
    Denied(String),
    /// The permission does not do for this.
    Unfit(String),
    /// The address of the account was not confirmed yet.
    Email,
    /// The account has something else with the name of the server.
    NameTaken,
    /// With the number Cloudflare gives to it, or a zero.
    Refused { code: u32, why: String },
}

impl Failure {
    pub(super) fn refused(why: impl Into<String>) -> Self {
        let why = why.into();
        Self::Refused { code: 0, why }
    }

    /// For the log, which has nothing of what Cloudflare said.
    pub(super) fn kind(&self) -> &'static str {
        match self {
            Self::Unreachable(_) => "unreachable",
            Self::Unwell(_) => "unwell",
            Self::Denied(_) => "denied",
            Self::Unfit(_) => "unfit",
            Self::Email => "email",
            Self::NameTaken => "name taken",
            Self::Refused { .. } => "refused",
        }
    }

    /// Whether it may go well if it is asked again.
    pub(super) fn passes(&self) -> bool {
        matches!(self, Self::Unreachable(_) | Self::Unwell(_))
    }

    fn is(&self, number: u32) -> bool {
        matches!(self, Self::Refused { code, .. } if *code == number)
    }
}

#[derive(Deserialize)]
struct Answer {
    success: bool,
    #[serde(default)]
    errors: Option<Vec<Problem>>,
    #[serde(default)]
    result: Value,
}

#[derive(Deserialize)]
struct Problem {
    #[serde(default)]
    code: u32,
    #[serde(default)]
    message: String,
}

#[derive(Deserialize)]
struct Token {
    status: String,
}

#[derive(Deserialize)]
struct Subdomain {
    subdomain: String,
}

#[derive(Deserialize)]
struct Script {
    id: String,
    tags: Option<Vec<String>>,
    migration_tag: Option<String>,
}

/// The server that is in the account already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Found {
    Nothing,
    /// One that ymd put there. `stored`: Cloudflare knows the class of its rooms.
    Ours {
        stored: bool,
    },
}

/// What a server of the rooms says of itself.
#[derive(Deserialize)]
struct Hello {
    ymd: String,
    version: u32,
}

/// What the other end of the sign-in gives for a code.
#[derive(Deserialize)]
struct Granted {
    access_token: String,
    refresh_token: Option<String>,
}

#[derive(Deserialize)]
struct Refusal {
    error: String,
}

pub struct Api {
    http: reqwest::Client,
    places: Places,
    pace: Pace,
}

impl Api {
    pub(super) fn new(places: Places, pace: Pace) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .https_only(places.api.starts_with("https://"))
            .redirect(Policy::none())
            .connect_timeout(CONNECT)
            .timeout(pace.request)
            .user_agent(concat!("ymd/", env!("CARGO_PKG_VERSION")))
            // Nothing stays open afterwards, and a server that has just been put there is looked
            // for again each time.
            .pool_max_idle_per_host(0)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { http, places, pace })
    }

    /// Whether Cloudflare takes a permission that was made by hand.
    pub(super) async fn verify(&self, permission: &Permission) -> Result<(), Failure> {
        let refused = |failure| match failure {
            Failure::Refused { why, .. } => Failure::Unfit(why),
            other => other,
        };
        let token: Token = self
            .again(|| self.get(permission, "/user/tokens/verify"))
            .await
            .map_err(refused)?;
        match token.status.as_str() {
            "active" => Ok(()),
            _ => Err(Failure::Unfit("the permission is not in use".into())),
        }
    }

    /// The accounts the permission is for.
    pub(super) async fn accounts(
        &self,
        permission: &Permission,
    ) -> Result<Vec<RoomAccount>, Failure> {
        let what = format!("/accounts?per_page={ACCOUNTS}");
        let mut found: Vec<RoomAccount> = self.again(|| self.get(permission, &what)).await?;
        found.retain(|account| super::kept::is_account(&account.id));
        Ok(found)
    }

    /// The name every server of the account ends in, if it has one.
    pub(super) async fn subdomain(
        &self,
        permission: &Permission,
        account: &str,
    ) -> Result<Option<String>, Failure> {
        let what = format!("/accounts/{account}/workers/subdomain");
        match self.again(|| self.get(permission, &what)).await {
            Ok(Subdomain { subdomain }) => Ok(Some(subdomain).filter(|name| !name.is_empty())),
            Err(failure) if failure.is(code::NOT_FOUND) => Ok(None),
            Err(failure) => Err(failure),
        }
    }

    /// Gives it one. Nothing if another account has it.
    pub(super) async fn name_subdomain(
        &self,
        permission: &Permission,
        account: &str,
        name: &str,
    ) -> Result<Option<String>, Failure> {
        let what = format!("/accounts/{account}/workers/subdomain");
        let ask = || {
            let request = self.request(Method::PUT, permission, &what);
            self.ask(permission, request.json(&json!({ "subdomain": name })))
        };
        match self.again(ask).await {
            Ok(Subdomain { subdomain }) => Ok(Some(subdomain)),
            Err(failure) if failure.is(code::TAKEN) => Ok(None),
            Err(failure) => Err(failure),
        }
    }

    /// The server there is in the account. One with its name that ymd did not put there is a
    /// failure: it is not touched.
    pub(super) async fn find(
        &self,
        permission: &Permission,
        account: &str,
    ) -> Result<Found, Failure> {
        let what = format!("/accounts/{account}/workers/scripts");
        let all: Vec<Script> = self.again(|| self.get(permission, &what)).await?;
        let Some(script) = all.into_iter().find(|script| script.id == NAME) else {
            return Ok(Found::Nothing);
        };
        let tags = script.tags.unwrap_or_default();
        if !tags.iter().any(|tag| tag == TAG) {
            return Err(Failure::NameTaken);
        }
        let stored = script.migration_tag.is_some();
        Ok(Found::Ours { stored })
    }

    /// Puts the server in the account, or this one in the place of the one there was. `found` is
    /// what there is there now.
    pub(super) async fn upload(
        &self,
        permission: &Permission,
        account: &str,
        key: &str,
        found: Found,
    ) -> Result<(), Failure> {
        let metadata = metadata(key, found).to_string();
        let part = |text: Part, kind| text.mime_str(kind).map_err(lost);
        let module = Part::text(SOURCE).file_name(MODULE);
        let form = Form::new()
            .part("metadata", part(Part::text(metadata), "application/json")?)
            .part(MODULE, part(module, "application/javascript+module")?);
        let what = format!("/accounts/{account}/workers/scripts/{NAME}");
        let request = self.request(Method::PUT, permission, &what);
        let _: IgnoredAny = self.ask(permission, request.multipart(form)).await?;
        Ok(())
    }

    /// Gives it an address of its own. Not one for each version.
    pub(super) async fn turn_on(
        &self,
        permission: &Permission,
        account: &str,
    ) -> Result<(), Failure> {
        let what = format!("/accounts/{account}/workers/scripts/{NAME}/subdomain");
        let on = json!({ "enabled": true, "previews_enabled": false });
        let ask = || {
            let request = self.request(Method::POST, permission, &what);
            self.ask(permission, request.json(&on))
        };
        let _: IgnoredAny = self.again(ask).await?;
        Ok(())
    }

    /// Takes the server out of the account. That it is gone already is as good.
    pub(super) async fn delete(
        &self,
        permission: &Permission,
        account: &str,
    ) -> Result<(), Failure> {
        // Without `force` it would stay for its own rooms.
        let what = format!("/accounts/{account}/workers/scripts/{NAME}?force=true");
        let ask = || {
            let request = self.request(Method::DELETE, permission, &what);
            self.ask::<IgnoredAny>(permission, request)
        };
        match self.again(ask).await {
            Ok(_) => Ok(()),
            Err(failure) if failure.is(code::NOT_FOUND) => Ok(()),
            Err(failure) => Err(failure),
        }
    }

    /// Whether the server is there and is the one this ymd brings. It asks the server, and gives
    /// it nothing.
    pub(super) async fn answers(&self, host: &str) -> bool {
        let address = format!("{}/v1", self.places.server(host));
        let Ok(response) = self.http.get(address).send().await else {
            return false;
        };
        let status = response.status().as_u16();
        let Ok(body) = read(response).await else {
            return false;
        };
        let hello = serde_json::from_slice::<Hello>(&body);
        hello.is_ok_and(|it| it.ymd == "rooms" && it.version == super::VERSION)
            // Cloudflare only says this of a server it has.
            || limit::renews(status, &String::from_utf8_lossy(&body), chrono::Utc::now()).is_some()
    }

    /// Whether Cloudflare says that nobody has a server at that address: it answers so itself, with
    /// `404` and its error 1042. Without an answer nobody knows.
    pub(super) async fn is_gone(&self, host: &str) -> bool {
        let address = format!("{}/v1", self.places.server(host));
        let answer = self.http.get(address).send().await;
        answer.is_ok_and(|answer| answer.status().as_u16() == 404)
    }

    /// Changes the code of a sign-in for the permission.
    pub(super) async fn redeem(&self, form: &[(&str, &str)]) -> Result<Permission, Failure> {
        // Only once: the code is of no use the second time.
        let response = self.sign_in("token", form).send().await.map_err(lost)?;
        let status = response.status();
        let body = read(response).await?;
        if let Ok(granted) = serde_json::from_slice::<Granted>(&body) {
            return Ok(Permission::signed_in(
                granted.access_token,
                granted.refresh_token,
            ));
        }
        Err(match serde_json::from_slice::<Refusal>(&body) {
            Ok(refusal) => Failure::refused(cut(&refusal.error)),
            Err(_) => unwell(status.as_u16(), format!("it answered {status}")),
        })
    }

    /// Makes a permission of a sign-in useless.
    pub(super) async fn revoke(&self, client: &str, token: &str) -> Result<(), Failure> {
        let form = [("client_id", client), ("token", token)];
        let ask = || async {
            let asked = self.sign_in("revoke", &form).send();
            let status = asked.await.map_err(lost)?.status();
            match status.is_success() {
                true => Ok(()),
                false => Err(unwell(status.as_u16(), format!("it answered {status}"))),
            }
        };
        self.again(ask).await
    }

    fn sign_in(&self, what: &str, form: &[(&str, &str)]) -> RequestBuilder {
        let body = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(form)
            .finish();
        self.http
            .post(format!("{}/oauth2/{what}", self.places.dash))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body)
    }

    /// Does it again while Cloudflare is not well, a few times. Only for what is the same done
    /// twice.
    async fn again<T, F>(&self, mut ask: impl FnMut() -> F) -> Result<T, Failure>
    where
        F: Future<Output = Result<T, Failure>>,
    {
        let mut tried = 1;
        loop {
            match ask().await {
                Err(failure) if failure.passes() && tried < TRIES => {
                    tokio::time::sleep(self.pace.poll * tried).await;
                    tried += 1;
                }
                answer => return answer,
            }
        }
    }

    async fn get<T: DeserializeOwned>(
        &self,
        permission: &Permission,
        what: &str,
    ) -> Result<T, Failure> {
        self.ask(permission, self.request(Method::GET, permission, what))
            .await
    }

    fn request(&self, method: Method, permission: &Permission, what: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}{what}", self.places.api))
            .bearer_auth(permission.secret())
    }

    /// Everything that can go wrong with a request comes out of here, and without the permission.
    async fn ask<T: DeserializeOwned>(
        &self,
        permission: &Permission,
        request: RequestBuilder,
    ) -> Result<T, Failure> {
        let response = request.send().await.map_err(lost)?;
        let status = response.status().as_u16();
        let body = read(response).await?;
        // What has nothing to say, such as a delete.
        let nothing = body.is_empty() && (200..300).contains(&status);
        let answer = match nothing {
            true => Ok(Value::Null),
            false => match serde_json::from_slice::<Answer>(&body) {
                Ok(answer) => outcome(status, answer, permission),
                Err(_) => Err(unwell(status, "it did not answer as it should".into())),
            },
        };
        let senseless = |_| Failure::refused("its answer makes no sense");
        serde_json::from_value(answer?).map_err(senseless)
    }
}

/// What goes with the server: what it is called, what it may use and how it is kept.
fn metadata(key: &str, found: Found) -> Value {
    let mut metadata = json!({
        "main_module": MODULE,
        "compatibility_date": COMPATIBILITY,
        "tags": [TAG],
        "observability": { "enabled": false },
        "bindings": [
            { "type": "durable_object_namespace", "name": "ROOMS", "class_name": "Room" },
            { "type": "secret_text", "name": "HOST_KEY", "text": key },
        ],
    });
    // Cloudflare refuses to be told twice.
    if found != (Found::Ours { stored: true }) {
        metadata["migrations"] = json!({ "new_tag": MIGRATION, "new_sqlite_classes": ["Room"] });
    }
    metadata
}

/// What a request was for, or why there is nothing.
fn outcome(status: u16, answer: Answer, permission: &Permission) -> Result<Value, Failure> {
    if answer.success {
        return Ok(answer.result);
    }
    let errors = answer.errors.unwrap_or_default();
    let has = |number: u32| errors.iter().any(|e| e.code == number);
    let first = errors.first();
    let why = first.map(|e| format!("{} ({})", permission.hide(&e.message), e.code));
    let why = cut(&why.unwrap_or_else(|| format!("it answered {status}")));
    if has(code::EMAIL) {
        return Err(Failure::Email);
    }
    if let Some(code) = [code::NOT_FOUND, code::TAKEN].into_iter().find(|n| has(*n)) {
        return Err(Failure::Refused { code, why });
    }
    if matches!(status, 401 | 403) || code::DENIED.into_iter().any(has) {
        return Err(Failure::Unfit(why));
    }
    Err(unwell(status, why))
}

/// One that can be asked for again, or not.
fn unwell(status: u16, why: String) -> Failure {
    match status {
        429 | 500.. => Failure::Unwell(why),
        _ => Failure::refused(why),
    }
}

async fn read(mut response: Response) -> Result<Vec<u8>, Failure> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(lost)? {
        if body.len() + chunk.len() > ANSWER_MAX {
            return Err(Failure::refused("it answers too much"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// An error and what caused it, without the address: it has the number of the account.
fn lost(error: reqwest::Error) -> Failure {
    let error = error.without_url();
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(e) = cause {
        text += &format!(": {e}");
        cause = e.source();
    }
    Failure::Unreachable(cut(&text))
}

fn cut(text: &str) -> String {
    text.chars().take(DETAIL_CHARS).collect()
}
