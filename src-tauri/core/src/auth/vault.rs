//! The keychain of the system (Credential Manager / Keychain / Secret Service), and the only door to
//! it.
//!
//! Each secret is an entry of the service [`SERVICE`]. Who keeps one gives it its name and knows what
//! is in it: an account ([`super::keychain`]), the key of the cookies ([`super::jar`]), and whatever
//! else ymd has to remember and nobody else may read.

use anyhow::Context;
use std::collections::HashMap;

/// Whose the entries are. With another one, what people already have in their keychain is lost, and
/// so it is with another name for an entry.
pub const SERVICE: &str = "ymd";
/// The same in a build for tests, which never reaches the entries of who runs them.
const TEST_SERVICE: &str = "ymd-test";

/// Where the secrets outlive ymd. Faked in tests, which never touch the real one. May block: the
/// person can be asked to unlock it.
pub trait Vault: Send + Sync {
    /// The secret of `entry`, if there is one.
    fn get(&self, entry: &str) -> anyhow::Result<Option<String>>;
    fn set(&self, entry: &str, secret: &str) -> anyhow::Result<()>;
    /// It may not be there any more.
    fn delete(&self, entry: &str) -> anyhow::Result<()>;
    /// The names of all of them, in order. It is the keychain that says them, and not what ymd wrote
    /// down about them, which can be missing. One that it cannot name is an error: nobody may believe
    /// that there are no more.
    fn list(&self) -> anyhow::Result<Vec<String>>;
}

/// The keychain of the system.
pub struct SystemVault {
    service: &'static str,
}

impl Default for SystemVault {
    fn default() -> Self {
        let tests = cfg!(any(test, feature = "test-support"));
        let service = if tests { TEST_SERVICE } else { SERVICE };
        Self { service }
    }
}

impl SystemVault {
    fn entry(&self, name: &str) -> anyhow::Result<keyring::Entry> {
        keyring::Entry::new(self.service, name).context("opening the keychain entry")
    }

    /// The entries that look like those of the service.
    fn search(&self) -> keyring_core::Result<Vec<keyring_core::Entry>> {
        // Windows only has one name for each, `<entry>.<service>`.
        #[cfg(windows)]
        let ending = format!(r"\.{}$", regex::escape(self.service));
        #[cfg(windows)]
        let what = HashMap::from([("pattern", ending.as_str())]);
        #[cfg(not(windows))]
        let what = HashMap::from([("service", self.service)]);
        keyring_core::Entry::search(&what)
    }
}

/// What Windows keeps apart of an entry, besides the name that joins it to its service.
#[cfg(windows)]
fn its_user(entry: &keyring_core::Entry) -> keyring_core::Result<Option<String>> {
    Ok(entry.get_attributes()?.remove("username"))
}

/// The other systems do not join them.
#[cfg(not(windows))]
fn its_user(_: &keyring_core::Entry) -> keyring_core::Result<Option<String>> {
    Ok(None)
}

/// The name of an entry that was found, if it is one of `service`. Where the two are joined, `a.b.ymd`
/// is the entry `a.b` of ymd, but also the `a` of a program called `b.ymd`: `user` tells them apart.
fn name_in(service: &str, found: (String, String), user: Option<&str>) -> Option<String> {
    let (its_service, name) = found;
    let is_its = its_service == service && user.is_none_or(|user| user == name);
    is_its.then_some(name)
}

impl Vault for SystemVault {
    fn get(&self, entry: &str) -> anyhow::Result<Option<String>> {
        match self.entry(entry)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e).context("reading the keychain"),
        }
    }

    fn set(&self, entry: &str, secret: &str) -> anyhow::Result<()> {
        let entry = self.entry(entry)?;
        entry
            .set_password(secret)
            .context("writing to the keychain")
    }

    fn delete(&self, entry: &str) -> anyhow::Result<()> {
        match self.entry(entry)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e).context("deleting from the keychain"),
        }
    }

    fn list(&self) -> anyhow::Result<Vec<String>> {
        // `keyring` opens the one of the system, and `keyring_core` is who can look in it.
        if let Err(e) = keyring::Entry::store_status() {
            anyhow::bail!("opening the keychain: {e}");
        }
        let mut names = Vec::new();
        for entry in self.search().context("looking in the keychain")? {
            let found = entry.get_specifiers();
            let found = found.context("the keychain does not name one of its entries")?;
            let user = match its_user(&entry) {
                Ok(user) => user,
                // It went meanwhile, or it is of a kind that ymd does not write.
                Err(keyring_core::Error::NoEntry) => continue,
                Err(e) => return Err(e).context("looking at an entry of the keychain"),
            };
            names.extend(name_in(self.service, found, user.as_deref()));
        }
        names.sort_unstable();
        names.dedup();
        Ok(names)
    }
}

/// One in memory, for the tests.
#[cfg(any(test, feature = "test-support"))]
pub use memory::MemoryVault;

#[cfg(any(test, feature = "test-support"))]
mod memory {
    use super::Vault;
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Mutex, MutexGuard, PoisonError};

    #[derive(Default)]
    pub struct MemoryVault {
        kept: Mutex<BTreeMap<String, String>>,
        looks: AtomicUsize,
        locked: AtomicBool,
        holds: AtomicBool,
    }

    impl MemoryVault {
        /// Nothing can be done with it until it is unlocked.
        pub fn lock(&self, locked: bool) {
            self.locked.store(locked, Ordering::SeqCst);
        }

        /// It still gives what it has, but nothing can be taken out.
        pub fn hold(&self) {
            self.holds.store(true, Ordering::SeqCst);
        }

        /// Times that somebody asked for a secret.
        pub fn looks(&self) -> usize {
            self.looks.load(Ordering::SeqCst)
        }

        /// What there is, for a test to look at: also with it locked, and it does not count.
        pub fn has(&self, entry: &str) -> Option<String> {
            self.entries().get(entry).cloned()
        }

        fn entries(&self) -> MutexGuard<'_, BTreeMap<String, String>> {
            let kept = self.kept.lock();
            kept.unwrap_or_else(PoisonError::into_inner)
        }

        fn open(&self) -> anyhow::Result<()> {
            let locked = self.locked.load(Ordering::SeqCst);
            anyhow::ensure!(!locked, "the keychain is locked");
            Ok(())
        }
    }

    impl Vault for MemoryVault {
        fn get(&self, entry: &str) -> anyhow::Result<Option<String>> {
            self.looks.fetch_add(1, Ordering::SeqCst);
            self.open()?;
            Ok(self.has(entry))
        }

        fn set(&self, entry: &str, secret: &str) -> anyhow::Result<()> {
            self.open()?;
            self.entries().insert(entry.into(), secret.into());
            Ok(())
        }

        fn delete(&self, entry: &str) -> anyhow::Result<()> {
            self.open()?;
            let holds = self.holds.load(Ordering::SeqCst);
            anyhow::ensure!(!holds, "the keychain lets go of nothing");
            self.entries().remove(entry);
            Ok(())
        }

        fn list(&self) -> anyhow::Result<Vec<String>> {
            self.open()?;
            Ok(self.entries().keys().cloned().collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_for_tests_has_its_own_service() {
        assert_eq!(SystemVault::default().service, TEST_SERVICE);
        assert_ne!(SERVICE, TEST_SERVICE);
    }

    #[test]
    fn only_the_entries_of_ymd_are_its_own() {
        let name = |service: &str, name: &str, user: Option<&str>| {
            name_in(SERVICE, (service.into(), name.into()), user)
        };
        // Linux and macOS.
        assert_eq!(name("ymd", "twitch.tv", None).unwrap(), "twitch.tv");
        for other in ["", "ymd-test", "YMD", "a.ymd"] {
            assert_eq!(name(other, "twitch.tv", None), None, "{other}");
        }
        // Windows.
        let twitch = Some("twitch.tv");
        assert_eq!(name("ymd", "twitch.tv", twitch).unwrap(), "twitch.tv");
        assert_eq!(name("ymd", "twitch.tv", Some("twitch")), None);
    }

    /// Touches the real one: run locally with `cargo test -p ymd-core -- --ignored the_system_`.
    #[test]
    #[ignore = "needs a real OS keychain"]
    fn the_system_lists_what_it_keeps() {
        let vault = SystemVault::default();
        let id = uuid::Uuid::new_v4().simple();
        let entries = [format!("a.b-{id}"), format!("with space {id}")];
        for entry in &entries {
            vault.set(entry, "secret").unwrap();
        }
        let listed = vault.list().unwrap();
        for entry in &entries {
            assert!(listed.contains(entry), "{listed:?}");
            vault.delete(entry).unwrap();
        }
        let listed = vault.list().unwrap();
        assert!(!listed.iter().any(|name| entries.contains(name)));
    }
}
