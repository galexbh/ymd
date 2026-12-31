//! The files of a transcript, next to the video or the song. [`crate::addon::files`] puts them
//! there.

use crate::addon::files::{Body, Draft};
use crate::model::MediaKind;
use crate::ytdlp::args::CAPTION_MAX_BYTES;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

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
            body: Body::Text(srt),
        });
    }
    drafts.push(Draft {
        path: named("txt"),
        body: Body::Text(text),
    });
    drafts
}

/// `video.mp4` → `video.es.srt`.
pub fn named(media: &Path, language: Option<&str>, ext: &str) -> PathBuf {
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

/// A text ymd wrote next to a video or a song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub language: Option<String>,
    /// The one with all it has: the `.srt` of a video, or the `.txt` of a song.
    pub file: PathBuf,
}

/// The text of `media` in `language`, if ymd wrote it and it is still there. May block (disk).
pub fn written(media: &Path, kind: MediaKind, language: Option<&str>) -> Option<Written> {
    let main = match kind {
        MediaKind::Video => "srt",
        MediaKind::Audio => "txt",
    };
    wrote(media, kind, language).then(|| Written {
        language: language.map(str::to_owned),
        file: named(media, language, main),
    })
}

/// The transcript of `media` whose text is `text`: the original, whatever translations are beside
/// it. One of another folder says nothing of what is in this one. May block (disk).
pub fn original(media: &Path, kind: MediaKind, text: &Path) -> Option<Written> {
    if text.parent() != media.parent() {
        return None;
    }
    written(media, kind, language_in(media, text)?.as_deref())
}

/// The [`original`], unless the person says that another language is spoken: then it is no good.
/// May block (disk).
pub fn kept(media: &Path, kind: MediaKind, text: &Path, spoken: Option<&str>) -> Option<Written> {
    let other = |code: &str| spoken.is_some_and(|spoken| spoken != code);
    let text = original(media, kind, text);
    text.filter(|text| !text.language.as_deref().is_some_and(other))
}

/// What a text says. One that is not of ymd any more can be of any size: it reads the start.
pub fn read(file: &Path) -> io::Result<String> {
    let mut body = Vec::new();
    File::open(file)?
        .take(CAPTION_MAX_BYTES)
        .read_to_end(&mut body)?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

/// A transcript that is already there, to translate it.
#[derive(Debug, PartialEq, Eq)]
pub struct Kept {
    pub text: Written,
    /// What is in its file.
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

/// Reads the text that is [`kept`].
pub fn earlier(
    media: &Path,
    kind: MediaKind,
    text: &Path,
    spoken: Option<&str>,
    to: &str,
) -> io::Result<Earlier> {
    let Some(text) = kept(media, kind, text, spoken) else {
        return Ok(Earlier::Nothing);
    };
    if text.language.as_deref() == Some(to) {
        return Ok(Earlier::Same);
    }
    Ok(Earlier::Kept(Kept {
        body: read(&text.file)?,
        text,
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

#[cfg(test)]
mod tests;
