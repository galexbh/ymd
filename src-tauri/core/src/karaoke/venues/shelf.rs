//! The stages that were downloaded: `<id>.png`, the sheet, and `<id>.json`, what the signed list said
//! of it. And `small/<id>.png`, the small sheets of the last list, not to download them each time.
//!
//! - A sheet is only given if it is still the one of the list. Any other is as if it were not there.
//! - While a stage is updated its data have both versions, and the sheet says which one is there. So
//!   whatever happens in between, the one before is still whole.
//! - `gallery.json` has the number of the last list that was seen, and what was withdrawn in it. The
//!   one of the characters is another file, with a number of its own.
//!
//! Everything here may block (disk).

use super::list::{Entry, List};
use super::{data, gallery};
use crate::karaoke::library;
use crate::karaoke::skins::{read, text};
use crate::model::{CmdResult, CommandError, ErrorCode, KaraokeVenue, VenueData};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashSet};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

const SEEN: &str = "gallery.json";
const SMALL_DIR: &str = "small";
/// Bytes of the largest of these texts: `gallery.json` has as many names as a list can.
const TEXT_MAX: u64 = 1_000_000;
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
    data: VenueData,
}

impl Kept {
    fn of(entry: &Entry) -> Self {
        let KaraokeVenue {
            version,
            author,
            license,
            data,
            ..
        } = entry.venue.clone();
        Self {
            version,
            author,
            license,
            bytes: entry.sheet.bytes,
            sha256: entry.sheet.sha256.clone(),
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

    fn venue(self, id: &str) -> KaraokeVenue {
        KaraokeVenue {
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
        _ => ErrorCode::VenueFailed,
    };
    CommandError::new(code, format!("{what}: {e}"))
}

fn sheet_of(shelf: &Path, id: &str) -> PathBuf {
    shelf.join(format!("{id}.png"))
}

fn data_of(shelf: &Path, id: &str) -> PathBuf {
    shelf.join(format!("{id}.json"))
}

fn small_of(shelf: &Path, id: &str) -> PathBuf {
    sheet_of(&shelf.join(SMALL_DIR), id)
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

fn read_text<T: DeserializeOwned>(file: &Path) -> io::Result<T> {
    Ok(serde_json::from_slice(&read(file, TEXT_MAX)?)?)
}

/// Leaves `bytes` in `file`, whole or not at all.
fn write(file: &Path, bytes: &[u8]) -> CmdResult<()> {
    let draft = half(file);
    let write = || {
        let mut file = File::create(&draft)?;
        file.write_all(bytes)?;
        // Or a power cut could leave its name without what it has.
        file.sync_all()
    };
    write().map_err(|e| error("a file of a stage", &e))?;
    library::put(&draft, file)
}

fn write_text(file: &Path, what: &impl Serialize) -> CmdResult<()> {
    write(
        file,
        &serde_json::to_vec(what).map_err(CommandError::unknown)?,
    )
}

/// What was said of the sheet that is there, and the sheet as it was read then. Nothing if any of
/// them is not as it was left.
fn open(shelf: &Path, id: &str) -> Option<(Kept, Vec<u8>)> {
    let kept: Vec<Kept> = match read_text(&data_of(shelf, id)) {
        Ok(kept) => kept,
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        Err(e) => {
            log::warn!("karaoke: the data of a stage cannot be read: {}", e.kind());
            return None;
        }
    };
    let sheet = read(&sheet_of(shelf, id), data::SHEET_MAX).ok()?;
    let sum = hex::encode(Sha256::digest(&sheet));
    let its = kept.into_iter().find(|one| one.sha256 == sum);
    let its = its.and_then(Kept::checked);
    let its = its.filter(|one| data::is_sheet(&sheet, &one.data));
    if its.is_none() {
        log::warn!("karaoke: a stage is not the one that was downloaded");
    }
    Some((its?, sheet))
}

/// One of those that were downloaded.
pub fn find(shelf: &Path, id: &str) -> Option<KaraokeVenue> {
    open(shelf, id).map(|(kept, _)| kept.venue(id))
}

/// Its sheet.
pub fn sheet(shelf: &Path, id: &str) -> Option<Vec<u8>> {
    open(shelf, id).map(|(_, sheet)| sheet)
}

/// Whether that same version of it is there.
pub fn has(shelf: &Path, entry: &Entry) -> bool {
    open(shelf, &entry.venue.id).is_some_and(|(kept, _)| {
        kept.version == entry.venue.version && kept.sha256 == entry.sheet.sha256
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
pub fn all(shelf: &Path) -> Vec<KaraokeVenue> {
    let ids = files(shelf).into_iter();
    let ids = ids.filter(|(id, end)| end == "json" && data::is_id(id));
    let mut all: Vec<_> = ids.filter_map(|(id, _)| find(shelf, &id)).collect();
    all.sort_by_cached_key(|one| (one.data.name.to_lowercase(), one.id.clone()));
    all
}

/// Puts the sheet that came for `entry` ([`coming`]) in its place, over the one before.
pub fn put(shelf: &Path, entry: &Entry) -> CmdResult<()> {
    let id = &entry.venue.id;
    let before = open(shelf, id).map(|(kept, _)| kept);
    let both: Vec<_> = [Kept::of(entry)].into_iter().chain(before).collect();
    write_text(&data_of(shelf, id), &both)?;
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
        .map_err(|e| error("a stage cannot be deleted", &e))
}

/// What a download that was cut left there.
pub fn discard(shelf: &Path, id: &str) {
    if let Err(e) = delete(&coming(shelf, id)) {
        log::warn!("karaoke: half a sheet cannot be deleted: {}", e.kind());
    }
}

/// The small sheet of `entry`, if it is there and is still the one of the list.
pub fn small(shelf: &Path, entry: &Entry) -> Option<Vec<u8>> {
    let small = read(&small_of(shelf, &entry.venue.id), data::SMALL_MAX).ok()?;
    gallery::is_small_of(entry, &small).then_some(small)
}

/// Keeps the small sheet of `entry`. If two come at once for the same one and something goes wrong,
/// its sum tells it the next time.
pub fn keep_small(shelf: &Path, entry: &Entry, small: &[u8]) -> CmdResult<()> {
    std::fs::create_dir_all(shelf.join(SMALL_DIR)).map_err(|e| error("the small sheets", &e))?;
    write(&small_of(shelf, &entry.venue.id), small)
}

/// Deletes the small sheets of those that `list` does not have.
pub fn forget_small(shelf: &Path, list: &List) {
    let offered: HashSet<_> = list.entries.iter().map(|one| &one.venue.id).collect();
    for (id, end) in files(&shelf.join(SMALL_DIR)) {
        if end == "png" && data::is_id(&id) && !offered.contains(&id) {
            if let Err(e) = delete(&small_of(shelf, &id)) {
                log::warn!("karaoke: a small sheet cannot be deleted: {}", e.kind());
            }
        }
    }
}

/// Deletes what was left half done, and returns how many files went. Nothing may be coming.
pub fn sweep(shelf: &Path) -> usize {
    let there = files(shelf);
    let alone = |id: &str, other: &str| !there.iter().any(|(name, end)| name == id && end == other);
    let half_done = there.iter().filter(|(name, end)| match end.as_str() {
        HALF => true,
        "png" => data::is_id(name) && alone(name, "json"),
        "json" => data::is_id(name) && alone(name, "png"),
        _ => false,
    });
    let half_done = half_done.map(|(name, end)| shelf.join(format!("{name}.{end}")));
    let small = shelf.join(SMALL_DIR);
    let half_small = files(&small).into_iter().filter(|(_, end)| end == HALF);
    let half_small = half_small.map(|(name, end)| small.join(format!("{name}.{end}")));
    half_done
        .chain(half_small)
        .filter(|file| std::fs::remove_file(file).is_ok())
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
            log::warn!("karaoke: what was seen of the stages is damaged: it begins again");
            Ok(Seen::default())
        }
        Err(e) => Err(error("what was seen of the stages", &e)),
    }
}

pub fn remember(shelf: &Path, seen: &Seen) -> CmdResult<()> {
    write_text(&shelf.join(SEEN), seen)
}

#[cfg(test)]
mod tests {
    use super::super::list::{self, Picture};
    use super::*;
    use pretty_assertions::assert_eq;

    const KEY: &str = include_str!("../../../tests/fixtures/stages/key.pub");
    const FIRST: &str = include_str!("../../../tests/fixtures/stages/first.json");
    const NEWER: &str = include_str!("../../../tests/fixtures/stages/newer.json");
    const PATIO: &[u8] = include_bytes!("../../../tests/fixtures/stages/patio-1.1.png");
    const PATIO_2: &[u8] = include_bytes!("../../../tests/fixtures/stages/patio-1.2.png");
    const SMALL: &[u8] = include_bytes!("../../../tests/fixtures/stages/patio-1.1-small.png");

    fn list(file: &str) -> List {
        let key = KEY.lines().last().unwrap();
        list::read(file.as_bytes(), key).ok().unwrap()
    }

    fn patio(file: &str) -> Entry {
        list(file).entries.into_iter().next().unwrap()
    }

    fn picture(what: &[u8]) -> Picture {
        Picture {
            bytes: what.len() as u64,
            sha256: hex::encode(Sha256::digest(what)),
        }
    }

    fn arrive(shelf: &Path, entry: &Entry, sheet: &[u8]) {
        std::fs::write(coming(shelf, &entry.venue.id), sheet).unwrap();
        put(shelf, entry).unwrap();
    }

    /// Whatever happens between its two files, there is always a whole stage.
    #[test]
    fn half_an_update_is_the_one_before() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = dir.path();
        let (first, newer) = (patio(FIRST), patio(NEWER));
        arrive(shelf, &first, PATIO);
        // The new data are there, and the sheet does not come.
        assert!(put(shelf, &newer).is_err());
        assert_eq!(find(shelf, "patio-1").unwrap(), first.venue);
        assert_eq!(sheet(shelf, "patio-1").unwrap(), PATIO);
        assert!(has(shelf, &first) && !has(shelf, &newer));
        arrive(shelf, &newer, PATIO_2);
        assert_eq!(all(shelf), std::slice::from_ref(&newer.venue));
        assert!(has(shelf, &newer));
    }

    /// Whoever can write there can change all the files, so that they agree.
    #[test]
    fn what_is_not_a_picture_of_its_size_is_never_shown() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = dir.path();
        let mut entry = patio(FIRST);
        let mut wide = PATIO.to_vec();
        wide[16..20].copy_from_slice(&1496_u32.to_be_bytes());
        for what in [b"<svg onload=\"a\"/>".to_vec(), wide, SMALL.to_vec()] {
            entry.sheet = picture(&what);
            arrive(shelf, &entry, &what);
            assert!(find(shelf, "patio-1").is_none() && sheet(shelf, "patio-1").is_none());
        }
        for what in [b"<svg onload=\"a\"/>", PATIO] {
            entry.small = picture(what);
            keep_small(shelf, &entry, what).unwrap();
            assert!(small(shelf, &entry).is_none());
        }
        entry.small = picture(SMALL);
        assert!(small(shelf, &entry).is_none());
        keep_small(shelf, &entry, SMALL).unwrap();
        assert_eq!(small(shelf, &entry).unwrap(), SMALL);
    }

    /// The small ones are those of the last list.
    #[test]
    fn a_small_one_goes_when_it_is_not_offered() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = dir.path();
        // There is nothing yet.
        forget_small(shelf, &list(FIRST));
        let entries = list(FIRST).entries;
        for entry in &entries {
            keep_small(shelf, entry, SMALL).unwrap();
        }
        let left = || files(&shelf.join(SMALL_DIR)).len();
        forget_small(shelf, &list(FIRST));
        assert_eq!(left(), 2);
        forget_small(shelf, &list(NEWER));
        assert_eq!(left(), 1);
        assert!(small(shelf, &entries[0]).is_some());
    }

    #[test]
    fn what_was_left_half_done_goes() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = dir.path();
        assert_eq!(sweep(&shelf.join("nothing")), 0);
        let patio = patio(FIRST);
        arrive(shelf, &patio, PATIO);
        keep_small(shelf, &patio, SMALL).unwrap();
        remember(shelf, &Seen::default()).unwrap();
        for name in [
            "muelle-2.png.new",
            "gallery.json.new",
            "muelle-2.json",
            "otro-3.png",
            "small/muelle-2.png.new",
        ] {
            std::fs::write(shelf.join(name), "a").unwrap();
        }
        // These are of somebody else.
        for name in ["notes.txt", "photo.png"] {
            std::fs::write(shelf.join(name), "a").unwrap();
        }
        assert_eq!(sweep(shelf), 5);
        let left = files(shelf);
        assert_eq!(left.len(), 5, "{left:?}");
        assert!(find(shelf, "patio-1").is_some() && small(shelf, &patio).is_some());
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
