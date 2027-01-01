//! The stages that were downloaded, in a [`Shelf`]. And `small/<id>.png`, the small sheets of the last
//! list, not to download them each time.

use super::list::{Entry, List};
use super::{data, gallery};
use crate::karaoke::skins::read;
use crate::karaoke::skins::shelf::{self, Kept, Listed, Skin, HALF};
use crate::model::{CmdResult, ErrorCode, KaraokeVenue, VenueData};
use std::collections::HashSet;
use std::path::PathBuf;

pub type Shelf = shelf::Shelf<KaraokeVenue>;

const SMALL_DIR: &str = "small";

impl Skin for KaraokeVenue {
    type Data = VenueData;
    type Entry = Entry;
    const KIND: &'static str = "stage";
    const FAILED: ErrorCode = ErrorCode::VenueFailed;
    const SHEET_MAX: u64 = data::SHEET_MAX;
    const TEXT_MAX: u64 = 1_000_000;

    fn of(id: &str, kept: Kept<VenueData>) -> Self {
        Self {
            id: id.to_owned(),
            version: kept.version,
            author: kept.author,
            license: kept.license,
            withdrawn: false,
            data: kept.data,
        }
    }

    fn listed(entry: &Entry) -> Listed<'_> {
        Listed {
            id: &entry.venue.id,
            version: entry.venue.version,
            sha256: &entry.sheet.sha256,
        }
    }

    fn kept(entry: &Entry) -> Kept<VenueData> {
        let Self {
            version,
            author,
            license,
            data,
            ..
        } = entry.venue.clone();
        Kept {
            version,
            author,
            license,
            bytes: entry.sheet.bytes,
            sha256: entry.sheet.sha256.clone(),
            data,
        }
    }

    fn name(data: &VenueData) -> &str {
        &data.name
    }

    fn checked(data: VenueData) -> Option<VenueData> {
        data::checked(data).ok()
    }

    fn is_sheet(sheet: &[u8], data: &VenueData) -> bool {
        data::is_sheet(sheet, data)
    }

    /// The small sheets that were being written.
    fn sweep_more(shelf: &Shelf) -> usize {
        let small = shelf.small_dir();
        let half_done = shelf::files(&small).into_iter();
        let half_done = half_done.filter(|(_, end)| end == HALF);
        shelf::delete_all(half_done.map(|(name, end)| small.join(format!("{name}.{end}"))))
    }
}

/// The small sheets.
impl Shelf {
    fn small_dir(&self) -> PathBuf {
        self.dir().join(SMALL_DIR)
    }

    fn small_of(&self, id: &str) -> PathBuf {
        self.small_dir().join(format!("{id}.png"))
    }

    /// The one of `entry`, if it is there and is still the one of the list.
    pub fn small(&self, entry: &Entry) -> Option<Vec<u8>> {
        let small = read(&self.small_of(&entry.venue.id), data::SMALL_MAX).ok()?;
        gallery::is_small_of(entry, &small).then_some(small)
    }

    /// Keeps the one of `entry`. If two come at once for the same one and something goes wrong, its sum
    /// tells it the next time.
    pub fn keep_small(&self, entry: &Entry, small: &[u8]) -> CmdResult<()> {
        let made = std::fs::create_dir_all(self.small_dir());
        made.map_err(|e| Self::error("the small sheets", &e))?;
        Self::write(&self.small_of(&entry.venue.id), small)
    }

    /// Deletes those of who `list` does not have.
    pub fn forget_small(&self, list: &List) {
        let offered: HashSet<_> = list.entries.iter().map(|one| &one.venue.id).collect();
        for (id, end) in shelf::files(&self.small_dir()) {
            if end == "png" && data::is_id(&id) && !offered.contains(&id) {
                if let Err(e) = shelf::delete(&self.small_of(&id)) {
                    log::warn!("karaoke: a small sheet cannot be deleted: {}", e.kind());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::list::{self, Picture};
    use super::*;
    use crate::karaoke::skins::shelf::{files, Seen, SEEN};
    use pretty_assertions::assert_eq;
    use sha2::{Digest, Sha256};
    use std::collections::BTreeSet;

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

    fn arrive(shelf: &Shelf, entry: &Entry, sheet: &[u8]) {
        std::fs::write(shelf.coming(&entry.venue.id), sheet).unwrap();
        shelf.put(entry).unwrap();
    }

    /// Whatever happens between its two files, there is always a whole stage.
    #[test]
    fn half_an_update_is_the_one_before() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = &Shelf::new(dir.path().to_owned());
        let (first, newer) = (patio(FIRST), patio(NEWER));
        arrive(shelf, &first, PATIO);
        // The new data are there, and the sheet does not come.
        assert!(shelf.put(&newer).is_err());
        assert_eq!(shelf.find("patio-1").unwrap(), first.venue);
        assert_eq!(shelf.sheet("patio-1").unwrap(), PATIO);
        assert!(shelf.has(&first) && !shelf.has(&newer));
        arrive(shelf, &newer, PATIO_2);
        assert_eq!(shelf.all(), std::slice::from_ref(&newer.venue));
        assert!(shelf.has(&newer));
    }

    /// Whoever can write there can change all the files, so that they agree.
    #[test]
    fn what_is_not_a_picture_of_its_size_is_never_shown() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = &Shelf::new(dir.path().to_owned());
        let mut entry = patio(FIRST);
        let mut wide = PATIO.to_vec();
        wide[16..20].copy_from_slice(&1496_u32.to_be_bytes());
        for what in [b"<svg onload=\"a\"/>".to_vec(), wide, SMALL.to_vec()] {
            entry.sheet = picture(&what);
            arrive(shelf, &entry, &what);
            assert!(shelf.find("patio-1").is_none() && shelf.sheet("patio-1").is_none());
        }
        for what in [b"<svg onload=\"a\"/>", PATIO] {
            entry.small = picture(what);
            shelf.keep_small(&entry, what).unwrap();
            assert!(shelf.small(&entry).is_none());
        }
        entry.small = picture(SMALL);
        assert!(shelf.small(&entry).is_none());
        shelf.keep_small(&entry, SMALL).unwrap();
        assert_eq!(shelf.small(&entry).unwrap(), SMALL);
    }

    /// The small ones are those of the last list.
    #[test]
    fn a_small_one_goes_when_it_is_not_offered() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = &Shelf::new(dir.path().to_owned());
        // There is nothing yet.
        shelf.forget_small(&list(FIRST));
        let entries = list(FIRST).entries;
        for entry in &entries {
            shelf.keep_small(entry, SMALL).unwrap();
        }
        let left = || files(&dir.path().join(SMALL_DIR)).len();
        shelf.forget_small(&list(FIRST));
        assert_eq!(left(), 2);
        shelf.forget_small(&list(NEWER));
        assert_eq!(left(), 1);
        assert!(shelf.small(&entries[0]).is_some());
    }

    #[test]
    fn what_was_left_half_done_goes() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = &Shelf::new(dir.path().to_owned());
        assert_eq!(Shelf::new(dir.path().join("nothing")).sweep(), 0);
        let patio = patio(FIRST);
        arrive(shelf, &patio, PATIO);
        shelf.keep_small(&patio, SMALL).unwrap();
        shelf.remember(&Seen::default()).unwrap();
        for name in [
            "muelle-2.png.new",
            "gallery.json.new",
            "muelle-2.json",
            "otro-3.png",
            "small/muelle-2.png.new",
        ] {
            std::fs::write(dir.path().join(name), "a").unwrap();
        }
        // These are of somebody else.
        for name in ["notes.txt", "photo.png"] {
            std::fs::write(dir.path().join(name), "a").unwrap();
        }
        assert_eq!(shelf.sweep(), 5);
        let left = files(dir.path());
        assert_eq!(left.len(), 5, "{left:?}");
        assert!(shelf.find("patio-1").is_some() && shelf.small(&patio).is_some());
    }

    /// What was seen has to be readable, or not be there at all.
    #[test]
    fn a_damaged_memory_begins_again() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = &Shelf::new(dir.path().to_owned());
        assert_eq!(shelf.seen().ok().unwrap().number, 0);
        let withdrawn = BTreeSet::from(["otro-3".to_owned()]);
        let number = 7;
        shelf.remember(&Seen { number, withdrawn }).unwrap();
        let last = shelf.seen().ok().unwrap();
        assert!(last.number == 7 && last.withdrawn.contains("otro-3"));
        for damaged in ["", "{", "{\"number\":\"a\"}"] {
            std::fs::write(dir.path().join(SEEN), damaged).unwrap();
            assert_eq!(shelf.seen().ok().unwrap().number, 0);
        }
        // This one cannot be read now, which is not the same.
        std::fs::remove_file(dir.path().join(SEEN)).unwrap();
        std::fs::create_dir(dir.path().join(SEEN)).unwrap();
        assert!(shelf.seen().is_err());
    }
}
