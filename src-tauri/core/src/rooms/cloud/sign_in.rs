//! The permission given with a button of Cloudflare: OAuth, with a code that the browser brings to
//! this computer ([`super::door`]) and that is of no use without what only ymd knows (PKCE).
//!
//! It is off until ymd is registered in Cloudflare: see [`Client::ymd`].

use super::api::{Api, Failure};
use super::door::Door;
use super::permission::{Permission, Person, Way};
use super::{open, CloudEnv, Pace};
use crate::addon::Later;
use base64::prelude::{Engine as _, BASE64_URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use url::Url;

/// The number of ymd in Cloudflare. It is no secret: every program has its own in sight.
const REGISTERED: Option<&str> = None;
/// All it needs: to see and change the servers of the account.
const SCOPE: &str = "workers-scripts.write";
/// Where the person sees what they let in, and takes it away.
const PAGE: &str = "https://dash.cloudflare.com/?to=/profile/access-management/authorization";

/// Who asks Cloudflare for a permission.
#[derive(Debug, Clone)]
pub struct Client {
    pub id: String,
}

impl Client {
    /// ymd, once it is registered as a program without secrets (`token_endpoint_auth_method`
    /// `none`) whose answers go to `http://127.0.0.1/cloudflare`, in any port.
    pub(super) fn ymd() -> Option<Self> {
        REGISTERED.map(|id| Self { id: id.to_owned() })
    }
}

pub(super) struct SignIn {
    pub client: Client,
    /// Where Cloudflare asks the person.
    pub dash: String,
    pub env: Arc<dyn CloudEnv>,
    pub api: Arc<Api>,
    pub pace: Pace,
}

/// What the browser brought, and what goes with it.
struct Given {
    code: String,
    verifier: String,
    address: String,
}

impl SignIn {
    async fn wait(&self, show: &(dyn Fn(String) + Send + Sync)) -> Result<Given, Failure> {
        let secret = || super::kept::random().map_err(|e| Failure::refused(e.to_string()));
        let (state, verifier) = (secret()?, secret()?);
        let closed = |e: std::io::Error| Failure::refused(format!("no answer can come: {e}"));
        let door = Door::open(state.clone(), self.env.english())
            .await
            .map_err(closed)?;
        let address = door.address().to_owned();
        let page = self.page_for(&address, &state, &verifier)?;
        show(page.clone());
        open(&self.env, page).await?;
        let code = door.answer().await?;
        Ok(Given {
            code,
            verifier,
            address,
        })
    }

    fn page_for(&self, address: &str, state: &str, verifier: &str) -> Result<String, Failure> {
        let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(verifier));
        let asked = [
            ("response_type", "code"),
            ("client_id", &self.client.id),
            ("redirect_uri", address),
            ("scope", SCOPE),
            ("state", state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ];
        let page = Url::parse_with_params(&format!("{}/oauth2/auth", self.dash), asked);
        Ok(page.map_err(|e| Failure::refused(e.to_string()))?.into())
    }

    async fn redeem(&self, given: &Given) -> Result<Permission, Failure> {
        let form = [
            ("grant_type", "authorization_code"),
            ("code", &given.code),
            ("redirect_uri", &given.address),
            ("client_id", &self.client.id),
            ("code_verifier", &given.verifier),
        ];
        self.api.redeem(&form).await
    }
}

impl Way for SignIn {
    fn ask<'a>(&'a self, person: Person<'a>) -> Later<'a, Result<Option<Permission>, Failure>> {
        Box::pin(async move {
            let given = tokio::select! {
                biased;
                () = person.gone.wait() => return Ok(None),
                given = tokio::time::timeout(self.pace.sign_in, self.wait(person.show)) => {
                    given.unwrap_or_else(|_| Err(super::nobody()))?
                }
            };
            self.redeem(&given).await.map(Some)
        })
    }

    fn check<'a>(&'a self, _: &'a Permission) -> Later<'a, Result<(), Failure>> {
        Box::pin(std::future::ready(Ok(())))
    }

    fn give_back(&self, permission: Permission) -> Later<'_, bool> {
        Box::pin(async move {
            let mut all = true;
            for secret in permission.secrets() {
                if let Err(e) = self.api.revoke(&self.client.id, secret).await {
                    log::warn!(
                        "rooms: the permission could not be given back: {}",
                        e.kind()
                    );
                    all = false;
                }
            }
            all
        })
    }

    fn page(&self) -> &'static str {
        PAGE
    }
}
