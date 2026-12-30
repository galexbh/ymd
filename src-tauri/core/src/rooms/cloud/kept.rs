//! What ymd keeps of the server it put in the account of the person: where it is, and the key that
//! opens rooms in it.
//!
//! Whoever has the key can open rooms on the account of its owner, so it is only in memory and in
//! the keychain of the system. It has no `Debug`: nothing can print it by accident.

use base64::prelude::{Engine as _, BASE64_URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};

/// The end of every address of the free plan.
const WORKERS: &str = ".workers.dev";
/// Bytes of what nobody may guess.
const SECRET: usize = 32;
/// Characters it takes in base64url.
const SECRET_CHARS: usize = 43;

/// A new text that nobody can guess.
pub(super) fn random() -> Result<String, getrandom::Error> {
    let mut bytes = [0; SECRET];
    getrandom::fill(&mut bytes)?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

/// The key of the owner of a server.
#[derive(PartialEq, Eq)]
pub struct HostKey(String);

impl HostKey {
    pub(super) fn new() -> Result<Self, getrandom::Error> {
        random().map(Self)
    }

    /// The same one, for the server that comes after the one that has it.
    pub(super) fn again(&self) -> Self {
        Self(self.0.clone())
    }

    fn parse(text: String) -> Option<Self> {
        let is_key = text.len() == SECRET_CHARS
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
        is_key.then_some(Self(text))
    }

    /// For the header that opens a room and for the server itself, and nowhere else.
    pub fn secret(&self) -> &str {
        &self.0
    }
}

/// A server ymd put somewhere, and that answered.
#[derive(PartialEq, Eq)]
pub struct HostServer {
    /// `ymd-rooms.<account>.workers.dev`
    pub host: String,
    pub key: HostKey,
    /// The account of Cloudflare it is in.
    pub(super) account: String,
    /// [`super::VERSION`] of the ymd that put it there.
    pub(super) version: u32,
}

/// The same, in the keychain.
#[derive(Serialize, Deserialize)]
struct Entry<'a> {
    host: std::borrow::Cow<'a, str>,
    key: std::borrow::Cow<'a, str>,
    account: std::borrow::Cow<'a, str>,
    version: u32,
}

impl HostServer {
    pub(super) fn from_keychain(text: &str) -> Option<Self> {
        let entry: Entry<'_> = serde_json::from_str(text).ok()?;
        let key = HostKey::parse(entry.key.into_owned())?;
        let (host, account) = (entry.host.into_owned(), entry.account.into_owned());
        (is_host(&host) && is_account(&account)).then_some(Self {
            host,
            key,
            account,
            version: entry.version,
        })
    }

    pub(super) fn for_keychain(&self) -> serde_json::Result<String> {
        serde_json::to_string(&Entry {
            host: self.host.as_str().into(),
            key: self.key.secret().into(),
            account: self.account.as_str().into(),
            version: self.version,
        })
    }
}

/// The address of the server `name` in an account whose servers end in `subdomain`.
pub(super) fn host(name: &str, subdomain: &str) -> Option<String> {
    let host = format!("{name}.{subdomain}{WORKERS}").to_ascii_lowercase();
    is_host(&host).then_some(host)
}

/// Two names and the end: nothing else can be an address ymd connects to.
fn is_host(host: &str) -> bool {
    let names = host.strip_suffix(WORKERS).and_then(|h| h.split_once('.'));
    names.is_some_and(|(server, account)| is_label(server) && is_label(account))
}

/// A name between two dots.
fn is_label(label: &str) -> bool {
    let letters = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    (1..=63).contains(&label.len())
        && label.bytes().all(letters)
        && !label.starts_with('-')
        && !label.ends_with('-')
}

/// It is part of the address of what ymd asks Cloudflare for.
pub(super) fn is_account(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Where it outlives ymd. Faked in tests, which never touch the real keychain. May block: the
/// person can be asked to unlock it.
pub trait ServerStore: Send + Sync {
    fn get(&self) -> anyhow::Result<Option<String>>;
    fn set(&self, server: &str) -> anyhow::Result<()>;
    fn delete(&self) -> anyhow::Result<()>;
}

/// The keychain of the system.
pub struct SystemStore;

#[cfg(not(any(test, feature = "test-support")))]
impl SystemStore {
    /// It can't be that of an account, which has no spaces (`auth::keychain::normalize_key`).
    const ENTRY: &str = "room server";

    fn entry() -> anyhow::Result<keyring::Entry> {
        use anyhow::Context;
        keyring::Entry::new(crate::auth::keychain::SERVICE, Self::ENTRY)
            .context("opening the keychain entry")
    }
}

#[cfg(not(any(test, feature = "test-support")))]
impl ServerStore for SystemStore {
    fn get(&self) -> anyhow::Result<Option<String>> {
        match Self::entry()?.get_password() {
            Ok(server) => Ok(Some(server)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(anyhow::Error::new(e).context("reading the keychain")),
        }
    }

    fn set(&self, server: &str) -> anyhow::Result<()> {
        use anyhow::Context;
        Self::entry()?
            .set_password(server)
            .context("writing to the keychain")
    }

    fn delete(&self) -> anyhow::Result<()> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(anyhow::Error::new(e).context("deleting from the keychain")),
        }
    }
}

/// A build for tests has no keychain at all: the server is known until it closes.
#[cfg(any(test, feature = "test-support"))]
impl ServerStore for SystemStore {
    fn get(&self) -> anyhow::Result<Option<String>> {
        Ok(None)
    }
    fn set(&self, _: &str) -> anyhow::Result<()> {
        anyhow::bail!("a build for tests has no keychain")
    }
    fn delete(&self) -> anyhow::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCOUNT: &str = "023e105f4ecef8ad9ca31a8372d0c353";

    #[test]
    fn the_keychain_gives_back_what_it_got() {
        let server = HostServer {
            host: host("ymd-rooms", "ymd-abcdefgh").unwrap(),
            key: HostKey::new().unwrap(),
            account: ACCOUNT.into(),
            version: 3,
        };
        let text = server.for_keychain().unwrap();
        assert!(HostServer::from_keychain(&text) == Some(server));
        let other = |from: &str, to: &str| text.replace(from, to);
        for wrong in [
            String::new(),
            "{}".into(),
            other("ymd-rooms.", "ymd-rooms/"),
            other(".workers.dev", ".example.com"),
            other(ACCOUNT, "../../user"),
            other("\"key\":\"", "\"key\":\"a"),
        ] {
            assert!(HostServer::from_keychain(&wrong).is_none(), "{wrong}");
        }
    }

    #[test]
    fn keys_are_never_the_same() {
        let (one, other) = (HostKey::new().unwrap(), HostKey::new().unwrap());
        assert_eq!(one.secret().len(), SECRET_CHARS);
        assert!(one != other);
    }

    #[test]
    fn only_an_address_of_workers_is_one() {
        assert_eq!(
            host("ymd-rooms", "Ana").as_deref(),
            Some("ymd-rooms.ana.workers.dev")
        );
        let long = "a".repeat(64);
        for name in ["", "a.b", "a/b", "a@b", "a b", "-a", "a-", "ñ", &long] {
            assert_eq!(host("ymd-rooms", name), None, "{name}");
        }
        for text in ["workers.dev", ".workers.dev", "a.workers.dev", "a.b.c"] {
            assert!(!is_host(text), "{text}");
        }
    }

    /// Accounts and this are entries of the same service.
    #[test]
    fn no_account_can_take_its_entry() {
        assert!(crate::auth::keychain::normalize_key("room server").is_err());
    }
}
