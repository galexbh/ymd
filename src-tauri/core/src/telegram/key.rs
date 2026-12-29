//! The key BotFather gives for a bot, and where it is kept.
//!
//! Whoever has it can read what is written to the bot and write in its name. It is only in the
//! memory of ymd and in the keychain of the system: `Debug` hides it, and there is no way to
//! print it by accident.

use sha2::{Digest, Sha256};
use std::fmt;

/// The largest text looked at: whatever is longer is something else that was copied.
const TEXT_MAX: usize = 128;

/// Without `Clone`: whoever needs it shares the only copy there is in memory.
#[derive(PartialEq, Eq)]
pub struct Key(String);

impl Key {
    /// `text` if it is a key and nothing else: the number of the bot, a colon and what is secret.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.len() > TEXT_MAX {
            return None;
        }
        let (bot, secret) = text.split_once(':')?;
        let secret_char = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_');
        let is_key = (5..=20).contains(&bot.len())
            && bot.bytes().all(|b| b.is_ascii_digit())
            && secret.len() >= 30
            && secret.bytes().all(secret_char);
        is_key.then(|| Self(text.to_owned()))
    }

    /// For the address of a request and for the keychain, and nowhere else.
    pub fn secret(&self) -> &str {
        &self.0
    }

    /// Tells this key from another one without keeping either.
    pub fn print(&self) -> Print {
        Print(Sha256::digest(&self.0).into())
    }
}

/// The fingerprint of a key, which can't be turned back into it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Print([u8; 32]);

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(hidden)")
    }
}

/// What is kept in the keychain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secret {
    /// The key of the bot.
    Bot,
    /// The data of the person's app ([`super::app`]).
    App,
}

impl Secret {
    /// The name of its entry. It can't be that of an account, which has no spaces
    /// (`auth::keychain::normalize_key`).
    pub fn entry(self) -> &'static str {
        match self {
            Self::Bot => "telegram bot",
            Self::App => "telegram app",
        }
    }
}

/// Where the secrets outlive ymd. Faked in tests, which never touch the real keychain. May block:
/// the person can be asked to unlock it.
pub trait KeyStore: Send + Sync {
    fn get(&self, which: Secret) -> anyhow::Result<Option<String>>;
    fn set(&self, which: Secret, secret: &str) -> anyhow::Result<()>;
    fn delete(&self, which: Secret) -> anyhow::Result<()>;
}

/// The keychain of the system.
#[cfg(not(any(test, feature = "test-support")))]
pub struct SystemKeys;

#[cfg(not(any(test, feature = "test-support")))]
impl SystemKeys {
    fn entry(which: Secret) -> anyhow::Result<keyring::Entry> {
        use anyhow::Context;
        keyring::Entry::new(crate::auth::keychain::SERVICE, which.entry())
            .context("opening the keychain entry")
    }
}

#[cfg(not(any(test, feature = "test-support")))]
impl KeyStore for SystemKeys {
    fn get(&self, which: Secret) -> anyhow::Result<Option<String>> {
        match Self::entry(which)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(anyhow::Error::new(e).context("reading the keychain")),
        }
    }

    fn set(&self, which: Secret, secret: &str) -> anyhow::Result<()> {
        use anyhow::Context;
        Self::entry(which)?
            .set_password(secret)
            .context("writing to the keychain")
    }

    fn delete(&self, which: Secret) -> anyhow::Result<()> {
        match Self::entry(which)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(anyhow::Error::new(e).context("deleting from the keychain")),
        }
    }
}

/// A build for tests has no keychain at all: the secrets last until it closes.
#[cfg(any(test, feature = "test-support"))]
pub struct SystemKeys;

#[cfg(any(test, feature = "test-support"))]
impl KeyStore for SystemKeys {
    fn get(&self, _: Secret) -> anyhow::Result<Option<String>> {
        Ok(None)
    }
    fn set(&self, _: Secret, _: &str) -> anyhow::Result<()> {
        anyhow::bail!("a build for tests has no keychain")
    }
    fn delete(&self, _: Secret) -> anyhow::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: &str = "123456789:AAExampleExampleExampleExampleExamp";

    #[test]
    fn only_a_key_is_a_key() {
        let key = Key::parse(&format!("  {REAL}\r\n")).unwrap();
        assert_eq!(key.secret(), REAL);
        for other in [
            "",
            "123456789",
            "https://t.me/botfather",
            "12:AAExampleExampleExampleExampleExamp",
            "123456789:short",
            "123456789:AAExampleExample ExampleExampleExamp",
            "123456789:AAExampleExample/../ExampleExampleExa",
            "Use this token: 123456789:AAExampleExampleExampleExampleExamp",
            "abcdefghi:AAExampleExampleExampleExampleExamp",
        ] {
            assert_eq!(Key::parse(other), None, "{other}");
        }
        assert_eq!(Key::parse(&format!("{REAL}{}", "a".repeat(200))), None);
    }

    #[test]
    fn it_is_never_printed() {
        let key = Key::parse(REAL).unwrap();
        assert_eq!(
            format!("{key:?} {:?}", Some(&key)),
            "Key(hidden) Some(Key(hidden))"
        );
    }

    /// Accounts and these are entries of the same service.
    #[test]
    fn no_account_can_take_their_entries() {
        for secret in [Secret::Bot, Secret::App] {
            assert!(crate::auth::keychain::normalize_key(secret.entry()).is_err());
        }
    }
}
