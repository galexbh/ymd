//! Where the songs are: a folder for each one, with its two tracks, what its melody is like and
//! what was heard in it. What the words are and when they are sung is in the catalog.
//!
//! A folder is made in `tmp/` and comes here whole. It has the id of the run that made it, so
//! preparing a song again never touches the one there was.

use super::timing::Heard;
use super::LONGEST;
use crate::history::History;
use crate::model::{CmdResult, CommandError, ErrorCode, JobId};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const VOICE: &str = "voice.opus";
const MUSIC: &str = "instrumental.opus";
const SHEET: &str = "song.json";
const HEARD: &str = "heard.json";
/// Bytes of the largest of those two that is read. What a melody is like, 100 times a second, takes
/// a few hundred KB in most songs and some MB in one of 20 minutes.
const TEXT_MAX: u64 = 16 * 1024 * 1024;
/// The only version of `song.json` there is.
const VERSION: u32 = 1;
/// Milliseconds that compressing a song can add to it.
const ROUNDING: u64 = 1000;

pub fn folder(songs: &Path, id: &JobId) -> PathBuf {
    songs.join(id.to_string())
}

fn damaged(why: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::SongDamaged, why)
}

/// What ymd takes from `song.json`. The rest, such as the notes, is for the program to read.
#[derive(Deserialize)]
struct Sheet {
    version: u32,
    ms: u64,
}

fn read<T: DeserializeOwned>(folder: &Path, name: &str) -> CmdResult<T> {
    let mut text = Vec::new();
    File::open(folder.join(name))
        .and_then(|file| file.take(TEXT_MAX + 1).read_to_end(&mut text))
        .map_err(|e| damaged(format!("{name} cannot be read: {:?}", e.kind())))?;
    if text.len() as u64 > TEXT_MAX {
        return Err(damaged(format!("{name} is too large")));
    }
    // What serde says of a wrong value can quote it.
    serde_json::from_slice(&text).map_err(|e| {
        damaged(format!(
            "{name} is not what it should be, at column {}",
            e.column()
        ))
    })
}

/// How long the song in `folder` is, once everything it needs is there. May block (disk).
pub fn length(folder: &Path) -> CmdResult<u64> {
    for track in [VOICE, MUSIC] {
        let there = std::fs::symlink_metadata(folder.join(track));
        if !there.is_ok_and(|meta| meta.is_file() && meta.len() > 0) {
            return Err(damaged(format!("{track} is not there")));
        }
    }
    let sheet: Sheet = read(folder, SHEET)?;
    if sheet.version != VERSION {
        return Err(damaged(format!("{SHEET} is of version {}", sheet.version)));
    }
    // What is reserved to put the words in time grows with it.
    if !(1..=LONGEST + ROUNDING).contains(&sheet.ms) {
        return Err(damaged(format!(
            "{SHEET} says that it lasts {} ms",
            sheet.ms
        )));
    }
    Ok(sheet.ms)
}

/// What was heard in the song. May block (disk).
pub fn heard(folder: &Path) -> CmdResult<Heard> {
    read(folder, HEARD)
}

/// Keeps what was heard with the song. May block (disk).
pub fn keep_heard(folder: &Path, heard: &Heard) -> CmdResult<()> {
    let text = serde_json::to_vec(heard).map_err(CommandError::unknown)?;
    std::fs::write(folder.join(HEARD), text).map_err(CommandError::unknown)
}

/// Moves what was made to its place, whole. Windows keeps new files open for a moment, to look for
/// viruses, so it is tried for a while. May block (disk).
pub fn put(made: &Path, place: &Path) -> CmdResult<()> {
    let mut left = 20;
    loop {
        match std::fs::rename(made, place) {
            Ok(()) => return Ok(()),
            Err(e) if left == 0 || e.kind() != std::io::ErrorKind::PermissionDenied => {
                return Err(CommandError::unknown(e))
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
        left -= 1;
    }
}

/// Every folder there is, for when nobody can tell which ones are of a song.
fn all(songs: &Path) -> HashSet<JobId> {
    let entries = std::fs::read_dir(songs).into_iter().flatten().flatten();
    let names = entries.map(|entry| entry.file_name());
    names
        .filter_map(|name| JobId::try_parse(name.to_str()?).ok())
        .collect()
}

/// Deletes the folders of no song, and returns how many went. `used` are those of the songs that
/// are being prepared or sung. May block (disk, SQLite).
pub fn sweep(songs: &Path, history: &History, used: impl FnOnce() -> HashSet<JobId>) -> usize {
    crate::tmp::sweep_orphan_tmp(songs, || {
        // Before looking at the catalog: one that is saved meanwhile is in one or the other.
        let mut keep = used();
        match history.song_folders() {
            Ok(songs) => keep.extend(songs.into_keys()),
            Err(e) => {
                log::warn!("karaoke: cannot read the songs, nothing is cleaned up: {e:#}");
                keep.extend(all(songs));
            }
        }
        keep
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn song(dir: &Path, sheet: &str) -> PathBuf {
        let folder = dir.join(JobId::new_v4().to_string());
        std::fs::create_dir(&folder).unwrap();
        for track in [VOICE, MUSIC] {
            std::fs::write(folder.join(track), "sound").unwrap();
        }
        std::fs::write(folder.join(SHEET), sheet).unwrap();
        folder
    }

    /// What the program writes of the longest song: ymd takes two numbers of it.
    #[test]
    fn a_long_song_with_all_its_melody_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let pitch = vec!["57.12"; 120_000].join(",");
        let sure = vec!["100"; 120_000].join(",");
        let sheet = format!(
            r#"{{"version":1,"ms":1200000,"melody":{{"pitch":[{pitch}],"sure":[{sure}]}},"notes":[]}}"#
        );
        assert!(sheet.len() > 1_000_000);
        assert_eq!(length(&song(dir.path(), &sheet)).unwrap(), 1_200_000);
    }

    #[test]
    fn what_is_not_a_song_says_why_without_quoting_it() {
        let dir = tempfile::tempdir().unwrap();
        for sheet in [
            "",
            r#"{"version":1}"#,
            r#"{"version":2,"ms":1000}"#,
            r#"{"version":1,"ms":0}"#,
            r#"{"version":1,"ms":1300000}"#,
            r#"{"version":1,"ms":"secret"}"#,
        ] {
            let e = length(&song(dir.path(), sheet)).unwrap_err();
            assert_eq!(e.code, ErrorCode::SongDamaged, "{sheet}");
            assert!(!e.detail.contains("secret"), "{}", e.detail);
        }
        let whole = song(dir.path(), r#"{"version":1,"ms":1000}"#);
        assert_eq!(length(&whole).unwrap(), 1000);
        std::fs::write(whole.join(MUSIC), "").unwrap();
        assert!(length(&whole).is_err());
        let heard_of = Heard::default();
        assert!(heard(&whole).is_err());
        keep_heard(&whole, &heard_of).unwrap();
        assert_eq!(heard(&whole).unwrap(), heard_of);
    }

    #[test]
    fn a_song_gets_to_its_place_whole_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let made = song(dir.path(), "{}");
        let place = folder(dir.path(), &JobId::new_v4());
        put(&made, &place).unwrap();
        assert!(!made.exists() && place.join(VOICE).is_file());
        assert!(put(&made, &place).is_err());
        assert!(place.join(VOICE).is_file());
    }
}
