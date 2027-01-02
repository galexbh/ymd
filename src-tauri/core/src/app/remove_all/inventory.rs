//! What ymd has in this computer, by a closed list: what is not in it is not touched.
//!
//! The folder of the data can have downloads in it (ymd saves there when the system has no folder of
//! videos), so nothing in it is taken for granted.

use super::erase::size;
use super::{Kind, Places};
use crate::deps::former;
use crate::deps::owned::{owned, Owned, Whose};
use crate::history::History;
use crate::paths::{drive_of, is_on, AppPaths};
use crate::{lock, settings};
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// What was downloaded or prepared for Karaoke.
const SONGS: [&str; 3] = ["karaoke", "characters", "venues"];

/// The rest of what ymd writes in its folder, with its name as it is.
const DATA: [&str; 7] = [
    "auth",
    "download-archive.txt",
    "extension",
    "extension.new",
    "logs",
    "native-messaging",
    "tmp",
];

/// What the window keeps in that same folder on Linux.
const WEBKIT: [&str; 13] = [
    "CacheStorage",
    "WebKitCache",
    "alternative-services",
    "applications",
    "cookies",
    "databases",
    "deviceidhashsalts",
    "itp",
    "localstorage",
    "mediakeys",
    "serviceworkers",
    "storage",
    "hsts-storage.sqlite",
];

/// What the system writes in any folder that somebody looks at.
const SYSTEM: [&str; 3] = [".DS_Store", "Thumbs.db", "desktop.ini"];

/// One thing that goes whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub kind: Kind,
    pub path: PathBuf,
}

#[derive(Debug, Default)]
pub struct Inventory {
    pub parts: Vec<Part>,
    /// The folders that go if they are empty by then, the inner ones first.
    pub folders: Vec<PathBuf>,
    /// Something that could be of ymd stays, and it is known beforehand: nobody can say that it is,
    /// it is on a drive that is not there, or there are downloads inside.
    pub stays: bool,
    /// What could not even be looked at.
    pub unread: BTreeSet<Kind>,
}

impl Inventory {
    /// May block (disk).
    pub fn of(places: &Places) -> Self {
        let chosen = settings::chosen_in(&places.config.join(AppPaths::SETTINGS));
        // Before looking at what there is: SQLite makes files next to a catalog that it reads.
        let mut downloads = chosen.downloads;
        downloads.extend(catalog_files(&places.data));
        let mut all = Self::default();
        all.look_at_tools(places, chosen.tools);
        all.look_at_data(places);
        for path in &places.window {
            all.add(Kind::Data, path.clone());
            // The one of Windows is inside the folder of ymd, and the others are that folder.
            let parent = path
                .parent()
                .filter(|parent| parent.ends_with(crate::paths::IDENTIFIER));
            all.folders.extend(parent.map(Path::to_path_buf));
        }
        all.leave_out(&downloads);
        all
    }

    /// How much there is of `kind`. May block (disk).
    pub fn bytes(&self, kind: Kind) -> u64 {
        let parts = self.parts.iter().filter(|part| part.kind == kind);
        parts.map(|part| size(&part.path)).sum()
    }

    fn add(&mut self, kind: Kind, path: PathBuf) {
        let part = Part { kind, path };
        if !self.parts.contains(&part) {
            self.parts.push(part);
        }
    }

    fn look_at_tools(&mut self, places: &Places, chosen: Option<PathBuf>) {
        let own = (places.tools.clone(), Whose::Ymd);
        let others = chosen.into_iter().chain(former::read(&places.config));
        let others = others.map(|folder| (folder, Whose::Person));
        let mut seen: Vec<PathBuf> = Vec::new();
        for (folder, whose) in std::iter::once(own).chain(others) {
            if seen.contains(&folder) {
                continue;
            }
            self.stays |= !is_on(drive_of(&folder).try_exists());
            match owned(&folder, whose) {
                Ok(Owned {
                    parts,
                    folders,
                    unknown,
                }) => {
                    for part in parts {
                        self.add(Kind::Tools, part);
                    }
                    self.folders.extend(folders);
                    self.stays |= unknown;
                }
                Err(_) => {
                    self.unread.insert(Kind::Tools);
                }
            }
            seen.push(folder);
        }
    }

    fn look_at_data(&mut self, places: &Places) {
        for folder in [&places.data, &places.config] {
            let entries = match std::fs::read_dir(folder) {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => {
                    self.unread.insert(Kind::Data);
                    continue;
                }
            };
            for entry in entries.flatten() {
                if let Some(kind) = kind_of(&entry.file_name()) {
                    self.add(kind, entry.path());
                }
            }
        }
    }

    /// The downloads come before anything else: what has one of them inside stays whole.
    fn leave_out(&mut self, downloads: &[PathBuf]) {
        let before = self.parts.len();
        let has_one = |part: &Part| downloads.iter().any(|one| is_under(one, &part.path));
        self.parts.retain(|part| !has_one(part));
        self.stays |= self.parts.len() < before;
    }
}

/// The files that the catalog has. One that cannot be read says nothing: a download is never in a
/// folder that ymd makes for itself, unless somebody chose it, and the settings say that.
fn catalog_files(data: &Path) -> Vec<PathBuf> {
    let file = data.join(AppPaths::CATALOG);
    if !file.is_file() {
        return Vec::new();
    }
    History::files_in(&file).unwrap_or_default()
}

/// What an entry of the folder of the data or of the settings is, if it is of ymd.
fn kind_of(name: &OsStr) -> Option<Kind> {
    let name = name.to_str()?;
    if SONGS.contains(&name) {
        return Some(Kind::Songs);
    }
    let window = cfg!(target_os = "linux") && WEBKIT.contains(&without_log(name));
    let is_data = DATA.contains(&name)
        || SYSTEM.contains(&name)
        || window
        || is_or_was(without_log(name), AppPaths::CATALOG)
        || is_or_was(name, AppPaths::SETTINGS)
        || is_draft_of_settings(name)
        || former::is_its_file(name);
    is_data.then_some(Kind::Data)
}

/// The name of a database, from that of one of the files SQLite keeps next to it.
fn without_log(name: &str) -> &str {
    let log = ["-wal", "-shm"]
        .iter()
        .find_map(|log| name.strip_suffix(log));
    log.unwrap_or(name)
}

/// Whether `name` is `file`, or one that was set aside (`paths::set_aside`).
fn is_or_was(name: &str, file: &str) -> bool {
    name.strip_prefix(file).is_some_and(|rest| {
        rest.is_empty()
            || rest.strip_prefix(".bak-").is_some_and(|when| {
                !when.is_empty() && when.bytes().all(|b| b.is_ascii_digit() || b == b'-')
            })
    })
}

/// `.settings.json.tmp-<id>`, which a save that was cut short leaves.
fn is_draft_of_settings(name: &str) -> bool {
    let id = name
        .strip_prefix('.')
        .and_then(|name| name.strip_prefix(AppPaths::SETTINGS))
        .and_then(|name| name.strip_prefix(".tmp-"));
    id.is_some_and(|id| uuid::Uuid::try_parse(id).is_ok())
}

/// Whether `file` is `folder` or somewhere in it, by its name: the drive of a download can be off,
/// and takes seconds to say so.
fn is_under(file: &Path, folder: &Path) -> bool {
    let mut names = file.components();
    folder.components().all(|folder| {
        names.next().is_some_and(|name| {
            let (name, folder) = (name.as_os_str(), folder.as_os_str());
            // Neither Windows nor macOS tell them apart by their capitals. Where they do, it only
            // means leaving something.
            name == folder
                || name.to_string_lossy().to_lowercase() == folder.to_string_lossy().to_lowercase()
        })
    })
}

/// Whether something is left in the folders of ymd, besides what nobody has been able to delete yet.
pub fn something_else(places: &Places) -> bool {
    let left = |folder: &PathBuf| {
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        entries
            .map(|entry| entry.file_name())
            .any(|name| name != lock::FILE)
    };
    [&places.data, &places.config, &places.tools]
        .into_iter()
        .any(left)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(name: &str) -> Option<Kind> {
        kind_of(OsStr::new(name))
    }

    #[test]
    fn only_what_ymd_writes_is_of_ymd() {
        for name in [
            "auth",
            "history.sqlite3",
            "history.sqlite3-wal",
            "history.sqlite3-shm",
            "history.sqlite3.bak-20270101-101112333",
            "history.sqlite3.bak-20270101-101112333-wal",
            "settings.json",
            "settings.json.bak-20270101-101112333",
            ".settings.json.tmp-0123456789abcdef0123456789abcdef",
            "tool-folders.json",
        ] {
            assert_eq!(kind(name), Some(Kind::Data), "{name}");
        }
        for name in SONGS {
            assert_eq!(kind(name), Some(Kind::Songs), "{name}");
        }
        for name in [
            "Videos",
            "Music",
            "holidays.mp4",
            "history.sqlite3.zip",
            "history.sqlite3.bak-",
            "history.sqlite3.bak-of mine",
            "settings.json.copy",
            ".settings.json.tmp-notes",
            "settings",
            "auth2",
            "Karaoke 2026",
            // It goes at the end, by who holds it.
            lock::FILE,
        ] {
            assert_eq!(kind(name), None, "{name}");
        }
        assert_eq!(kind("localstorage").is_some(), cfg!(target_os = "linux"));
    }

    #[test]
    fn a_download_is_found_by_its_name() {
        let root = Path::new("/data");
        let folder = root.join("karaoke");
        for (file, inside) in [
            (folder.clone(), true),
            (folder.join("a").join("b.mp4"), true),
            (root.join("Karaoke").join("b.mp4"), true),
            (root.join("karaoke 2").join("b.mp4"), false),
            (root.join("b.mp4"), false),
            (root.to_path_buf(), false),
        ] {
            assert_eq!(is_under(&file, &folder), inside, "{}", file.display());
        }
    }
}
