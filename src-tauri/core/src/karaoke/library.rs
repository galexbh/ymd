//! Where the songs are: a folder for each one, with its two tracks, what its melody is like and
//! what was heard in it. What the words are and when they are sung is in the catalog.
//!
//! A folder is made in `tmp/` and comes here whole. It has the id of the run that made it, so
//! preparing a song again never touches the one there was.

use super::melody::{Melody, Moment, Note, NOTES, STEP};
use super::timing::Heard;
use super::LONGEST;
use crate::history::History;
use crate::model::{CmdResult, CommandError, ErrorCode, JobId, KaraokePulse};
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
/// The milliseconds of each value of `loudness`.
const LOUDNESS_STEP: u64 = 100;
/// The fewest milliseconds there are between two beats: no song has 600 in a minute.
const BEAT_MIN: u64 = 100;

pub fn folder(songs: &Path, id: &JobId) -> PathBuf {
    songs.join(id.to_string())
}

fn damaged(why: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::SongDamaged, why)
}

/// What ymd takes from `song.json` to know that it can be sung.
#[derive(Deserialize)]
struct Sheet {
    version: u32,
    ms: u64,
}

impl Sheet {
    /// How long the song is.
    fn length(&self) -> CmdResult<u64> {
        if self.version != VERSION {
            return Err(damaged(format!("{SHEET} is of version {}", self.version)));
        }
        // What is reserved to put the words in time grows with it.
        if !(1..=LONGEST + ROUNDING).contains(&self.ms) {
            let why = format!("{SHEET} says that it lasts {} ms", self.ms);
            return Err(damaged(why));
        }
        Ok(self.ms)
    }
}

/// And what it takes to count the points and to draw the notes.
#[derive(Deserialize)]
struct Score {
    version: u32,
    ms: u64,
    melody: Curve,
    /// When each one begins and ends, and its pitch.
    notes: Vec<(u64, u64, f32)>,
}

/// A value for each moment, as many in both.
#[derive(Deserialize)]
struct Curve {
    pitch: Vec<Option<f32>>,
    /// From 0 to 100.
    sure: Vec<f32>,
}

/// And what it takes to move the stage.
#[derive(Deserialize)]
struct Music {
    version: u32,
    ms: u64,
    beats: Option<Vec<u64>>,
    loudness: Vec<f64>,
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
    read::<Sheet>(folder, SHEET)?.length()
}

/// What the original voice of the song sings. May block (disk).
pub fn melody(folder: &Path) -> CmdResult<Melody> {
    let Score {
        version,
        ms,
        melody,
        notes,
    } = read(folder, SHEET)?;
    let total = Sheet { version, ms }.length()?;
    let wrong = |what: &str| damaged(format!("{SHEET} has {what}"));
    melody_of(total, melody.pitch, melody.sure, notes).map_err(wrong)
}

/// A melody out of its numbers, if somebody can sing it in a song that lasts `ms`. If not, what it
/// has. How sure each moment is goes from 0 to 100.
pub fn melody_of(
    ms: u64,
    pitch: Vec<Option<f32>>,
    sure: Vec<f32>,
    notes: Vec<(u64, u64, f32)>,
) -> Result<Melody, &'static str> {
    let total = i64::try_from(ms.saturating_add(ROUNDING)).unwrap_or(i64::MAX);
    let long = i64::try_from(pitch.len()).unwrap_or(i64::MAX);
    if pitch.len() != sure.len() || long > total / STEP {
        return Err("a melody that is not as long as it");
    }
    let moments = pitch.into_iter().zip(sure);
    let moments = moments.map(|(pitch, sure)| Moment {
        pitch,
        sure: sure / 100.0,
    });
    let moments: Vec<_> = moments.collect();
    let sung = |moment: &Moment| {
        moment.pitch.is_none_or(|pitch| NOTES.contains(&pitch))
            && (0.0..=1.0).contains(&moment.sure)
    };
    if !moments.iter().all(sung) {
        return Err("a melody that nobody can sing");
    }
    let mut last = 0;
    let notes = notes.into_iter().map(|(start, end, pitch)| {
        let start = i64::try_from(start).ok()?;
        let end = i64::try_from(end).ok()?;
        let after = std::mem::replace(&mut last, end);
        let sung = start >= after && end > start && end <= total && NOTES.contains(&pitch);
        sung.then_some(Note { start, end, pitch })
    });
    let notes = notes.collect::<Option<_>>();
    let notes = notes.ok_or("notes that make no sense")?;
    Ok(Melody { moments, notes })
}

/// What the music of the song does. May block (disk).
pub fn pulse(folder: &Path) -> CmdResult<KaraokePulse> {
    let Music {
        version,
        ms,
        beats,
        loudness,
    } = read(folder, SHEET)?;
    let total = Sheet { version, ms }.length()? + ROUNDING;
    let wrong = |what: &str| damaged(format!("{SHEET} has {what}"));
    let apart = |two: &[u64]| match two {
        [one, next] => next.checked_sub(*one).is_some_and(|gap| gap >= BEAT_MIN),
        _ => true,
    };
    let steady = |beats: &Vec<u64>| {
        beats.last().is_none_or(|last| *last <= total) && beats.windows(2).all(apart)
    };
    if !beats.as_ref().is_none_or(steady) {
        return Err(wrong("a pulse that nobody can follow"));
    }
    if !is_loudness(ms, &loudness) {
        return Err(wrong("music that cannot be that loud"));
    }
    Ok(KaraokePulse { beats, loudness })
}

/// Whether the music of a song that lasts `ms` can be that loud.
pub fn is_loudness(ms: u64, loudness: &[f64]) -> bool {
    let long = u64::try_from(loudness.len()).unwrap_or(u64::MAX);
    long <= ms.saturating_add(ROUNDING) / LOUDNESS_STEP
        && loudness.iter().all(|loud| (0.0..=1.0).contains(loud))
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
    fn the_melody_of_a_song_is_read_or_it_is_damaged() {
        let dir = tempfile::tempdir().unwrap();
        let of = |melody: &str, notes: &str| {
            let sheet = format!(
                r#"{{"version":1,"ms":1000,"melody":{melody},"notes":{notes},"bpm":null}}"#
            );
            super::melody(&song(dir.path(), &sheet))
        };
        let melody = r#"{"pitch":[null,57.1],"sure":[0,93]}"#;
        let read = of(melody, "[[0,300,57.1],[300,700,59]]").unwrap();
        assert_eq!(read.moments[0].pitch, None);
        assert_eq!(read.moments[1].pitch, Some(57.1));
        assert!((read.moments[1].sure - 0.93).abs() < 1e-6);
        assert_eq!((read.notes[1].start, read.notes[1].end), (300, 700));
        assert!(of(r#"{"pitch":[],"sure":[]}"#, "[]").is_ok());

        let long = format!(
            r#"{{"pitch":[{0}],"sure":[{0}]}}"#,
            vec!["1"; 300].join(",")
        );
        for melody in [
            &long,
            r#"{"pitch":[57],"sure":[]}"#,
            r#"{"pitch":[1e300],"sure":[9]}"#,
            r#"{"pitch":[-1],"sure":[9]}"#,
            r#"{"pitch":[57],"sure":[101]}"#,
            r#"{"pitch":[57],"sure":[null]}"#,
        ] {
            let e = of(melody, "[]").unwrap_err();
            assert_eq!(e.code, ErrorCode::SongDamaged, "{melody}");
        }
        for notes in [
            "[[300,300,57]]",
            "[[0,300,57],[200,400,57]]",
            "[[0,9000,57]]",
            "[[0,300,1e39]]",
            "[[-5,300,57]]",
            "[[0,300]]",
            "{}",
        ] {
            let e = of(melody, notes).unwrap_err();
            assert_eq!(e.code, ErrorCode::SongDamaged, "{notes}");
        }
    }

    #[test]
    fn a_song_without_a_clear_beat_follows_its_volume() {
        let dir = tempfile::tempdir().unwrap();
        let of = |beats: &str, loudness: &str| {
            let sheet =
                format!(r#"{{"version":1,"ms":1000,"beats":{beats},"loudness":{loudness}}}"#);
            super::pulse(&song(dir.path(), &sheet))
        };
        let read = of("[120,620]", "[0,0.31,1]").unwrap();
        assert_eq!(read.beats, Some(vec![120, 620]));
        assert_eq!(read.loudness, [0.0, 0.31, 1.0]);
        let unclear = of("null", "[0.5]").unwrap();
        assert_eq!((unclear.beats, unclear.loudness), (None, vec![0.5]));
        assert!(of("[]", "[]").is_ok());

        let long = format!("[{}]", vec!["0.5"; 21].join(","));
        for (beats, loudness) in [
            ("[620,120]", "[]"),
            ("[120,121]", "[]"),
            ("[-5]", "[]"),
            ("[9000]", "[]"),
            ("7", "[]"),
            ("null", "[1.5]"),
            ("null", "[-0.1]"),
            ("null", "[null]"),
            ("null", "null"),
            ("null", &long),
        ] {
            let e = of(beats, loudness).unwrap_err();
            assert_eq!(e.code, ErrorCode::SongDamaged, "{beats} {loudness}");
        }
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
