//! The name a download ends with. When the user's template does not ask for the video's id,
//! yt-dlp still works with it in the name ([`args::ID_MARK`](crate::ytdlp::args::ID_MARK)): it
//! takes a file that is already there for the one it was going to download, so of two videos with
//! the same title the second would be lost. [`without_id`] takes the id off once the file is in
//! its place, unless that name is taken.

use super::tmp::while_in_use;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

/// Renames `file` to its name without the id. `None` when it keeps the one it has: another file
/// is called that, or the id is not in the name as such (a site's id may hold characters that
/// file names can't).
pub(super) fn without_id(file: &Path, id: &str) -> io::Result<Option<PathBuf>> {
    let Some(name) = file.file_name().and_then(|n| n.to_str()) else {
        return Ok(None);
    };
    let mark = format!(" [{id}]");
    let Some((title, rest)) = name.rsplit_once(mark.as_str()) else {
        return Ok(None);
    };
    if title.trim().is_empty() {
        return Ok(None);
    }
    let clean = file.with_file_name(format!("{title}{rest}"));
    // Takes the name before moving there: a rename would replace a file that has it.
    match File::create_new(&clean) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(None),
        Err(e) => return Err(e),
    }
    if let Err(e) = while_in_use(|| std::fs::rename(file, &clean)) {
        if let Err(e) = while_in_use(|| std::fs::remove_file(&clean)) {
            tracing::warn!(error = %e, "could not give back a file name");
        }
        return Err(e);
    }
    Ok(Some(clean))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, content) in files {
            std::fs::write(dir.path().join(name), content).unwrap();
        }
        dir
    }

    fn listing(dir: &tempfile::TempDir) -> Vec<(String, String)> {
        let mut files: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().path())
            .map(|p| {
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                (name, std::fs::read_to_string(&p).unwrap())
            })
            .collect();
        files.sort();
        files
    }

    #[test]
    fn the_id_comes_off_when_the_name_is_free() {
        for (from, to) in [
            ("Canción [dQw4w9WgXcQ].mp3", "Canción.mp3"),
            (
                "Charla [dQw4w9WgXcQ] [1.30-2.45].mp4",
                "Charla [1.30-2.45].mp4",
            ),
            // The title has it too: only the one ymd added goes.
            (
                "A [dQw4w9WgXcQ] B [dQw4w9WgXcQ].mp4",
                "A [dQw4w9WgXcQ] B.mp4",
            ),
        ] {
            let dir = folder(&[(from, "x")]);
            let got = without_id(&dir.path().join(from), "dQw4w9WgXcQ").unwrap();
            assert_eq!(got, Some(dir.path().join(to)), "{from}");
            assert_eq!(listing(&dir), [(to.to_string(), "x".to_string())]);
        }
    }

    #[test]
    fn a_taken_name_is_never_replaced() {
        let dir = folder(&[("Intro.mp4", "first"), ("Intro [b].mp4", "second")]);
        assert_eq!(
            without_id(&dir.path().join("Intro [b].mp4"), "b").unwrap(),
            None
        );
        assert_eq!(
            listing(&dir),
            [
                ("Intro [b].mp4".to_string(), "second".to_string()),
                ("Intro.mp4".to_string(), "first".to_string()),
            ]
        );
    }

    #[test]
    fn a_name_without_the_id_or_without_a_title_stays() {
        for name in ["Intro.mp4", "Intro [other].mp4", " [b].mp4"] {
            let dir = folder(&[(name, "x")]);
            assert_eq!(without_id(&dir.path().join(name), "b").unwrap(), None);
            assert_eq!(listing(&dir), [(name.to_string(), "x".to_string())]);
        }
    }

    /// Some versions of Windows take these names for devices, whatever their extension.
    #[test]
    fn a_title_that_names_a_device_keeps_its_file() {
        for title in ["CON", "NUL", "AUX"] {
            let name = format!("{title} [b].mp4");
            let dir = folder(&[(&name, "x")]);
            let file = dir.path().join(&name);
            let now = without_id(&file, "b").ok().flatten().unwrap_or(file);
            assert_eq!(std::fs::read_to_string(now).unwrap(), "x", "{title}");
        }
    }

    #[test]
    fn a_file_that_is_gone_leaves_nothing_behind() {
        let dir = folder(&[]);
        assert!(without_id(&dir.path().join("Intro [b].mp4"), "b").is_err());
        assert_eq!(listing(&dir), []);
    }
}
