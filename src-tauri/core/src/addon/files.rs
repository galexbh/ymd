//! Puts what an add-on makes next to the file it comes from.
//!
//! A name that is taken is never touched without asking: new files are created with
//! `create_new`, which fails if anything is there, a link included. Replacing writes all of them
//! beside the old ones first and then renames them, so a full disk leaves the old ones alone. It
//! is only for the files the question named: with another one in the way, it is asked again.

use crate::model::{CommandError, ErrorCode};
use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How much of a file is copied before looking whether it is still wanted.
const COPY_STEP: u64 = 8 * 1024 * 1024;

/// The most a name may take: UTF-16 units on Windows, bytes on the others.
pub const NAME_MAX: usize = 255;

const UNWANTED: &str = "nobody wants it any more";

/// A file to write, whole.
pub struct Draft {
    pub path: PathBuf,
    pub body: Body,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Body {
    Text(String),
    /// What this other file has. It is finished, and nobody needs it any more.
    File(PathBuf),
}

#[derive(Debug)]
pub enum Failure {
    /// Names of the files already there.
    Taken(Vec<String>),
    Error(CommandError),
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

    /// Bytes.
    pub fn size(&self) -> u64 {
        self.len
    }
}

/// Names of those of `files` that are there.
pub fn taken<'a>(files: impl Iterator<Item = &'a Path>) -> Vec<String> {
    files
        .filter(|path| path.symlink_metadata().is_ok())
        .map(name)
        .collect()
}

/// The files in the way of `files`, all of them, if there is one that is not `agreed` yet.
pub fn in_the_way<'a>(files: impl Iterator<Item = &'a Path>, agreed: &[String]) -> Vec<String> {
    let taken = taken(files);
    if taken.iter().all(|name| agreed.contains(name)) {
        return Vec::new();
    }
    taken
}

/// Writes every file, or none: over those whose names are `agreed`, and over no other. `tag` makes
/// the temporary names unique. A large file takes a while: once it is not `wanted` any more, it
/// stops with an error.
pub fn put(
    drafts: &[Draft],
    agreed: &[String],
    tag: &str,
    wanted: &dyn Fn() -> bool,
) -> Result<(), Failure> {
    if agreed.is_empty() {
        return create(drafts, wanted);
    }
    replace(drafts, agreed, tag, wanted)
}

fn create(drafts: &[Draft], wanted: &dyn Fn() -> bool) -> Result<(), Failure> {
    let taken = taken(drafts.iter().map(|draft| draft.path.as_path()));
    if !taken.is_empty() {
        return Err(Failure::Taken(taken));
    }
    for (i, draft) in drafts.iter().enumerate() {
        if let Err(e) = write_new(&draft.path, &draft.body, wanted) {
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

/// Takes back what [`put`] wrote, if it replaced nothing.
pub fn take_back(drafts: &[Draft]) {
    drafts.iter().for_each(|draft| discard(&draft.path));
}

fn replace(
    drafts: &[Draft],
    agreed: &[String],
    tag: &str,
    wanted: &dyn Fn() -> bool,
) -> Result<(), Failure> {
    let beside: Vec<PathBuf> = drafts
        .iter()
        .enumerate()
        .map(|(i, draft)| draft.path.with_file_name(format!(".ymd-{tag}-{i}")))
        .collect();
    // Only what this call made: a name that was taken is somebody else's file.
    let undo = |made: &[PathBuf]| made.iter().for_each(|path| discard(path));
    for (i, (draft, beside_it)) in drafts.iter().zip(&beside).enumerate() {
        write_new(beside_it, &draft.body, wanted).map_err(|e| {
            undo(&beside[..i]);
            Failure::Error(error(&draft.path, &e))
        })?;
    }
    // From here on there is no way back, and writing them may have taken long.
    if !wanted() {
        undo(&beside);
        return Err(Failure::Error(CommandError::unknown(UNWANTED)));
    }
    let taken = in_the_way(drafts.iter().map(|draft| draft.path.as_path()), agreed);
    if !taken.is_empty() {
        undo(&beside);
        return Err(Failure::Taken(taken));
    }
    for (i, (draft, beside_it)) in drafts.iter().zip(&beside).enumerate() {
        std::fs::rename(beside_it, &draft.path).map_err(|e| {
            undo(&beside[i..]);
            let mut failed = error(&draft.path, &e);
            let done: Vec<_> = drafts[..i].iter().map(|d| name(&d.path)).collect();
            if !done.is_empty() {
                failed.detail += &format!(" (replaced: {})", done.join(", "));
            }
            Failure::Error(failed)
        })?;
    }
    Ok(())
}

/// Creates `path`; what it could not finish does not stay.
fn write_new(path: &Path, body: &Body, wanted: &dyn Fn() -> bool) -> io::Result<()> {
    let from = match body {
        Body::Text(text) => return write_all(path, &mut text.as_bytes(), wanted),
        Body::File(from) => from,
    };
    // Another program made it, and a power cut could leave its name without what it has.
    let mut from_file = File::options().read(true).write(true).open(from)?;
    from_file.sync_all()?;
    // Without copying it, when both are in the same disk. Like `create_new`, it fails if anything
    // is there.
    match std::fs::hard_link(from, path) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => write_all(path, &mut from_file, wanted),
        linked => linked,
    }
}

fn write_all(path: &Path, body: &mut impl Read, wanted: &dyn Fn() -> bool) -> io::Result<()> {
    let mut file = File::options().write(true).create_new(true).open(path)?;
    copy(body, &mut file, wanted).inspect_err(|_| discard(path))
}

fn copy(from: &mut impl Read, to: &mut File, wanted: &dyn Fn() -> bool) -> io::Result<()> {
    while io::copy(&mut from.by_ref().take(COPY_STEP), to)? > 0 {
        if !wanted() {
            return Err(io::Error::other(UNWANTED));
        }
    }
    // Before it takes the place of another: a power cut would leave neither.
    to.sync_all()
}

fn discard(path: &Path) {
    if let Err(e) = std::fs::remove_file(path) {
        if e.kind() != ErrorKind::NotFound {
            log::warn!("add-on: a file could not be removed: {}", e.kind());
        }
    }
}

/// `video.mp4` and ` (voz).m4a` → `video (voz).m4a`. Of a name that is too long the end stays, which
/// is what tells one from another.
pub fn beside(media: &Path, end: &str) -> PathBuf {
    let stem = media.file_stem().unwrap_or_default().to_string_lossy();
    let stem = shortened(&stem, NAME_MAX.saturating_sub(end.len()));
    media.with_file_name(format!("{stem}{end}"))
}

/// The start of `name` that fits in `limit`.
fn shortened(name: &str, limit: usize) -> &str {
    let mut taken = 0;
    let fits = |c: &char| {
        taken += if cfg!(windows) {
            c.len_utf16()
        } else {
            c.len_utf8()
        };
        taken <= limit
    };
    let end = name.chars().take_while(fits).map(char::len_utf8).sum();
    name.get(..end).unwrap_or(name)
}

/// The last one written of those of `files` that are there. May block (disk).
pub fn last_of(files: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    let there = files.into_iter().filter_map(|file| {
        let meta = std::fs::metadata(&file).ok().filter(|m| m.is_file())?;
        Some((meta.modified().ok(), file))
    });
    there.max_by_key(|(at, _)| *at).map(|(_, file)| file)
}

pub fn name(path: &Path) -> String {
    path.file_name()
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

/// Whether `bytes` more fit in the disk of `dir`. A disk that doesn't tell counts as if they did:
/// writing them will.
#[cfg(unix)]
pub fn fits(dir: &Path, bytes: u64) -> bool {
    let room = rustix::fs::statvfs(dir).map(|disk| disk.f_bavail.saturating_mul(disk.f_frsize));
    !room.is_ok_and(|room| room < bytes)
}

/// Whether `bytes` more fit in the disk of `dir`. A disk that doesn't tell counts as if they did:
/// writing them will.
#[cfg(windows)]
pub fn fits(dir: &Path, bytes: u64) -> bool {
    // Windows keeps the room of a file as soon as it knows its size.
    let trial = dir.join(format!(".ymd-room-{}", uuid::Uuid::new_v4().simple()));
    let Ok(file) = File::create_new(&trial) else {
        return true;
    };
    let kept = file.set_len(bytes);
    drop(file);
    discard(&trial);
    kept.is_ok()
}

#[cfg(test)]
mod tests;
