//! ymd's cookie jar at rest: `auth/cookies.txt` is sealed with ChaCha20-Poly1305 under a random
//! 256-bit key kept in the OS keychain (Windows Credential Manager, macOS Keychain, Secret
//! Service). Plain Netscape text only ever exists in memory and in the per-run copy yt-dlp gets
//! (`cookies::ephemeral_copy`, deleted with the job).
//!
//! Why: Chromium encrypts its own cookie store so other programs can't read it. The extension
//! bridge hands those cookies to ymd, so leaving them in a plain file would undo that protection
//! for any program running as the user.
//!
//! When the keychain is unavailable (e.g. Linux without a Secret Service) the jar falls back to a
//! plain owner-only file and says so in the log; such plain files are read as they are.
//!
//! File format: `YMDJAR1\n` ‖ 12-byte nonce ‖ ciphertext+tag, with a fixed associated-data label.

use super::vault::Vault;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

const MAGIC: &[u8] = b"YMDJAR1\n";
const AAD: &[u8] = b"ymd cookies.txt v1";
const NONCE_LEN: usize = 12;
/// Keychain entry holding the hex key. No account can take it
/// ([`super::keychain::normalize_key`]).
pub(super) const KEY_ENTRY: &str = "cookie-jar-key";

pub type JarKey = [u8; 32];

pub fn is_sealed(data: &[u8]) -> bool {
    data.starts_with(MAGIC)
}

/// Encrypt `plain` under `key` with a fresh random nonce.
pub fn seal(key: &JarKey, plain: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut nonce = [0u8; NONCE_LEN];
    getrandom::fill(&mut nonce).map_err(|e| anyhow::anyhow!("no randomness: {e}"))?;
    let cipher = ChaCha20Poly1305::new(&Key::from(*key));
    let body = cipher
        .encrypt(
            &Nonce::from(nonce),
            Payload {
                msg: plain,
                aad: AAD,
            },
        )
        .map_err(|_| anyhow::anyhow!("cookie jar encryption failed"))?;
    let mut out = Vec::with_capacity(MAGIC.len() + NONCE_LEN + body.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&body);
    Ok(out)
}

/// Decrypt a sealed jar; fails on a wrong key, truncation or any tampering.
pub fn open(key: &JarKey, data: &[u8]) -> anyhow::Result<Vec<u8>> {
    let rest = data
        .strip_prefix(MAGIC)
        .ok_or_else(|| anyhow::anyhow!("not a sealed cookie jar"))?;
    let (nonce, body) = rest
        .split_first_chunk::<NONCE_LEN>()
        .filter(|(_, body)| !body.is_empty())
        .ok_or_else(|| anyhow::anyhow!("sealed cookie jar is truncated"))?;
    ChaCha20Poly1305::new(&Key::from(*key))
        .decrypt(
            &Nonce::from(*nonce),
            Payload {
                msg: body,
                aad: AAD,
            },
        )
        .map_err(|_| {
            anyhow::anyhow!("the cookie jar can't be decrypted (key changed or file altered)")
        })
}

/// Plain text of a jar file's bytes: sealed jars need `key`; plain (no-keychain) files pass through.
pub fn decode(data: &[u8], key: Option<&JarKey>) -> anyhow::Result<Vec<u8>> {
    if !is_sealed(data) {
        return Ok(data.to_vec());
    }
    let key = key.ok_or_else(|| {
        anyhow::anyhow!("the cookie jar is encrypted but the keychain key is unavailable")
    })?;
    open(key, data)
}

/// Bytes to store for `plain`: sealed when a key is available, else the plain text.
pub fn encode(plain: &[u8], key: Option<&JarKey>) -> anyhow::Result<Vec<u8>> {
    match key {
        Some(k) => seal(k, plain),
        None => Ok(plain.to_vec()),
    }
}

fn parse_hex_key(hex_key: &str) -> Option<JarKey> {
    let bytes = hex::decode(hex_key.trim()).ok()?;
    bytes.try_into().ok()
}

/// The key to use after writing `written`: the one the keychain holds now when it reads back
/// as a valid key (another process may have stored its own meanwhile), else `written`.
fn settle_key(written: JarKey, read_back: Option<&str>) -> JarKey {
    read_back.and_then(parse_hex_key).unwrap_or(written)
}

fn new_key() -> anyhow::Result<JarKey> {
    let mut k = [0u8; 32];
    getrandom::fill(&mut k).map_err(|e| anyhow::anyhow!("no randomness: {e}"))?;
    Ok(k)
}

/// The key there is in `vault`, created on first use. `None` when the keychain can't be used.
pub fn key_in(vault: &dyn Vault) -> Option<JarKey> {
    match vault.get(KEY_ENTRY) {
        Ok(Some(hex_key)) => match parse_hex_key(&hex_key) {
            Some(k) => return Some(k),
            None => log::warn!("cookie jar: keychain key is malformed; creating a new one"),
        },
        Ok(None) => {}
        Err(e) => {
            log::warn!("cookie jar: keychain unavailable, storing cookies unencrypted: {e:#}");
            return None;
        }
    }
    let key = new_key().ok()?;
    match vault.set(KEY_ENTRY, &hex::encode(key)) {
        // Two first runs (the app and a native host, or two hosts) can race to create the key:
        // whichever write landed last is the key everyone uses, so read it back.
        Ok(()) => Some(settle_key(
            key,
            vault.get(KEY_ENTRY).ok().flatten().as_deref(),
        )),
        Err(e) => {
            log::warn!(
                "cookie jar: cannot save a key in the keychain, storing cookies unencrypted: {e:#}"
            );
            None
        }
    }
}

/// How long a keychain that did not answer is left alone. Each look can take seconds, or ask the
/// person to unlock it.
const RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(60);

/// The key, once there is one, and when it was last looked for in vain.
#[derive(Default)]
struct Cached {
    key: Option<JarKey>,
    failed: Option<Instant>,
}

impl Cached {
    /// The key it has, or else what `look` finds. Not finding one is not for ever: the keychain
    /// may only be locked, and ymd can go on running for days.
    fn get(&mut self, now: Instant, look: impl FnOnce() -> Option<JarKey>) -> Option<JarKey> {
        let wait = self
            .failed
            .is_some_and(|at| now.saturating_duration_since(at) < RETRY_AFTER);
        if self.key.is_none() && !wait {
            self.key = look();
            self.failed = self.key.is_none().then_some(now);
        }
        self.key
    }
}

/// The key for this process (looked up until it is found). Test builds never touch the real keychain: they
/// use `YMD_JAR_KEY` (64 hex chars) when set, and plain files otherwise.
pub fn key() -> Option<JarKey> {
    static KEY: Mutex<Cached> = Mutex::new(Cached {
        key: None,
        failed: None,
    });
    let mut cached = KEY.lock().unwrap_or_else(PoisonError::into_inner);
    cached.get(Instant::now(), || {
        #[cfg(any(test, feature = "test-support"))]
        {
            std::env::var("YMD_JAR_KEY")
                .ok()
                .and_then(|k| parse_hex_key(&k))
        }
        #[cfg(not(any(test, feature = "test-support")))]
        {
            key_in(&super::vault::SystemVault::default())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::super::vault::MemoryVault;
    use super::*;

    const K: JarKey = [7u8; 32];

    #[test]
    fn a_locked_keychain_is_asked_again_later() {
        let mut cached = Cached::default();
        let start = Instant::now();
        assert_eq!(cached.get(start, || None), None);
        // Not at once.
        assert_eq!(cached.get(start, || unreachable!()), None);
        let later = start + RETRY_AFTER;
        assert_eq!(cached.get(later, || Some(K)), Some(K));
        // Known now: it isn't asked any more.
        assert_eq!(cached.get(later, || unreachable!()), Some(K));
    }

    const TEXT: &[u8] =
        b"# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t0\tSID\tsecret\n";

    #[test]
    fn round_trip_hides_the_plain_text() {
        let sealed = seal(&K, TEXT).unwrap();
        assert!(is_sealed(&sealed));
        assert!(!sealed.windows(6).any(|w| w == b"secret"));
        assert!(!sealed.windows(3).any(|w| w == b"SID"));
        assert_eq!(open(&K, &sealed).unwrap(), TEXT);
    }

    #[test]
    fn every_seal_uses_a_fresh_nonce() {
        assert_ne!(seal(&K, TEXT).unwrap(), seal(&K, TEXT).unwrap());
    }

    #[test]
    fn wrong_key_truncation_and_tampering_fail() {
        let sealed = seal(&K, TEXT).unwrap();
        assert!(open(&[8u8; 32], &sealed).is_err());
        assert!(open(&K, &sealed[..MAGIC.len() + NONCE_LEN]).is_err());
        for i in [MAGIC.len(), MAGIC.len() + NONCE_LEN, sealed.len() - 1] {
            let mut bad = sealed.clone();
            bad[i] ^= 1;
            assert!(open(&K, &bad).is_err(), "byte {i}");
        }
        assert!(open(&K, TEXT).is_err());
    }

    #[test]
    fn decode_and_encode_with_and_without_a_key() {
        // plain (no-keychain) files pass through
        assert_eq!(decode(TEXT, Some(&K)).unwrap(), TEXT);
        assert_eq!(decode(TEXT, None).unwrap(), TEXT);
        // sealed needs the key
        let sealed = encode(TEXT, Some(&K)).unwrap();
        assert_eq!(decode(&sealed, Some(&K)).unwrap(), TEXT);
        assert!(decode(&sealed, None).is_err());
        // no key: stored plain
        assert_eq!(encode(TEXT, None).unwrap(), TEXT);
    }

    #[test]
    fn first_run_race_uses_the_stored_key() {
        let mine = [1u8; 32];
        let theirs = [2u8; 32];
        assert_eq!(settle_key(mine, Some(&hex::encode(theirs))), theirs);
        assert_eq!(settle_key(mine, Some(&hex::encode(mine))), mine);
        assert_eq!(settle_key(mine, Some("garbage")), mine);
        assert_eq!(settle_key(mine, None), mine);
    }

    #[test]
    fn the_key_is_made_once_and_kept() {
        let vault = MemoryVault::default();
        let key = key_in(&vault).unwrap();
        assert_eq!(vault.has(KEY_ENTRY).unwrap(), hex::encode(key));
        assert_eq!(key_in(&vault), Some(key));
    }

    /// What was sealed with the one before cannot be read, and the next sync seals it again.
    #[test]
    fn a_malformed_key_is_made_again() {
        let vault = MemoryVault::default();
        for malformed in ["", "abcd", &"z".repeat(64), &"0".repeat(66)] {
            vault.set(KEY_ENTRY, malformed).unwrap();
            let key = key_in(&vault).unwrap();
            assert_eq!(vault.has(KEY_ENTRY).unwrap(), hex::encode(key));
            assert_eq!(key_in(&vault), Some(key));
        }
    }

    /// Another one would leave the cookies there are without the key that opens them.
    #[test]
    fn a_locked_keychain_gives_no_key_and_keeps_its_own() {
        let vault = MemoryVault::default();
        let key = key_in(&vault).unwrap();
        vault.lock(true);
        assert_eq!(key_in(&vault), None);
        vault.lock(false);
        assert_eq!(key_in(&vault), Some(key));
    }

    #[test]
    fn hex_keys() {
        assert_eq!(parse_hex_key(&hex::encode(K)), Some(K));
        assert_eq!(parse_hex_key("abcd"), None);
        assert_eq!(parse_hex_key("zz"), None);
    }
}
