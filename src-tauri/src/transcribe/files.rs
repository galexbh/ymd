//! The files of a transcript, next to the video or the song.
//!
//! A name that is taken is never touched without asking: new files are created with
//! `create_new`, which fails if anything is there, a link included. Replacing writes both files
//! beside the old ones first and then renames them, so a full disk leaves the old ones alone.

use crate::model::{CommandError, ErrorCode, MediaKind};
use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A file to write, whole.
pub struct Draft {
    pub path: PathBuf,
    pub body: String,
}

#[derive(Debug)]
pub enum Failure {
    /// Names of the files already there.
    Taken(Vec<String>),
    Error(CommandError),
}

/// `video.mp4` → `video.es.srt` and `video.es.txt`; a song only gets the text. Without a known
/// language, `video.srt`. The text comes last.
pub fn drafts(
    media: &Path,
    kind: MediaKind,
    language: Option<&str>,
    srt: String,
    text: String,
) -> Vec<Draft> {
    let named = |ext: &str| {
        let mut name = media.file_stem().unwrap_or_default().to_os_string();
        if let Some(language) = language {
            name.push(format!(".{language}"));
        }
        name.push(format!(".{ext}"));
        media.with_file_name(name)
    };
    let mut drafts = Vec::new();
    if kind == MediaKind::Video {
        drafts.push(Draft {
            path: named("srt"),
            body: srt,
        });
    }
    drafts.push(Draft {
        path: named("txt"),
        body: text,
    });
    drafts
}

/// Size and date of a file, to tell later whether it is still the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    pub fn of(file: &Path) -> io::Result<Self> {
        let meta = std::fs::metadata(file)?;
        Ok(Self {
            len: meta.len(),
            modified: meta.modified().ok(),
        })
    }
}

/// Writes every file, or none.
pub fn create(drafts: &[Draft]) -> Result<(), Failure> {
    let taken: Vec<String> = drafts
        .iter()
        .filter(|d| d.path.symlink_metadata().is_ok())
        .map(|d| name(&d.path))
        .collect();
    if !taken.is_empty() {
        return Err(Failure::Taken(taken));
    }
    for (i, draft) in drafts.iter().enumerate() {
        if let Err(e) = write_new(&draft.path, &draft.body) {
            for done in &drafts[..i] {
                discard(&done.path);
            }
            return Err(match e.kind() {
                // Somebody else made it a moment ago.
                ErrorKind::AlreadyExists => Failure::Taken(vec![name(&draft.path)]),
                _ => Failure::Error(error(&draft.path, &e)),
            });
        }
    }
    Ok(())
}

/// Takes back what [`create`] wrote.
pub fn take_back(drafts: &[Draft]) {
    drafts.iter().for_each(|draft| discard(&draft.path));
}

/// Writes every file over whatever has its name. `tag` makes the temporary names unique.
pub fn replace(drafts: &[Draft], tag: &str) -> Result<(), CommandError> {
    let beside = |draft: &Draft| {
        draft
            .path
            .with_file_name(format!(".ymd-{tag}-{}", ext(draft)))
    };
    // Only what this call made: a name that was taken is somebody else's file.
    let undo = |made: &[Draft]| made.iter().for_each(|d| discard(&beside(d)));
    for (i, draft) in drafts.iter().enumerate() {
        write_new(&beside(draft), &draft.body).map_err(|e| {
            undo(&drafts[..i]);
            error(&draft.path, &e)
        })?;
    }
    for (i, draft) in drafts.iter().enumerate() {
        std::fs::rename(beside(draft), &draft.path).map_err(|e| {
            undo(&drafts[i..]);
            let mut failed = error(&draft.path, &e);
            if let Some(done) = i.checked_sub(1).and_then(|last| drafts.get(last)) {
                failed.detail += &format!(" ({} was replaced)", name(&done.path));
            }
            failed
        })?;
    }
    Ok(())
}

/// Creates `path`; what it could not finish does not stay.
fn write_new(path: &Path, body: &str) -> io::Result<()> {
    let mut file = File::options().write(true).create_new(true).open(path)?;
    file.write_all(body.as_bytes())
        // Before it takes the place of another: a power cut would leave neither.
        .and_then(|()| file.sync_all())
        .inspect_err(|_| discard(path))
}

fn discard(path: &Path) {
    if let Err(e) = std::fs::remove_file(path) {
        if e.kind() != ErrorKind::NotFound {
            log::warn!("transcript: a file could not be removed: {}", e.kind());
        }
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn ext(draft: &Draft) -> String {
    draft
        .path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn error(path: &Path, e: &io::Error) -> CommandError {
    let code = match e.kind() {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => ErrorCode::FolderNotWritable,
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => ErrorCode::DiskFull,
        // The folder is gone, and the video with it.
        ErrorKind::NotFound => ErrorCode::FileChanged,
        _ => ErrorCode::Unknown,
    };
    CommandError::new(code, format!("{}: {e}", name(path)))
}

#[cfg(test)]
mod tests;
