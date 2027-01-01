//! What somebody gets to draw a stage.

use super::trial::DATA;
use crate::karaoke::skins::folder::{Kit, Words};
use crate::model::ErrorCode;

pub static KIT: Kit = Kit {
    order: "stage-template",
    data: DATA,
    english: Words {
        name: "My stage",
        readme: include_str!("readme.en.txt"),
    },
    spanish: Words {
        name: "Mi escenario",
        readme: include_str!("readme.es.txt"),
    },
    code: ErrorCode::VenueFailed,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::karaoke::skins::folder::{GUIDE, README, SHEET};
    use pretty_assertions::assert_eq;

    #[test]
    fn a_folder_never_takes_the_place_of_another() {
        let dir = tempfile::tempdir().unwrap();
        // A file has the name too.
        std::fs::write(dir.path().join("Mi escenario 2"), "").unwrap();
        for name in ["Mi escenario", "Mi escenario 3", "Mi escenario 4"] {
            assert_eq!(
                KIT.create(dir.path(), false).unwrap(),
                dir.path().join(name)
            );
        }
        let english = KIT.create(dir.path(), true).unwrap();
        assert_eq!(english, dir.path().join("My stage"));
        assert!(KIT.create(&dir.path().join("gone"), false).is_err());
    }

    #[test]
    fn what_to_do_fits_in_a_look() {
        let dir = tempfile::tempdir().unwrap();
        for (english, word) in [(false, "pieza"), (true, "piece")] {
            let folder = KIT.create(dir.path(), english).unwrap();
            KIT.explain(&folder, english).unwrap();
            let text = std::fs::read_to_string(folder.join(README)).unwrap();
            let lines = text.lines().filter(|line| !line.is_empty());
            assert!((8..=14).contains(&lines.count()), "{text}");
            assert!(text.lines().all(|line| line.chars().count() <= 100));
            for what in [word, SHEET, DATA, GUIDE, "2560 x 1600", "8 MB"] {
                assert!(text.contains(what), "{what}");
            }
            // One that was there is of somebody.
            assert!(KIT.explain(&folder, english).is_err());
        }
    }

    #[test]
    fn only_what_ymd_left_is_taken_back() {
        let dir = tempfile::tempdir().unwrap();
        let [empty, used] = [(); 2].map(|()| KIT.create(dir.path(), false).unwrap());
        std::fs::write(empty.join(SHEET), "").unwrap();
        std::fs::write(used.join("boceto.psd"), "").unwrap();
        KIT.take_back(&empty);
        KIT.take_back(&used);
        assert!(!empty.exists() && used.join("boceto.psd").exists());
    }
}
