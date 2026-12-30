//! The song of the room in this computer: what the host tells of theirs, and whether the copy that
//! somebody has is that same recording. All of it may block (disk, SQLite).

use super::match_up::match_up;
use super::say::Chosen;
use super::sheet::Sheet;
use super::trust;
use super::{address, parts};
use crate::history::History;
use crate::karaoke::library;
use crate::model::{CmdResult, CommandError, ErrorCode, JobId, MediaRef};
use std::path::Path;
use std::sync::Arc;

/// The copy that is played here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Own {
    pub item_id: i64,
    /// Its folder. Each time that it is prepared it is another one.
    pub folder: JobId,
    /// How long it is.
    pub ms: u64,
    /// How much later than that of the host it begins, in milliseconds.
    pub later: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// There is none that can be sung. If it is in the catalog, with its file, which entry it is.
    Missing(Option<i64>),
    /// It is another version.
    Other(i64),
    Ready(Own),
}

/// What everybody needs of a song that the host chooses.
pub struct Offer {
    pub chosen: Chosen,
    pub sheet: Arc<Sheet>,
    pub texts: Arc<[String]>,
}

fn damaged(why: &str) -> CommandError {
    CommandError::new(ErrorCode::SongDamaged, why)
}

/// A song of the host, to sing it in the room.
pub fn offer(history: &History, songs: &Path, item_id: i64) -> CmdResult<Offer> {
    let song = history.song(item_id)?;
    let song = song.ok_or_else(|| damaged("it is not prepared"))?;
    if !song.has_voice {
        let why = "nobody sings in it, so there is nothing to compare with";
        return Err(CommandError::new(ErrorCode::NoVoice, why));
    }
    let origin = history.origin(item_id)?.ok_or_else(|| {
        let why = "nobody else could find it: it is a part of a video, or of an unknown site";
        CommandError::new(ErrorCode::UnsupportedUrl, why)
    })?;
    let folder = library::folder(songs, &song.folder);
    let ms = library::length(&folder)?;
    let sheet = Sheet {
        ms,
        marks: song.lyrics.marks,
        lines: song.lyrics.lines,
        melody: library::melody(&folder)?,
        loudness: library::pulse(&folder)?.loudness,
    };
    let text = sheet.write().map_err(CommandError::unknown)?;
    // The host sings with the very same thing as the others, or nobody does.
    let sheet = Sheet::read(&text, ms).ok_or_else(|| damaged("the others could not read it"))?;
    let texts = parts::cut(&text).ok_or_else(|| damaged("it is too large"))?;
    let chosen = trust::chosen(Chosen {
        extractor: origin.extractor,
        id: origin.id,
        title: origin.title,
        ms,
        parts: u16::try_from(texts.len()).map_err(CommandError::unknown)?,
    });
    Ok(Offer {
        chosen: chosen.ok_or_else(|| damaged("its site is not one"))?,
        sheet: Arc::new(sheet),
        texts: texts.into(),
    })
}

/// Which entries can be the song of the room, with the one that was chosen here, if any, before.
pub fn candidates(history: &History, chosen: &Chosen, first: Option<i64>) -> CmdResult<Vec<i64>> {
    let mut items = history.songs_from(&chosen.extractor, &chosen.id)?;
    items.sort_by_key(|item| Some(*item) != first);
    Ok(items)
}

/// Whether one of these is the same recording as the song of the room.
pub fn compare(history: &History, songs: &Path, items: &[i64], sheet: &Sheet) -> CmdResult<Found> {
    let mut other = None;
    for item_id in items {
        let Some(own) = history.song(*item_id)? else {
            continue;
        };
        let folder = library::folder(songs, &own.folder);
        // One that cannot be read has to be prepared again, which is as not having it.
        let (Ok(ms), Ok(pulse)) = (library::length(&folder), library::pulse(&folder)) else {
            continue;
        };
        if let Some(later) = match_up(&sheet.loudness, &pulse.loudness) {
            return Ok(Found::Ready(Own {
                item_id: *item_id,
                folder: own.folder,
                ms,
                later,
            }));
        }
        other.get_or_insert(*item_id);
    }
    Ok(other.map_or(Found::Missing(None), Found::Other))
}

/// The entry of the catalog that could be prepared for the room: its file is there.
pub fn in_catalog(history: &History, chosen: &Chosen) -> CmdResult<Option<i64>> {
    let video = MediaRef {
        site: Some(chosen.extractor.clone()),
        id: chosen.id.clone(),
    };
    let owned = history.owned(&[video])?;
    Ok(owned.first().map(|owned| owned.item.id))
}

/// Where the song of the room is downloaded from, if ymd can make its address.
pub fn address(chosen: &Chosen) -> CmdResult<String> {
    address::of(&chosen.extractor, &chosen.id).ok_or_else(|| {
        let why = "ymd does not know how to make an address of that site";
        CommandError::new(ErrorCode::UnsupportedUrl, why)
    })
}

/// The entry of the catalog that a download of the room left, if it is what was asked for.
pub fn saved(history: &History, seq: u64, chosen: &Chosen) -> CmdResult<i64> {
    let item = history.saved_by(seq)?;
    let origin = item.map(|item| history.origin(item)).transpose()?.flatten();
    let same = origin.is_some_and(|origin| {
        origin.extractor.eq_ignore_ascii_case(&chosen.extractor) && origin.id == chosen.id
    });
    item.filter(|_| same).ok_or_else(|| {
        let why = "what was downloaded is not that song";
        CommandError::new(ErrorCode::UnsupportedUrl, why)
    })
}
