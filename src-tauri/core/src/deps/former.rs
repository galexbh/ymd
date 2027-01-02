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
    let before = match read(config_dir) {
        // Nobody can read it any more: it begins again.
        Err(e) if e.kind() == io::ErrorKind::InvalidData => Vec::new(),
        before => before?,
    };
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

/// Those written down, the last one at the end. A list that is damaged is `InvalidData`. May block
/// (disk).
pub fn read(config_dir: &Path) -> io::Result<Vec<PathBuf>> {
    let text = match std::fs::read(config_dir.join(FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let damaged = |e| io::Error::new(io::ErrorKind::InvalidData, e);
    let mut folders: Vec<PathBuf> = serde_json::from_slice(&text).map_err(damaged)?;
    folders.retain(|folder| folder.is_absolute());
    Ok(folders)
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
        assert!(read(&config).unwrap().is_empty());
        note(&config, &a, &b).unwrap();
        note(&config, &b, &c).unwrap();
        assert_eq!(read(&config).unwrap(), [a.clone(), b.clone()]);
        // The one it goes back to is in use again.
        note(&config, &c, &a).unwrap();
        assert_eq!(read(&config).unwrap(), [b, c]);
        assert!(!config.join(draft()).exists());
    }

    #[test]
    fn a_damaged_list_says_so_and_begins_again() {
        let dir = tempfile::tempdir().unwrap();
        let [a, b] = ["a", "b"].map(|name| dir.path().join(name));
        for text in ["", "{}", "[1]"] {
            std::fs::write(dir.path().join(FILE), text).unwrap();
            let damaged = read(dir.path()).unwrap_err();
            assert_eq!(damaged.kind(), io::ErrorKind::InvalidData, "{text}");
            note(dir.path(), &a, &b).unwrap();
            assert_eq!(read(dir.path()).unwrap(), std::slice::from_ref(&a));
        }
        std::fs::write(dir.path().join(FILE), r#"["relative/tools"]"#).unwrap();
        assert!(read(dir.path()).unwrap().is_empty());
    }
}
