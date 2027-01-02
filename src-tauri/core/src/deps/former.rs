//! The folders of tools that the person stopped using. What ymd downloaded to them is still there:
//! this is how whoever removes ymd ([`crate::app::remove_all`]) finds it.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Next to the settings, and not in them: nobody chooses it nor has to see it.
pub const FILE: &str = "tool-folders.json";

/// Writes down that `left` is not the folder any more, and that `now` is. May block (disk).
pub fn note(config_dir: &Path, left: &Path, now: &Path) -> io::Result<()> {
    if left == now {
        return Ok(());
    }
    let before = read(config_dir);
    let mut folders = before.clone();
    folders.retain(|folder| folder != left && folder != now);
    folders.push(left.to_path_buf());
    if folders == before {
        return Ok(());
    }
    std::fs::create_dir_all(config_dir)?;
    let draft = config_dir.join(draft());
    let mut file = std::fs::File::create(&draft)?;
    file.write_all(&serde_json::to_vec_pretty(&folders)?)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&draft, config_dir.join(FILE))
}

/// Those written down, the last one at the end. What cannot be read says nothing. May block (disk).
pub fn read(config_dir: &Path) -> Vec<PathBuf> {
    let folders = std::fs::read(config_dir.join(FILE)).ok();
    let folders = folders.and_then(|text| serde_json::from_slice::<Vec<PathBuf>>(&text).ok());
    let mut folders = folders.unwrap_or_default();
    folders.retain(|folder| folder.is_absolute());
    folders
}

fn draft() -> String {
    format!("{FILE}.tmp")
}

/// Whether the file `name` is the list, or one that was being written.
pub fn is_its_file(name: &str) -> bool {
    name == FILE || name == draft()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn each_folder_is_written_down_once() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let [a, b, c] = ["a", "b", "c"].map(|name| dir.path().join(name));
        assert!(read(&config).is_empty());
        note(&config, &a, &b).unwrap();
        note(&config, &b, &c).unwrap();
        assert_eq!(read(&config), [a.clone(), b.clone()]);
        // The one it goes back to is in use again.
        note(&config, &c, &a).unwrap();
        assert_eq!(read(&config), [b, c]);
        assert!(!config.join(draft()).exists());
    }

    #[test]
    fn what_cannot_be_read_says_nothing() {
        let dir = tempfile::tempdir().unwrap();
        for text in ["", "{}", "[1]", r#"["relative/tools"]"#] {
            std::fs::write(dir.path().join(FILE), text).unwrap();
            assert!(read(dir.path()).is_empty(), "{text}");
        }
    }
}
