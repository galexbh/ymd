//! Deleting one thing from the disk, and measuring it, without leaving it: of a link, the link goes
//! and what is behind it stays.

use std::fs::{self, Metadata};
use std::io::{self, ErrorKind};
use std::path::Path;

/// Deletes a file, a link or a whole folder. What is not there is no error. May block (disk).
pub fn erase(path: &Path) -> io::Result<()> {
    gone(match path.symlink_metadata() {
        Ok(meta) if meta.is_symlink() => unlink(path),
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) => Err(e),
    })
}

/// Deletes a folder if nothing is left in it. May block (disk).
pub fn erase_empty(folder: &Path) -> io::Result<()> {
    let deleted = match folder.symlink_metadata() {
        Ok(meta) if !meta.is_symlink() => fs::remove_dir(folder),
        // Somebody put it in another drive: what it leads to is empty too, or stays.
        Ok(_) if is_empty(folder)? => unlink(folder),
        Ok(_) => Ok(()),
        Err(e) => Err(e),
    };
    match deleted {
        Err(e) if e.kind() == ErrorKind::DirectoryNotEmpty => Ok(()),
        deleted => gone(deleted),
    }
}

/// How much `path` takes, whole. What cannot be read counts as nothing. May block (disk).
pub fn size(path: &Path) -> u64 {
    let Ok(meta) = path.symlink_metadata() else {
        return 0;
    };
    if meta.is_dir() {
        let entries = fs::read_dir(path).into_iter().flatten().flatten();
        entries.map(|entry| size(&entry.path())).sum()
    } else if meta.is_file() {
        Metadata::len(&meta)
    } else {
        0
    }
}

fn is_empty(folder: &Path) -> io::Result<bool> {
    Ok(fs::read_dir(folder)?.next().is_none())
}

/// Windows has links to folders, which go as a folder.
fn unlink(link: &Path) -> io::Result<()> {
    if cfg!(windows) && fs::remove_dir(link).is_ok() {
        return Ok(());
    }
    fs::remove_file(link)
}

fn gone(deleted: io::Result<()>) -> io::Result<()> {
    match deleted {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        deleted => deleted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn link(to: &Path, link: &Path) {
        std::os::unix::fs::symlink(to, link).unwrap();
    }

    /// A junction: anybody can make one. It is what people use to move a folder to another drive.
    #[cfg(windows)]
    fn link(to: &Path, link: &Path) {
        let mut make = std::process::Command::new("cmd");
        make.args(["/d", "/c", "mklink", "/J"]).arg(link).arg(to);
        make.stdout(std::process::Stdio::null());
        assert!(make.status().unwrap().success());
    }

    #[test]
    fn what_is_behind_a_link_stays() {
        let dir = tempfile::tempdir().unwrap();
        let (behind, folder) = (dir.path().join("behind"), dir.path().join("folder"));
        fs::create_dir_all(&behind).unwrap();
        fs::create_dir_all(&folder).unwrap();
        fs::write(behind.join("video.mp4"), b"12345").unwrap();
        fs::write(folder.join("own"), b"123").unwrap();
        link(&behind, &folder.join("inside"));
        link(&behind, &dir.path().join("link"));

        assert_eq!(size(&folder), 3);
        assert_eq!(size(&dir.path().join("link")), 0);
        erase(&dir.path().join("link")).unwrap();
        erase(&folder).unwrap();
        assert!(dir.path().join("link").symlink_metadata().is_err());
        assert!(!folder.exists());
        assert!(behind.join("video.mp4").is_file());
    }

    #[test]
    fn a_folder_with_something_stays() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("video.mp4"), b"1").unwrap();
        link(&folder, &dir.path().join("link"));
        for path in ["folder", "link", "gone"] {
            erase_empty(&dir.path().join(path)).unwrap();
        }
        assert!(dir.path().join("link").join("video.mp4").is_file());
        fs::remove_file(folder.join("video.mp4")).unwrap();
        for path in ["link", "folder"] {
            erase_empty(&dir.path().join(path)).unwrap();
            assert!(dir.path().join(path).symlink_metadata().is_err());
        }
    }

    #[test]
    fn a_file_that_only_reads_goes_too() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["alone", "folder/inside"] {
            let file = dir.path().join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, b"1").unwrap();
            let mut only_read = fs::metadata(&file).unwrap().permissions();
            only_read.set_readonly(true);
            fs::set_permissions(&file, only_read).unwrap();
        }
        erase(&dir.path().join("alone")).unwrap();
        erase(&dir.path().join("folder")).unwrap();
        erase(&dir.path().join("gone")).unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
