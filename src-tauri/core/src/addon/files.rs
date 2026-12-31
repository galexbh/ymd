//! Puts what an add-on makes next to the file it comes from.
//!
//! A name that is taken is never touched without asking: new files are created with
//! `create_new`, which fails if anything is there, a link included. Replacing writes all of them
//! first, those that replace another beside it, and then renames these, so a full disk leaves the
//! old ones alone. It is only for the files the question named: with another one in the way, it is
//! asked again. The file of an entry of the catalog stays whatever the answer is.

use crate::history::History;
use crate::model::{CmdResult, CommandError, ErrorCode};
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
    /// Names of those of them that are of an entry of the catalog.
    Listed(Vec<String>),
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

fn is_there(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Names of those of `files` that are there.
pub fn taken<'a>(files: impl Iterator<Item = &'a Path>) -> Vec<String> {
    files.filter(|path| is_there(path)).map(name).collect()
}

/// Names of those of `files` that are there and are of an entry of the catalog. Nothing takes their
/// place, whatever somebody says. May block (disk, SQLite).
pub fn listed<'a>(
    files: impl Iterator<Item = &'a Path>,
    history: &History,
) -> CmdResult<Vec<String>> {
    let there: Vec<_> = files.filter(|path| is_there(path)).collect();
    let listed = history.entries_among(&there)?;
    Ok(listed.into_iter().map(name).collect())
}

/// The files in the way of `files`, all of them, if there is one that is not `agreed` yet.
pub fn in_the_way<'a>(files: impl Iterator<Item = &'a Path>, agreed: &[String]) -> Vec<String> {
    let taken = taken(files);
    if taken.iter().all(|name| agreed.contains(name)) {
        return Vec::new();
    }
    taken
}

/// Why a result is not saved where [`listed`] says that there is something.
pub fn in_catalog() -> CommandError {
    let why = "a file of the catalog has the name of the result";
    CommandError::new(ErrorCode::InCatalog, why)
}

/// Writes every file, or none: over those whose names are `agreed`, and over no other nor over one of
/// the catalog. `tag` makes the temporary names unique. A large file takes a while: once it is not
/// `wanted` any more, it stops with an error.
pub fn put(
    drafts: &[Draft],
    agreed: &[String],
    tag: &str,
    wanted: &dyn Fn() -> bool,
    history: &History,
) -> Result<(), Failure> {
    spare(paths(drafts), history)?;
    if agreed.is_empty() {
        return create(drafts, wanted);
    }
    replace(drafts, agreed, tag, wanted, history)
}

fn paths(drafts: &[Draft]) -> impl Iterator<Item = &Path> {
    drafts.iter().map(|draft| draft.path.as_path())
}

fn spare<'a>(files: impl Iterator<Item = &'a Path>, history: &History) -> Result<(), Failure> {
    match listed(files, history) {
        Ok(names) if names.is_empty() => Ok(()),
        Ok(names) => Err(Failure::Listed(names)),
        Err(e) => Err(Failure::Error(e)),
    }
}

fn create(drafts: &[Draft], wanted: &dyn Fn() -> bool) -> Result<(), Failure> {
    let taken = taken(paths(drafts));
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

/// A file on its way to its place.
struct Step<'a> {
    draft: &'a Draft,
    /// Where it waits to replace the one that is there. Without a yes there is nothing to replace: it
    /// is written in its place, and that fails if anything is there by then.
    beside: Option<PathBuf>,
}

impl Step<'_> {
    fn written(&self) -> &Path {
        self.beside.as_deref().unwrap_or(&self.draft.path)
    }
}

fn replace(
    drafts: &[Draft],
    agreed: &[String],
    tag: &str,
    wanted: &dyn Fn() -> bool,
    history: &History,
) -> Result<(), Failure> {
    let in_the_way = in_the_way(paths(drafts), agreed);
    if !in_the_way.is_empty() {
        return Err(Failure::Taken(in_the_way));
    }
    let steps = drafts.iter().enumerate().map(|(i, draft)| {
        let replaces = agreed.contains(&name(&draft.path));
        let beside = || draft.path.with_file_name(format!(".ymd-{tag}-{i}"));
        let beside = replaces.then(beside);
        Step { draft, beside }
    });
    let steps: Vec<_> = steps.collect();
    // Only what this call made: a name that was taken is somebody else's file.
    let undo = |made: &[Step]| made.iter().for_each(|step| discard(step.written()));
    for (i, step) in steps.iter().enumerate() {
        write_new(step.written(), &step.draft.body, wanted).map_err(|e| {
            undo(&steps[..i]);
            if step.beside.is_none() && e.kind() == ErrorKind::AlreadyExists {
                // One that arrived meanwhile. The question is for all of them.
                return Failure::Taken(taken(paths(drafts)));
            }
            Failure::Error(error(&step.draft.path, &e))
        })?;
    }
    // From here on there is no way back, and writing them may have taken long.
    if !wanted() {
        undo(&steps);
        return Err(Failure::Error(CommandError::unknown(UNWANTED)));
    }
    let (replacing, new): (Vec<_>, Vec<_>) = steps.into_iter().partition(|s| s.beside.is_some());
    let undo_all = |left: &[Step]| {
        undo(left);
        undo(&new);
    };
    let old = replacing.iter().map(|step| step.draft.path.as_path());
    spare(old, history).inspect_err(|_| undo_all(&replacing))?;
    for (i, step) in replacing.iter().enumerate() {
        std::fs::rename(step.written(), &step.draft.path).map_err(|e| {
            undo_all(&replacing[i..]);
            let mut failed = error(&step.draft.path, &e);
            let done = replacing[..i].iter().map(|step| name(&step.draft.path));
            let done: Vec<_> = done.collect();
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

/// An error when the folder `dir` doesn't take new files, before working for something that could not
/// be saved in it. Only what is sure stops it: saving finds out about the rest. May block (disk).
pub fn accepts(dir: &Path) -> CmdResult<()> {
    let trial = dir.join(format!(".ymd-trial-{}", uuid::Uuid::new_v4().simple()));
    let e = match File::create_new(&trial) {
        Ok(file) => {
            drop(file);
            discard(&trial);
            return Ok(());
        }
        Err(e) => error(dir, &e),
    };
    if e.code == ErrorCode::Unknown {
        log::warn!("add-on: a folder does not say whether it takes files");
        return Ok(());
    }
    Err(e)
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
