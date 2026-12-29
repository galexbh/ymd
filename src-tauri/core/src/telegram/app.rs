//! The data of the person's own Telegram app, from <https://my.telegram.org>: with them their bot
//! can speak straight to Telegram's servers ([`super::direct`]).
//!
//! They are tied to the phone number of the person, so they are kept like the key of the bot: only
//! in memory and in the keychain, and `Debug` hides them. ymd brings none of its own.

use std::fmt;

/// Characters of an `api_hash`.
const HASH: usize = 32;

/// Without `Clone`: whoever needs them shares the only copy there is in memory.
#[derive(PartialEq, Eq)]
pub struct App {
    id: i32,
    hash: String,
}

impl App {
    /// The two of them as the person wrote them, if they look like what they should.
    pub fn parse(id: &str, hash: &str) -> Option<Self> {
        let (id, hash) = (id.trim(), hash.trim());
        // `parse` takes a sign too.
        let digits = !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
        let id = id.parse().ok().filter(|id| digits && *id > 0)?;
        let is_hash = hash.len() == HASH && hash.bytes().all(|b| b.is_ascii_hexdigit());
        is_hash.then(|| Self {
            id,
            hash: hash.to_ascii_lowercase(),
        })
    }

    /// What [`App::for_keychain`] made.
    pub fn from_keychain(text: &str) -> Option<Self> {
        let (id, hash) = text.split_once(':')?;
        Self::parse(id, hash)
    }

    pub fn for_keychain(&self) -> String {
        format!("{}:{}", self.id, self.hash)
    }

    pub fn id(&self) -> i32 {
        self.id
    }

    /// For the login, and nowhere else.
    pub fn secret(&self) -> &str {
        &self.hash
    }
}

impl fmt::Debug for App {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("App(hidden)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn only_what_looks_like_it() {
        let app = App::parse(" 1234567\n", &format!(" {} ", HASH.to_uppercase())).unwrap();
        assert_eq!((app.id(), app.secret()), (1_234_567, HASH));
        for (id, hash) in [
            ("", HASH),
            ("0", HASH),
            ("-5", HASH),
            ("+5", HASH),
            ("12a", HASH),
            ("99999999999", HASH),
            (HASH, "1234567"),
            ("1234567", ""),
            ("1234567", "0123456789abcdef"),
            ("1234567", "0123456789abcdef0123456789abcdeg"),
            ("1234567", "ñ123456789abcdef0123456789abcde"),
        ] {
            assert_eq!(App::parse(id, hash), None, "{id} {hash}");
        }
    }

    #[test]
    fn the_keychain_gives_back_what_it_got() {
        let app = App::parse("1234567", HASH).unwrap();
        assert_eq!(App::from_keychain(&app.for_keychain()), Some(app));
        assert_eq!(App::from_keychain("anything else"), None);
    }

    #[test]
    fn they_are_never_printed() {
        let app = App::parse("1234567", HASH).unwrap();
        assert_eq!(
            format!("{app:?} {:?}", Some(&app)),
            "App(hidden) Some(App(hidden))"
        );
    }
}
