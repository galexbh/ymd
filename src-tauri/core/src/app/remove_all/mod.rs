//! Removing ymd from a computer: everything but the downloads (`docs/specs/desinstalar.md`).
//!
//! It is no method of [`App`]: opening ymd makes its folders and its catalog. It runs in a process of
//! its own, with ymd closed, and it neither connects to anything nor writes logs, which would make
//! the folder again.
//!
//! The order matters. First nobody else may be using ymd ([`crate::lock`]), then the browsers forget
//! it, then the keys go, and only without them the files: if the keychain refuses, nothing that they
//! open has been lost. What says which files are downloads and where the tools are goes at the end,
//! and only if nothing is left that it says something of: this can be done again.

mod erase;
pub mod installers;
mod inventory;

use self::inventory::{something_else, Inventory, Note, Part};
use super::{blocking, App};
use crate::auth::vault::Vault;
use crate::auth::{jar, keychain};
use crate::model::{CmdResult, RemovalPreview};
use crate::paths::IDENTIFIER;
use crate::rooms::cloud;
use crate::telegram::key::Secret;
use crate::{lock, paths};
use anyhow::{ensure, Context};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

/// Where the system says that the things of ymd go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    pub data: PathBuf,
    /// The same one in Windows and macOS.
    pub config: PathBuf,
    /// The folder of tools of ymd itself, whatever the settings say.
    pub tools: PathBuf,
    /// What the window keeps by itself. Each one goes whole.
    pub window: Vec<PathBuf>,
    /// Where the updates leave their installers.
    pub temp: Option<PathBuf>,
}

impl Places {
    /// Whether they can only be those of ymd. A wrong variable of the system must not lead anywhere
    /// else.
    fn are_of_ymd(&self) -> bool {
        let is_folder = |folder: &PathBuf| folder.is_absolute() && folder.ends_with(IDENTIFIER);
        let names_it = |path: &PathBuf| {
            let mut names = path
                .components()
                .map(|name| name.as_os_str().to_string_lossy());
            path.is_absolute() && names.any(|name| name.starts_with(IDENTIFIER))
        };
        is_folder(&self.data)
            && is_folder(&self.config)
            && self.tools.is_absolute()
            && self.window.iter().all(names_it)
    }
}

/// What the person is told that goes, or that could not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Browsers,
    Tools,
    Songs,
    Data,
    Installers,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Done {
        /// The person said that the keys stay.
        keys_stay: bool,
        /// Something stays that nobody can say is of ymd, or that cannot be reached now.
        something_stays: bool,
    },
    /// ymd is open. Nothing went.
    Open,
    /// The keychain refused. What the keys open is still there.
    Keychain,
    /// Something could not be deleted. Each kind once.
    Left(Vec<Kind>),
    /// Nobody knows where the folder of ymd is. Nothing went.
    NoFolder,
}

impl Outcome {
    /// What the process answers with: the uninstaller of Windows reads it (`windows/hooks.nsh`).
    pub fn code(&self) -> i32 {
        match self {
            Self::Done {
                something_stays: true,
                ..
            } => 7,
            Self::Done {
                keys_stay: true, ..
            } => 6,
            Self::Done { .. } => 0,
            Self::Open => 2,
            Self::Keychain => 3,
            Self::Left(_) => 4,
            Self::NoFolder => 5,
        }
    }
}

/// How long it waits for each thing.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    /// For ymd to close.
    pub open: Duration,
    /// For the keychain, which can be asking the person.
    pub keychain: Duration,
    /// For the system to let go of files that were just in use.
    pub files: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            open: Duration::from_secs(10),
            keychain: Duration::from_secs(120),
            files: Duration::from_secs(10),
        }
    }
}

pub struct Removal<'a> {
    pub places: &'a Places,
    pub vault: Arc<dyn Vault>,
    /// Makes the browsers forget ymd, given the folder of its data.
    pub forget_in_browsers: &'a dyn Fn(&Path) -> io::Result<()>,
    pub keep_keys: bool,
    pub patience: Patience,
}

impl Removal<'_> {
    /// Removes everything. It can be done again: what is not there is no error. May block for as
    /// long as its patience says.
    pub fn run(self) -> Outcome {
        let Self {
            places, patience, ..
        } = self;
        if !places.are_of_ymd() {
            return Outcome::NoFolder;
        }
        let alone = match lock::alone(&places.data, patience.open) {
            Ok(Some(alone)) => alone,
            Ok(None) => return Outcome::Open,
            Err(_) => return Outcome::Left(vec![Kind::Data]),
        };
        let mut left = Vec::new();
        if (self.forget_in_browsers)(&places.data).is_err() {
            left.push(Kind::Browsers);
        }
        if !self.keep_keys && forget_keys(self.vault, patience.keychain).is_err() {
            return Outcome::Keychain;
        }
        let Ok(Inventory {
            mut parts,
            folders,
            stays,
            guards,
            unread,
        }) = Inventory::of(places)
        else {
            return Outcome::Left(vec![Kind::Data]);
        };
        left.extend(unread);
        let temp = places.temp.as_deref();
        let installers = temp.map(|temp| installers::left_in(temp, Duration::ZERO));
        let installers = installers.into_iter().flatten();
        parts.extend(installers.map(|path| Part::new(Kind::Installers, path)));
        let (mut notes, parts): (Vec<_>, Vec<_>) =
            parts.into_iter().partition(|part| part.note.is_some());
        left.extend(erase_all(parts, patience.files));
        let tools_are_left = left.contains(&Kind::Tools);
        notes.retain(|part| {
            let is_needed = guards || (part.note == Some(Note::Folders) && tools_are_left);
            !is_needed
        });
        left.extend(erase_all(notes, patience.files));
        for folder in &folders {
            // One that somebody has open stays, empty. That is nothing to stop for.
            let _ = erase::erase_empty(folder);
        }
        // The last one: until then nobody can open ymd.
        if alone.leave().is_err() {
            left.push(Kind::Data);
        }
        for folder in [&places.data, &places.config] {
            if erase::erase_empty(folder).is_err() {
                left.push(Kind::Data);
            }
        }
        if !left.is_empty() {
            return Outcome::Left(each_once(left));
        }
        Outcome::Done {
            keys_stay: self.keep_keys,
            something_stays: stays || something_else(places),
        }
    }
}

fn each_once<T: PartialEq>(all: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut once = Vec::new();
    for one in all {
        if !once.contains(&one) {
            once.push(one);
        }
    }
    once
}

/// Deletes what it can, trying again with the rest for a while: Windows holds the files of a program
/// for a moment after it ends. Returns the kinds of what is still there.
fn erase_all(mut parts: Vec<Part>, patience: Duration) -> Vec<Kind> {
    const AGAIN: Duration = Duration::from_millis(200);
    parts.retain(|part| erase::erase(&part.path).is_err());
    let until = Instant::now() + patience;
    while !parts.is_empty() && Instant::now() < until {
        std::thread::sleep(AGAIN);
        parts.retain(|part| erase::erase(&part.path).is_err());
    }
    parts.into_iter().map(|part| part.kind).collect()
}

/// Deletes every secret of ymd from the keychain, which has `patience` to answer.
fn forget_keys(vault: Arc<dyn Vault>, patience: Duration) -> anyhow::Result<()> {
    let (said, heard) = mpsc::channel();
    let is_late = Arc::new(AtomicBool::new(false));
    std::thread::spawn({
        let is_late = Arc::clone(&is_late);
        move || {
            if forget_all(&*vault, &is_late).is_ok() {
                // Nobody may be waiting any more.
                let _ = said.send(());
            }
        }
    });
    let answer = heard.recv_timeout(patience);
    // The person can open ymd again, or say that the keys stay.
    is_late.store(answer.is_err(), Ordering::SeqCst);
    answer.context("the keychain refuses, or does not answer")
}

/// It is the keychain that says which ones there are: the list of accounts of ymd can be damaged.
/// Once it `is_late`, nothing else goes.
fn forget_all(vault: &dyn Vault, is_late: &AtomicBool) -> anyhow::Result<()> {
    let mut ours = vault.list()?;
    ours.retain(|name| is_ours(name));
    // The key of the cookies is the last one: if another one refuses, they still open.
    let (last, others): (Vec<_>, Vec<_>) = ours.iter().partition(|name| *name == jar::KEY_ENTRY);
    for name in others.into_iter().chain(last) {
        ensure!(!is_late.load(Ordering::SeqCst), "nobody waits any more");
        vault.delete(name)?;
    }
    let left = vault.list()?;
    ensure!(
        !left.iter().any(|name| is_ours(name)),
        "some keys are still there"
    );
    Ok(())
}

/// Whether ymd can have written an entry with this name. Another program could call itself the same.
fn is_ours(name: &str) -> bool {
    let fixed = [
        jar::KEY_ENTRY,
        Secret::Bot.entry(),
        Secret::App.entry(),
        cloud::ENTRY,
    ];
    fixed.contains(&name) || keychain::normalize_key(name).is_ok_and(|key| key == name)
}

impl App {
    /// What goes and what stays, for the person to decide. `uninstaller` is whether the one of the
    /// system does it.
    pub async fn removal_preview(
        &self,
        places: Places,
        uninstaller: bool,
    ) -> CmdResult<RemovalPreview> {
        let history = Arc::clone(&self.core.history);
        let sizes = blocking(move || {
            let all = Inventory::of(&places)?;
            let [tools, songs, data] =
                [Kind::Tools, Kind::Songs, Kind::Data].map(|kind| all.bytes(kind));
            anyhow::Ok((tools, songs, data, history.there()?))
        });
        let (tools_bytes, songs_bytes, data_bytes, downloads) = sizes.await?;
        Ok(RemovalPreview {
            tools_bytes,
            songs_bytes,
            data_bytes,
            downloads,
            room_server: self.cloud.server().await.is_ok(),
            telegram_bot: self.telegram.status().bot.is_some(),
            uninstaller,
        })
    }
}

/// Deletes the installers that former updates left, in a thread of its own: the folder of temporaries
/// can have thousands of things. One of the last day could still be in use.
pub fn forget_old_installers() {
    const OLD: Duration = Duration::from_secs(24 * 60 * 60);
    std::thread::spawn(|| {
        let old = installers::left_in(&std::env::temp_dir(), OLD);
        let gone = old.iter().filter(|dir| erase::erase(dir).is_ok()).count();
        if gone > 0 {
            log::info!("removed {gone} installers of former updates");
        }
    });
}

/// The folder of tools of ymd itself.
pub fn own_tools(data: &Path) -> PathBuf {
    paths::default_bin_dir(data)
}
