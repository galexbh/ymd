//! The installers that each update leaves in the folder of temporaries of Windows: the one that runs
//! cannot delete itself, and nobody comes back for it.
//!
//! The updater of Tauri makes `ymd-<version>-updater-<six characters>` with a single file inside,
//! `ymd-<version>-installer.exe`.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// The folders of `temp` with an installer of ymd that was left there longer than `age` ago. Only
/// with their exact name, and nothing else inside. May block (disk).
pub fn left_in(temp: &Path, age: Duration) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(temp).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let version = version_of(entry.file_name().to_str()?)?.to_string();
            let meta = entry.metadata().ok()?;
            let is_old = meta
                .modified()
                .ok()?
                .elapsed()
                .is_ok_and(|past| past >= age);
            // Of a link, this one says what the link is.
            (meta.is_dir() && is_old && has_only_its_installer(&entry.path(), &version))
                .then(|| entry.path())
        })
        .collect()
}

/// The version in the name of a folder of the updater.
fn version_of(name: &str) -> Option<&str> {
    let (version, id) = name.strip_prefix("ymd-")?.split_once("-updater-")?;
    let is_id = id.len() == 6 && id.bytes().all(|b| b.is_ascii_alphanumeric());
    let numbers: Vec<&str> = version.split('.').collect();
    let is_number = |part: &&str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    (is_id && numbers.len() == 3 && numbers.iter().all(is_number)).then_some(version)
}

/// An empty one is also left over: the installer went and its folder did not.
fn has_only_its_installer(folder: &Path, version: &str) -> bool {
    let installer = format!("ymd-{version}-installer.exe");
    std::fs::read_dir(folder).is_ok_and(|mut entries| {
        entries.all(|entry| {
            entry.is_ok_and(|entry| {
                entry.file_name() == *installer && entry.file_type().is_ok_and(|t| t.is_file())
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::fs;

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    fn make(temp: &Path, folder: &str, file: &str) -> PathBuf {
        let folder = temp.join(folder);
        fs::create_dir_all(&folder).unwrap();
        if !file.is_empty() {
            fs::write(folder.join(file), b"MZ").unwrap();
        }
        folder
    }

    #[test]
    fn old_installers_go() {
        let temp = tempfile::tempdir().unwrap();
        let temp = temp.path();
        let mut ours = [
            make(
                temp,
                "ymd-0.24.0-updater-aB3xY9",
                "ymd-0.24.0-installer.exe",
            ),
            make(temp, "ymd-0.25.0-updater-000000", ""),
        ];
        make(temp, "ymd-0.24.0-updater-aB3xY", "ymd-0.24.0-installer.exe");
        make(
            temp,
            "ymd-0.24.0-updater-aB3xY90",
            "ymd-0.24.0-installer.exe",
        );
        make(temp, "ymd-0.24-updater-aB3xY9", "ymd-0.24-installer.exe");
        make(
            temp,
            "ymd-0.24.0-updater-aB3xYz",
            "ymd-0.23.0-installer.exe",
        );
        make(temp, "ymd-0.24.0-updater-aB3xYw", "notes.txt");
        make(
            temp,
            "other-0.24.0-updater-aB3xY9",
            "other-0.24.0-installer.exe",
        );
        make(
            temp,
            "ymd-0.24.0-updater-aB3xYv/ymd-0.24.0-installer.exe",
            "",
        );
        fs::write(temp.join("ymd-0.24.0-updater-aB3xYu"), b"a file").unwrap();

        let mut found = left_in(temp, Duration::ZERO);
        found.sort();
        ours.sort();
        assert_eq!(found, ours);
        // They were made now.
        assert!(left_in(temp, DAY).is_empty());
        assert!(left_in(&temp.join("gone"), Duration::ZERO).is_empty());
    }

    /// The folder of temporaries of a computer has thousands of things (R3 in
    /// `docs/specs/desinstalar.md`).
    #[test]
    fn it_looks_at_few_things() {
        let temp = tempfile::tempdir().unwrap();
        for i in 0..5_000 {
            fs::create_dir(temp.path().join(format!("other-{i}"))).unwrap();
        }
        let start = std::time::Instant::now();
        assert!(left_in(temp.path(), Duration::ZERO).is_empty());
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "{:?}",
            start.elapsed()
        );
    }
}
