//! The files of a transcript, next to the video or the song.
//!
//! A name that is taken is never touched without asking: new files are created with
//! `create_new`, which fails if anything is there, a link included. Replacing writes both files
//! beside the old ones first and then renames them, so a full disk leaves the old ones alone.

use crate::model::{CommandError, ErrorCode, MediaKind};
use crate::ytdlp::args::CAPTION_MAX_BYTES;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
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
    let named = |ext: &str| named(media, language, ext);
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

fn named(media: &Path, language: Option<&str>, ext: &str) -> PathBuf {
    let mut name = media.file_stem().unwrap_or_default().to_os_string();
    if let Some(language) = language {
        name.push(format!(".{language}"));
    }
    name.push(format!(".{ext}"));
    media.with_file_name(name)
}

/// The language in the name of `text`, a transcript of `media`. The outer `None` is for a name ymd
/// doesn't give.
fn language_in(media: &Path, text: &Path) -> Option<Option<String>> {
    let name = text.file_name()?.to_str()?;
    let rest = name.strip_prefix(media.file_stem()?.to_str()?)?;
    let language = rest.strip_suffix(".txt")?;
    if language.is_empty() {
        return Some(None);
    }
    let code = language.strip_prefix('.')?;
    let known = matches!(code.len(), 2 | 3) && code.bytes().all(|b| b.is_ascii_lowercase());
    known.then(|| Some(code.to_string()))
}

/// Whether ymd wrote a text in `language` next to `media`. Of a video it writes two files: one
/// alone is somebody else's.
fn wrote(media: &Path, kind: MediaKind, language: Option<&str>) -> bool {
    let there = |ext| named(media, language, ext).is_file();
    there("txt") && (kind == MediaKind::Audio || there("srt"))
}

/// A transcript that is already there, to translate it.
#[derive(Debug, PartialEq, Eq)]
pub struct Kept {
    pub language: Option<String>,
    /// Its `.srt`, or the `.txt` of a song.
    pub body: String,
}

/// What there is to translate to `to` next to `media`.
#[derive(Debug, PartialEq, Eq)]
pub enum Earlier {
    Kept(Kept),
    /// It is in that language.
    Same,
    Nothing,
}

/// Reads the transcript of `media` whose text is `text`: the original, whatever translations are
/// beside it. `spoken` is the language the person says it is in; in another one it is no good.
pub fn earlier(
    media: &Path,
    kind: MediaKind,
    text: &Path,
    spoken: Option<&str>,
    to: &str,
) -> io::Result<Earlier> {
    let Some(language) = language_in(media, text) else {
        return Ok(Earlier::Nothing);
    };
    let other = |code: &str| spoken.is_some_and(|spoken| spoken != code);
    if language.as_deref().is_some_and(other) || !wrote(media, kind, language.as_deref()) {
        return Ok(Earlier::Nothing);
    }
    if language.as_deref() == Some(to) {
        return Ok(Earlier::Same);
    }
    let main = match kind {
        MediaKind::Video => "srt",
        MediaKind::Audio => "txt",
    };
    let mut body = Vec::new();
    File::open(named(media, language.as_deref(), main))?
        .take(CAPTION_MAX_BYTES)
        .read_to_end(&mut body)?;
    Ok(Earlier::Kept(Kept {
        language,
        body: String::from_utf8_lossy(&body).into_owned(),
    }))
}

/// The last text made for `media`, to open it: `original`, or a newer one in `languages`.
pub fn last(
    media: &Path,
    kind: MediaKind,
    original: PathBuf,
    languages: impl Iterator<Item = &'static str>,
) -> PathBuf {
    let since = |text: &Path| {
        let meta = std::fs::metadata(text).ok()?;
        meta.created().or_else(|_| meta.modified()).ok()
    };
    let translation = |language| {
        let text = named(media, Some(language), "txt");
        let made = text != original && wrote(media, kind, Some(language));
        made.then(|| Some((since(&text)?, text)))?
    };
    // Written in the same run they can have the same date.
    let newer = languages
        .filter_map(translation)
        .filter(|(made, _)| since(&original).is_none_or(|original| *made >= original))
        .max();
    newer.map_or(original, |(_, text)| text)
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
    let beside: Vec<PathBuf> = drafts
        .iter()
        .enumerate()
        .map(|(i, draft)| draft.path.with_file_name(format!(".ymd-{tag}-{i}")))
        .collect();
    // Only what this call made: a name that was taken is somebody else's file.
    let undo = |made: &[PathBuf]| made.iter().for_each(|path| discard(path));
    for (i, (draft, beside_it)) in drafts.iter().zip(&beside).enumerate() {
        write_new(beside_it, &draft.body).map_err(|e| {
            undo(&beside[..i]);
            error(&draft.path, &e)
        })?;
    }
    for (i, (draft, beside_it)) in drafts.iter().zip(&beside).enumerate() {
        std::fs::rename(beside_it, &draft.path).map_err(|e| {
            undo(&beside[i..]);
            let mut failed = error(&draft.path, &e);
            let done: Vec<_> = drafts[..i].iter().map(|d| name(&d.path)).collect();
            if !done.is_empty() {
                failed.detail += &format!(" (replaced: {})", done.join(", "));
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
