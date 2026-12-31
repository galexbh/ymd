//! The folder of who draws: a name for it that is free, and what to do in the language of ymd.
//!
//! Everything here may block (disk).

use super::trial::{DATA, GUIDE, SHEET};
use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

const README: &str = "README.txt";
/// How many names are tried.
const NAMES: usize = 1000;

/// Creates a folder inside `place`, with a name that nothing has.
pub fn create(place: &Path, english: bool) -> io::Result<PathBuf> {
    let name = if english {
        "My character"
    } else {
        "Mi personaje"
    };
    for n in 1..=NAMES {
        let folder = place.join(match n {
            1 => name.to_owned(),
            n => format!("{name} {n}"),
        });
        match std::fs::create_dir(&folder) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            made => return made.map(|()| folder),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// Leaves what to do next to what there is to paint.
pub fn explain(folder: &Path, english: bool) -> io::Result<()> {
    let text = if english {
        include_str!("readme.en.txt")
    } else {
        include_str!("readme.es.txt")
    };
    File::create_new(folder.join(README))?.write_all(text.as_bytes())
}

/// Takes back a folder that could not be filled. Only what goes in one: anything else stays, and the
/// folder with it.
pub fn take_back(folder: &Path) {
    for name in [SHEET, GUIDE, DATA, README] {
        // It fails for those that did not get to be there.
        let _ = crate::tmp::while_in_use(|| std::fs::remove_file(folder.join(name)));
    }
    if let Err(e) = std::fs::remove_dir(folder) {
        log::warn!("karaoke: a folder stays half made: {}", e.kind());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn a_folder_never_takes_the_place_of_another() {
        let dir = tempfile::tempdir().unwrap();
        // A file has the name too.
        std::fs::write(dir.path().join("Mi personaje 2"), "").unwrap();
        for name in ["Mi personaje", "Mi personaje 3", "Mi personaje 4"] {
            assert_eq!(create(dir.path(), false).unwrap(), dir.path().join(name));
        }
        let english = create(dir.path(), true).unwrap();
        assert_eq!(english, dir.path().join("My character"));
        assert!(create(&dir.path().join("gone"), false).is_err());
    }

    #[test]
    fn what_to_do_fits_in_a_look() {
        let dir = tempfile::tempdir().unwrap();
        for (english, word) in [(false, "pieza"), (true, "piece")] {
            let folder = create(dir.path(), english).unwrap();
            explain(&folder, english).unwrap();
            let text = std::fs::read_to_string(folder.join(README)).unwrap();
            let lines = text.lines().filter(|line| !line.is_empty());
            assert!((8..=14).contains(&lines.count()), "{text}");
            assert!(text.lines().all(|line| line.chars().count() <= 100));
            assert!(text.contains(word) && text.contains(SHEET) && text.contains(DATA));
            // One that was there is of somebody.
            assert!(explain(&folder, english).is_err());
        }
    }

    #[test]
    fn only_what_ymd_left_is_taken_back() {
        let dir = tempfile::tempdir().unwrap();
        let [empty, used] = [(); 2].map(|()| create(dir.path(), false).unwrap());
        std::fs::write(empty.join(SHEET), "").unwrap();
        std::fs::write(used.join("boceto.psd"), "").unwrap();
        take_back(&empty);
        take_back(&used);
        assert!(!empty.exists() && used.join("boceto.psd").exists());
    }
}
