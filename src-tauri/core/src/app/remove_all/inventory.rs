//! What ymd has in this computer, by a closed list: what is not in it is not touched.
//!
//! The folder of the data can have downloads in it (ymd saves there when the system has no folder of
//! videos), so nothing in it is taken for granted.

use super::erase::size;
use super::{Kind, Places};
use crate::deps::owned::{owned, Owned, Whose};
use crate::deps::{former, manifest};
use crate::history::History;
use crate::paths::{drive_of, is_on, AppPaths};
use crate::{lock, settings};
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io;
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
    pub note: Option<Note>,
}

impl Part {
    pub fn new(kind: Kind, path: PathBuf) -> Self {
        let name = path.file_name().and_then(OsStr::to_str);
        let note = name.and_then(|name| note_of(kind, name));
        Self { kind, path, note }
    }
}

/// What a part says of the others. It goes after them, and only if nobody has to read it again:
/// without it, whoever tries once more does not know what is whose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    /// Which files are downloads.
    Downloads,
    /// Which folders the person chose, for the downloads and for the tools, and what ymd put in them.
    Folders,
}

#[derive(Debug, Default)]
pub struct Inventory {
    pub parts: Vec<Part>,
    /// The folders that go if they are empty by then, the inner ones first.
    pub folders: Vec<PathBuf>,
    /// Something that could be of ymd stays, and it is known beforehand: nobody can say that it is,
    /// it is on a drive that is not there, or there are downloads inside.
    pub stays: bool,
    /// There are downloads in a folder of ymd. That is known by the notes, which stay with them.
    pub guards: bool,
    /// What could not even be looked at.
    pub unread: BTreeSet<Kind>,
}

impl Inventory {
    /// An error when the settings cannot be read now: nobody knows then where the downloads are, and
    /// nothing may go. May block (disk).
    pub fn of(places: &Places) -> io::Result<Self> {
        let mut all = Self::default();
        let chosen = settings::chosen_in(&places.config.join(AppPaths::SETTINGS));
        let chosen = all.said(chosen)?;
        // Before looking at what there is: SQLite makes files next to a catalog that it reads.
        let files = catalog_files(&places.data);
        let mut downloads = really(&chosen.downloads, &files);
        downloads.extend(chosen.downloads);
        downloads.extend(files);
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
        Ok(all)
    }

    /// How much there is of `kind`. May block (disk).
    pub fn bytes(&self, kind: Kind) -> u64 {
        let parts = self.parts.iter().filter(|part| part.kind == kind);
        parts.map(|part| size(&part.path)).sum()
    }

    /// What a note says. One that is damaged says nothing, and never will: the person is told that
    /// something can stay. One that cannot be read now may be read later.
    fn said<T: Default>(&mut self, note: io::Result<T>) -> io::Result<T> {
        match note {
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                self.stays = true;
                Ok(T::default())
            }
            note => note,
        }
    }

    fn add(&mut self, kind: Kind, path: PathBuf) {
        let part = Part::new(kind, path);
        if !self.parts.contains(&part) {
            self.parts.push(part);
        }
    }

    fn look_at_tools(&mut self, places: &Places, chosen: Option<PathBuf>) {
        let own = (places.tools.clone(), Whose::Ymd);
        let former = self.said(former::read(&places.config));
        let former = former.unwrap_or_else(|_| {
            self.unread.insert(Kind::Tools);
            Vec::new()
        });
        let others = chosen.into_iter().chain(former);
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
        let is_in = |folder: &Path| downloads.iter().any(|one| is_under(one, folder));
        // With both of its names: the one it has here, and the one without any link in between.
        let has_one = |part: &Part| {
            is_in(&part.path) || part.path.canonicalize().is_ok_and(|path| is_in(&path))
        };
        self.parts.retain(|part| !has_one(part));
        self.guards = self.parts.len() < before;
        self.stays |= self.guards;
    }
}

/// Where the folders that were chosen and those of `files` are, without any link in between. Of those
/// that are not there, or are in a drive that is off, nothing.
fn really(chosen: &[PathBuf], files: &[PathBuf]) -> Vec<PathBuf> {
    let of_files = files.iter().filter_map(|file| file.parent());
    let folders: BTreeSet<&Path> = chosen
        .iter()
        .map(PathBuf::as_path)
        .chain(of_files)
        .collect();
    // One that is off takes seconds to say so: each one is asked once.
    let drives: BTreeSet<&Path> = folders.iter().map(|folder| drive_of(folder)).collect();
    let is_there = |drive: &&Path| is_on(drive.try_exists());
    let on: BTreeSet<&Path> = drives.into_iter().filter(is_there).collect();
    let there = folders
        .iter()
        .filter(|folder| on.contains(drive_of(folder)));
    there
        .filter_map(|folder| folder.canonicalize().ok())
        .collect()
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

/// What a part with this name says of the others.
fn note_of(kind: Kind, name: &str) -> Option<Note> {
    match kind {
        Kind::Data if without_log(name) == AppPaths::CATALOG => Some(Note::Downloads),
        Kind::Data if name == AppPaths::SETTINGS || former::is_its_file(name) => {
            Some(Note::Folders)
        }
        Kind::Tools if manifest::is_its_file(name) => Some(Note::Folders),
        _ => None,
    }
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
