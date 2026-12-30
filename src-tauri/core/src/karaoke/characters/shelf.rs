//! The characters that were downloaded: `<id>.png`, the sheet, and `<id>.json`, what the signed list
//! said of it.
//!
//! - A sheet is only given if it is still the one of the list. Any other is as if it were not there.
//! - While a character is updated its data have both versions, and the sheet says which one is
//!   there. So whatever happens in between, the one before is still whole.
//! - `gallery.json` has the number of the last list that was seen, and who was withdrawn in it.
//!
//! Everything here may block (disk).

use super::list::Entry;
use super::{data, text};
use crate::karaoke::library;
use crate::model::{CharacterData, CmdResult, CommandError, ErrorCode, KaraokeCharacter};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

const SEEN: &str = "gallery.json";
/// Bytes of the largest of these texts: `gallery.json` has as many names as a list can.
const TEXT_MAX: u64 = 2 * 1024 * 1024;
/// How what is being written ends, until it is whole.
const HALF: &str = "new";

/// What the list said of a sheet.
#[derive(Serialize, Deserialize)]
struct Kept {
    version: u32,
    author: String,
    license: String,
    bytes: u64,
    sha256: String,
    data: CharacterData,
}

impl Kept {
    fn of(entry: &Entry) -> Self {
        let KaraokeCharacter {
            version,
            author,
            license,
            data,
            ..
        } = entry.character.clone();
        Self {
            version,
            author,
            license,
            bytes: entry.bytes,
            sha256: entry.sha256.clone(),
            data,
        }
    }

    /// The same, unless somebody wrote something in its file that cannot be.
    fn checked(self) -> Option<Self> {
        Some(Self {
            author: text::line(&self.author)?,
            license: text::line(&self.license)?,
            data: data::checked(self.data).ok()?,
            ..self
        })
    }

    fn character(self, id: &str) -> KaraokeCharacter {
        KaraokeCharacter {
            id: id.to_owned(),
            version: self.version,
            author: self.author,
            license: self.license,
            withdrawn: false,
            data: self.data,
        }
    }
}

/// What is remembered of the lists there were.
#[derive(Default, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub number: u64,
    pub withdrawn: BTreeSet<String>,
}

fn error(what: &str, e: &io::Error) -> CommandError {
    let code = match e.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => ErrorCode::DiskFull,
        _ => ErrorCode::CharacterFailed,
    };
    CommandError::new(code, format!("{what}: {e}"))
}

fn sheet_of(shelf: &Path, id: &str) -> PathBuf {
    shelf.join(format!("{id}.png"))
}

fn data_of(shelf: &Path, id: &str) -> PathBuf {
    shelf.join(format!("{id}.json"))
}

/// What has the name of `file` while it is being written.
fn half(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(format!(".{HALF}"));
    name.into()
}

/// Where a sheet is downloaded, for [`put`].
pub fn coming(shelf: &Path, id: &str) -> PathBuf {
    half(&sheet_of(shelf, id))
}

/// What `file` has, unless it has more than `most` bytes.
pub fn read(file: &Path, most: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(file)?.take(most + 1).read_to_end(&mut bytes)?;
    match bytes.len() as u64 > most {
        true => Err(ErrorKind::FileTooLarge.into()),
        false => Ok(bytes),
    }
}

fn read_text<T: DeserializeOwned>(file: &Path) -> io::Result<T> {
    Ok(serde_json::from_slice(&read(file, TEXT_MAX)?)?)
}

/// Leaves `what` in `file`, whole or not at all.
fn write(file: &Path, what: &impl Serialize) -> CmdResult<()> {
    let text = serde_json::to_vec(what).map_err(CommandError::unknown)?;
    let draft = half(file);
    let write = || {
        let mut file = File::create(&draft)?;
        file.write_all(&text)?;
        // Or a power cut could leave its name without what it has.
        file.sync_all()
    };
    write().map_err(|e| error("the data of a character", &e))?;
    library::put(&draft, file)
}

/// What was said of the sheet that is there, and the sheet as it was read then. Nothing if any of
/// them is not as it was left.
fn open(shelf: &Path, id: &str) -> Option<(Kept, Vec<u8>)> {
    let kept: Vec<Kept> = match read_text(&data_of(shelf, id)) {
        Ok(kept) => kept,
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        Err(e) => {
            log::warn!(
                "karaoke: the data of a character cannot be read: {}",
                e.kind()
            );
            return None;
        }
    };
    let sheet = read(&sheet_of(shelf, id), data::SHEET_MAX).ok()?;
    let sum = hex::encode(Sha256::digest(&sheet));
    let its = kept.into_iter().find(|one| one.sha256 == sum);
    let its = its.filter(|_| data::is_sheet(&sheet));
    let its = its.and_then(Kept::checked);
    if its.is_none() {
        log::warn!("karaoke: a character is not the one that was downloaded");
    }
    Some((its?, sheet))
}

/// One of those that were downloaded.
pub fn find(shelf: &Path, id: &str) -> Option<KaraokeCharacter> {
    open(shelf, id).map(|(kept, _)| kept.character(id))
}

/// Its sheet.
pub fn sheet(shelf: &Path, id: &str) -> Option<Vec<u8>> {
    open(shelf, id).map(|(_, sheet)| sheet)
}

/// Whether that same version of it is there.
pub fn has(shelf: &Path, entry: &Entry) -> bool {
    open(shelf, &entry.character.id).is_some_and(|(kept, _)| {
        kept.version == entry.character.version && kept.sha256 == entry.sha256
    })
}

/// Names of the files there are, with what each one ends in.
fn files(shelf: &Path) -> Vec<(String, String)> {
    let entries = std::fs::read_dir(shelf).into_iter().flatten().flatten();
    let names = entries.map(|entry| PathBuf::from(entry.file_name()));
    let part = |part: Option<&OsStr>| part.and_then(OsStr::to_str).map(str::to_owned);
    names
        .filter_map(|name| Some((part(name.file_stem())?, part(name.extension())?)))
        .collect()
}

/// All that were downloaded, by their name.
pub fn all(shelf: &Path) -> Vec<KaraokeCharacter> {
    let ids = files(shelf).into_iter();
    let ids = ids.filter(|(id, end)| end == "json" && data::is_id(id));
    let mut all: Vec<_> = ids.filter_map(|(id, _)| find(shelf, &id)).collect();
    all.sort_by_cached_key(|one| (one.data.name.to_lowercase(), one.id.clone()));
    all
}

/// Puts the sheet that came for `entry` ([`coming`]) in its place, over the one before.
pub fn put(shelf: &Path, entry: &Entry) -> CmdResult<()> {
    let id = &entry.character.id;
    let before = open(shelf, id).map(|(kept, _)| kept);
    let both: Vec<_> = [Kept::of(entry)].into_iter().chain(before).collect();
    write(&data_of(shelf, id), &both)?;
    library::put(&coming(shelf, id), &sheet_of(shelf, id))
}

fn delete(file: &Path) -> io::Result<()> {
    match crate::tmp::while_in_use(|| std::fs::remove_file(file)) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

pub fn remove(shelf: &Path, id: &str) -> CmdResult<()> {
    // Without its sheet it is not there any more, whatever happens to the rest.
    delete(&sheet_of(shelf, id))
        .and_then(|()| delete(&data_of(shelf, id)))
        .map_err(|e| error("a character cannot be deleted", &e))
}

/// What a download that was cut left there.
pub fn discard(shelf: &Path, id: &str) {
    if let Err(e) = delete(&coming(shelf, id)) {
        log::warn!("karaoke: half a sheet cannot be deleted: {}", e.kind());
    }
}

/// Deletes what was left half done, and returns how many files went. Nothing may be coming.
pub fn sweep(shelf: &Path) -> usize {
    let files = files(shelf);
    let alone = |id: &str, other: &str| !files.iter().any(|(name, end)| name == id && end == other);
    let half_done = files.iter().filter(|(name, end)| match end.as_str() {
        HALF => true,
        "png" => data::is_id(name) && alone(name, "json"),
        "json" => data::is_id(name) && alone(name, "png"),
        _ => false,
    });
    half_done
        .filter(|(name, end)| std::fs::remove_file(shelf.join(format!("{name}.{end}"))).is_ok())
        .count()
}

/// What is remembered of the last list. If it cannot be read, it is an error and not a gallery that
/// was never seen: an old list would pass for a new one.
pub fn seen(shelf: &Path) -> CmdResult<Seen> {
    match read_text(&shelf.join(SEEN)) {
        Ok(seen) => Ok(seen),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Seen::default()),
        // Whoever can write there can also delete it. What matters is that ymd goes on.
        Err(e) if e.kind() == ErrorKind::InvalidData || e.kind() == ErrorKind::UnexpectedEof => {
            log::warn!("karaoke: what was seen of the gallery is damaged: it begins again");
            Ok(Seen::default())
        }
        Err(e) => Err(error("what was seen of the gallery", &e)),
    }
}

pub fn remember(shelf: &Path, seen: &Seen) -> CmdResult<()> {
    write(&shelf.join(SEEN), seen)
}

#[cfg(test)]
mod tests {
    use super::super::list::{self, List};
    use super::*;
    use pretty_assertions::assert_eq;

    const KEY: &str = include_str!("../../../tests/fixtures/gallery/key.pub");
    const FIRST: &str = include_str!("../../../tests/fixtures/gallery/first.json");
    const NEWER: &str = include_str!("../../../tests/fixtures/gallery/newer.json");
    const XOLO: &[u8] = include_bytes!("../../../tests/fixtures/gallery/xolo-1.1.png");
    const XOLO_2: &[u8] = include_bytes!("../../../tests/fixtures/gallery/xolo-1.2.png");

    fn xolo(file: &str) -> Entry {
        let key = KEY.lines().last().unwrap();
        let List { entries, .. } = list::read(file.as_bytes(), key).ok().unwrap();
        entries.into_iter().next().unwrap()
    }

    fn arrive(shelf: &Path, entry: &Entry, sheet: &[u8]) {
        std::fs::write(coming(shelf, &entry.character.id), sheet).unwrap();
        put(shelf, entry).unwrap();
    }

    /// Whatever happens between its two files, there is always a whole character.
    #[test]
    fn half_an_update_is_the_one_before() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = dir.path();
        let (first, newer) = (xolo(FIRST), xolo(NEWER));
        arrive(shelf, &first, XOLO);
        // The new data are there, and the sheet does not come.
        assert!(put(shelf, &newer).is_err());
        assert_eq!(find(shelf, "xolo-1").unwrap(), first.character);
        assert_eq!(sheet(shelf, "xolo-1").unwrap(), XOLO);
        assert!(has(shelf, &first) && !has(shelf, &newer));
        arrive(shelf, &newer, XOLO_2);
        assert_eq!(all(shelf), std::slice::from_ref(&newer.character));
        assert!(has(shelf, &newer));
    }

    /// Whoever can write there can change both files, so that they agree.
    #[test]
    fn what_is_not_a_picture_is_never_shown() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = dir.path();
        let mut entry = xolo(FIRST);
        let mut huge = XOLO.to_vec();
        // Its width.
        huge[16..20].copy_from_slice(&1025_u32.to_be_bytes());
        for what in [b"<svg onload=\"a\"/>".to_vec(), huge] {
            entry.sha256 = hex::encode(Sha256::digest(&what));
            arrive(shelf, &entry, &what);
            assert!(find(shelf, "xolo-1").is_none() && sheet(shelf, "xolo-1").is_none());
        }
    }

    /// A file that somebody changed could have any size.
    #[test]
    fn no_more_is_read_than_what_there_can_be() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = dir.path();
        let file = shelf.join("a");
        std::fs::write(&file, "abc").unwrap();
        assert_eq!(read(&file, 3).unwrap(), b"abc");
        assert_eq!(read(&file, 2).unwrap_err().kind(), ErrorKind::FileTooLarge);
        // The data of a character, with nothing wrong but how long they are.
        arrive(shelf, &xolo(FIRST), XOLO);
        let data = data_of(shelf, "xolo-1");
        let text = std::fs::read_to_string(&data).unwrap();
        let rest = usize::try_from(TEXT_MAX).unwrap() - text.len();
        for (more, is_there) in [(rest, true), (rest + 1, false)] {
            std::fs::write(&data, text.clone() + &" ".repeat(more)).unwrap();
            assert_eq!(find(shelf, "xolo-1").is_some(), is_there);
        }
    }

    #[test]
    fn what_was_left_half_done_goes() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = dir.path();
        assert_eq!(sweep(&shelf.join("nothing")), 0);
        arrive(shelf, &xolo(FIRST), XOLO);
        remember(shelf, &Seen::default()).unwrap();
        for name in [
            "luna-2.png.new",
            "gallery.json.new",
            "luna-2.json",
            "otro-3.png",
        ] {
            std::fs::write(shelf.join(name), "a").unwrap();
        }
        // These are of somebody else.
        for name in ["notes.txt", "photo.png"] {
            std::fs::write(shelf.join(name), "a").unwrap();
        }
        assert_eq!(sweep(shelf), 4);
        let left = files(shelf);
        assert_eq!(left.len(), 5, "{left:?}");
        assert!(find(shelf, "xolo-1").is_some());
    }

    /// What was seen has to be readable, or not be there at all.
    #[test]
    fn a_damaged_memory_begins_again() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = dir.path();
        assert_eq!(seen(shelf).ok().unwrap().number, 0);
        let withdrawn = BTreeSet::from(["otro-3".to_owned()]);
        let number = 7;
        remember(shelf, &Seen { number, withdrawn }).unwrap();
        let last = seen(shelf).ok().unwrap();
        assert!(last.number == 7 && last.withdrawn.contains("otro-3"));
        for damaged in ["", "{", "{\"number\":\"a\"}"] {
            std::fs::write(shelf.join(SEEN), damaged).unwrap();
            assert_eq!(seen(shelf).ok().unwrap().number, 0);
        }
        // This one cannot be read now, which is not the same.
        std::fs::remove_file(shelf.join(SEEN)).unwrap();
        std::fs::create_dir(shelf.join(SEEN)).unwrap();
        assert!(seen(shelf).is_err());
    }
}
