//! The characters that were downloaded, in a [`Shelf`].

use super::data;
use super::list::Entry;
use crate::karaoke::skins::shelf::{Kept, Listed, Skin};
use crate::model::{CharacterData, ErrorCode, KaraokeCharacter};

pub type Shelf = crate::karaoke::skins::shelf::Shelf<KaraokeCharacter>;

impl Skin for KaraokeCharacter {
    type Data = CharacterData;
    type Entry = Entry;
    const KIND: &'static str = "character";
    const FAILED: ErrorCode = ErrorCode::CharacterFailed;
    const SHEET_MAX: u64 = data::SHEET_MAX;
    const TEXT_MAX: u64 = 2 * 1024 * 1024;

    fn of(id: &str, kept: Kept<CharacterData>) -> Self {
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
            id: &entry.character.id,
            version: entry.character.version,
            sha256: &entry.sha256,
        }
    }

    fn kept(entry: &Entry) -> Kept<CharacterData> {
        let Self {
            version,
            author,
            license,
            data,
            ..
        } = entry.character.clone();
        Kept {
            version,
            author,
            license,
            bytes: entry.bytes,
            sha256: entry.sha256.clone(),
            data,
        }
    }

    fn name(data: &CharacterData) -> &str {
        &data.name
    }

    fn checked(data: CharacterData) -> Option<CharacterData> {
        data::checked(data).ok()
    }

    fn is_sheet(sheet: &[u8], _: &CharacterData) -> bool {
        data::is_sheet(sheet)
    }
}

#[cfg(test)]
mod tests {
    use super::super::list::{self, List};
    use super::*;
    use crate::karaoke::skins::read;
    use crate::karaoke::skins::shelf::{files, Seen, SEEN};
    use pretty_assertions::assert_eq;
    use sha2::{Digest, Sha256};
    use std::collections::BTreeSet;
    use std::io::ErrorKind;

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

    fn arrive(shelf: &Shelf, entry: &Entry, sheet: &[u8]) {
        std::fs::write(shelf.coming(&entry.character.id), sheet).unwrap();
        shelf.put(entry).unwrap();
    }

    /// Whatever happens between its two files, there is always a whole character.
    #[test]
    fn half_an_update_is_the_one_before() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = &Shelf::new(dir.path().to_owned());
        let (first, newer) = (xolo(FIRST), xolo(NEWER));
        arrive(shelf, &first, XOLO);
        // The new data are there, and the sheet does not come.
        assert!(shelf.put(&newer).is_err());
        assert_eq!(shelf.find("xolo-1").unwrap(), first.character);
        assert_eq!(shelf.sheet("xolo-1").unwrap(), XOLO);
        assert!(shelf.has(&first) && !shelf.has(&newer));
        arrive(shelf, &newer, XOLO_2);
        assert_eq!(shelf.all(), std::slice::from_ref(&newer.character));
        assert!(shelf.has(&newer));
    }

    /// Whoever can write there can change both files, so that they agree.
    #[test]
    fn what_is_not_a_picture_is_never_shown() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = &Shelf::new(dir.path().to_owned());
        let mut entry = xolo(FIRST);
        let mut huge = XOLO.to_vec();
        // Its width.
        huge[16..20].copy_from_slice(&1025_u32.to_be_bytes());
        for what in [b"<svg onload=\"a\"/>".to_vec(), huge] {
            entry.sha256 = hex::encode(Sha256::digest(&what));
            arrive(shelf, &entry, &what);
            assert!(shelf.find("xolo-1").is_none() && shelf.sheet("xolo-1").is_none());
        }
    }

    /// A file that somebody changed could have any size.
    #[test]
    fn no_more_is_read_than_what_there_can_be() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = &Shelf::new(dir.path().to_owned());
        let file = dir.path().join("a");
        std::fs::write(&file, "abc").unwrap();
        assert_eq!(read(&file, 3).unwrap(), b"abc");
        assert_eq!(read(&file, 2).unwrap_err().kind(), ErrorKind::FileTooLarge);
        // The data of a character, with nothing wrong but how long they are.
        arrive(shelf, &xolo(FIRST), XOLO);
        let data = dir.path().join("xolo-1.json");
        let text = std::fs::read_to_string(&data).unwrap();
        let rest = usize::try_from(KaraokeCharacter::TEXT_MAX).unwrap() - text.len();
        for (more, is_there) in [(rest, true), (rest + 1, false)] {
            std::fs::write(&data, text.clone() + &" ".repeat(more)).unwrap();
            assert_eq!(shelf.find("xolo-1").is_some(), is_there);
        }
    }

    #[test]
    fn what_was_left_half_done_goes() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = &Shelf::new(dir.path().to_owned());
        assert_eq!(Shelf::new(dir.path().join("nothing")).sweep(), 0);
        arrive(shelf, &xolo(FIRST), XOLO);
        shelf.remember(&Seen::default()).unwrap();
        for name in [
            "luna-2.png.new",
            "gallery.json.new",
            "luna-2.json",
            "otro-3.png",
        ] {
            std::fs::write(dir.path().join(name), "a").unwrap();
        }
        // These are of somebody else.
        for name in ["notes.txt", "photo.png"] {
            std::fs::write(dir.path().join(name), "a").unwrap();
        }
        assert_eq!(shelf.sweep(), 4);
        let left = files(dir.path());
        assert_eq!(left.len(), 5, "{left:?}");
        assert!(shelf.find("xolo-1").is_some());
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
