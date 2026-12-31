//! The songs of Karaoke: what was prepared from an entry of the catalog.
//!
//! A song is of its entry and leaves with it, whichever way the entry goes: a trigger of the
//! database takes its row, and the folder with its sound is deleted by whoever put it there.

use super::{albums, Drives, History};
use crate::diagnostics::wire_name;
use crate::model::{
    JobId, KaraokeSong, LyricLine, LyricsMarks, LyricsSource, SingDifficulty, SongKey, SongMark,
};
use rusqlite::types::{FromSql, FromSqlResult, ValueRef};
use rusqlite::{params, OptionalExtension, Transaction};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// The words of a song and when they are sung.
#[derive(Debug, Clone, PartialEq)]
pub struct Lyrics {
    pub source: LyricsSource,
    pub marks: LyricsMarks,
    pub reviewed: bool,
    pub lines: Vec<LyricLine>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    /// The folder with its sound, by its name. Each time it is prepared it is another one.
    pub folder: JobId,
    pub ms: u64,
    /// Somebody sings in the original.
    pub has_voice: bool,
    pub lyrics: Lyrics,
}

/// A video as yt-dlp names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// The site: `extractor_key`.
    pub extractor: String,
    /// Its id there.
    pub id: String,
    pub title: String,
}

/// A value kept with the name it has for the window.
fn named<T: DeserializeOwned>(name: String) -> anyhow::Result<T> {
    Ok(serde_json::from_value(serde_json::Value::String(name))?)
}

/// The best mark of a song in each difficulty.
type Best = BTreeMap<SingDifficulty, Mark>;

#[derive(Serialize, Deserialize)]
struct Mark {
    points: u32,
    name: String,
}

/// Those that were saved. A mark is not worth losing a song, so what makes no sense is none.
fn marks(best: &str) -> Best {
    serde_json::from_str(best).unwrap_or_else(|e| {
        log::warn!(
            "history: the marks of a song cannot be read: {:?}",
            e.classify()
        );
        Best::new()
    })
}

/// A key is not worth losing a song either: one that makes no sense is the original.
impl FromSql for SongKey {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let key = i64::column_result(value).ok();
        let key = key.and_then(|semitones| Self::try_from(semitones).ok());
        Ok(key.unwrap_or_else(|| {
            log::warn!("history: the key of a song makes no sense");
            Self::ORIGINAL
        }))
    }
}

/// Whether they are the same words at the same times. Looking at a line makes it sure, and it is
/// still what was sung.
pub fn same_lines(a: &[LyricLine], b: &[LyricLine]) -> bool {
    let same =
        |a: &LyricLine, b: &LyricLine| (a.start, a.end) == (b.start, b.end) && a.words == b.words;
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
}

/// Whether these are the lines that were `saved`. What cannot be read is none.
fn are_saved(saved: &str, lines: &[LyricLine]) -> bool {
    serde_json::from_str::<Vec<LyricLine>>(saved).is_ok_and(|saved| same_lines(&saved, lines))
}

impl History {
    /// Every song, from the last one that was prepared.
    pub fn songs(&self) -> anyhow::Result<Vec<KaraokeSong>> {
        let (rows, mut places) = {
            let conn = self.conn();
            let mut stmt = conn.prepare(
                "SELECT item_id, title, thumbnail, filepath, ms, source, marks, reviewed, best,
                    has_voice, key
                 FROM songs JOIN downloads ON id = item_id
                 ORDER BY prepared_at DESC, item_id DESC",
            )?;
            let rows = stmt.query_map([], |r| {
                let song = (r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(4)?);
                let lyrics: (String, String, bool) = (r.get(5)?, r.get(6)?, r.get(7)?);
                let texts: (String, String) = (r.get(3)?, r.get(8)?);
                Ok((song, texts, lyrics, (r.get(9)?, r.get(10)?)))
            })?;
            let rows = rows.collect::<Result<Vec<_>, _>>()?;
            (rows, albums::of_songs(&conn)?)
        };
        let mut drives = Drives::default();
        rows.into_iter()
            .map(|(song, (file, best), lyrics, (has_voice, key))| {
                let (item_id, title, thumbnail, ms) = song;
                let (source, marked, reviewed) = lyrics;
                let file = Path::new(&file);
                let best = marks(&best).into_iter();
                let best = best.map(|(difficulty, Mark { points, name })| SongMark {
                    difficulty,
                    points,
                    name,
                });
                Ok(KaraokeSong {
                    item_id,
                    title,
                    thumbnail,
                    ms: u64::try_from(ms)?,
                    source: named(source)?,
                    marks: named(marked)?,
                    reviewed,
                    missing: !drives.connected(file) || !file.is_file(),
                    best: best.collect(),
                    has_voice,
                    key,
                    albums: places.remove(&item_id).unwrap_or_default(),
                })
            })
            .collect()
    }

    pub fn song(&self, item_id: i64) -> anyhow::Result<Option<Song>> {
        let row = self
            .conn()
            .query_row(
                "SELECT folder, ms, source, marks, reviewed, lines, has_voice
                 FROM songs WHERE item_id = ?1",
                [item_id],
                |r| {
                    let texts: [String; 4] = [r.get(0)?, r.get(2)?, r.get(3)?, r.get(5)?];
                    Ok((texts, r.get::<_, i64>(1)?, r.get(4)?, r.get(6)?))
                },
            )
            .optional()?;
        row.map(|(texts, ms, reviewed, has_voice)| {
            let [folder, source, marks, lines] = texts;
            Ok(Song {
                folder: JobId::try_parse(&folder)?,
                ms: u64::try_from(ms)?,
                has_voice,
                lyrics: Lyrics {
                    source: named(source)?,
                    marks: named(marks)?,
                    reviewed,
                    lines: serde_json::from_str(&lines)?,
                },
            })
        })
        .transpose()
    }

    /// Where an entry came from, if it is a whole video of a site and ymd knows which one.
    pub fn origin(&self, item_id: i64) -> anyhow::Result<Option<Origin>> {
        let origin = self.conn().query_row(
            "SELECT extractor, video_id, title FROM downloads
             WHERE id = ?1 AND clip = 0 AND extractor IS NOT NULL AND video_id IS NOT NULL",
            [item_id],
            |r| {
                Ok(Origin {
                    extractor: r.get(0)?,
                    id: r.get(1)?,
                    title: r.get(2)?,
                })
            },
        );
        Ok(origin.optional()?)
    }

    /// The entries with a song made from a video of a site, from the last one that was prepared.
    pub fn songs_from(&self, extractor: &str, id: &str) -> anyhow::Result<Vec<i64>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT item_id FROM songs JOIN downloads ON id = item_id
             WHERE clip = 0 AND video_id = ?1 AND extractor = ?2 COLLATE NOCASE
             ORDER BY prepared_at DESC, item_id DESC",
        )?;
        let items = stmt.query_map([id, extractor], |r| r.get(0))?;
        Ok(items.collect::<Result<_, _>>()?)
    }

    pub fn has_song(&self, item_id: i64) -> anyhow::Result<bool> {
        Ok(self.conn().query_row(
            "SELECT EXISTS (SELECT 1 FROM songs WHERE item_id = ?1)",
            [item_id],
            |r| r.get(0),
        )?)
    }

    /// The key that the song of an entry sounds in. `None` when it has no song.
    pub fn song_key(&self, item_id: i64) -> anyhow::Result<Option<SongKey>> {
        let key =
            self.conn()
                .query_row("SELECT key FROM songs WHERE item_id = ?1", [item_id], |r| {
                    r.get(0)
                });
        Ok(key.optional()?)
    }

    /// Changes the key of a song. `false` when it is not there.
    pub fn set_song_key(&self, item_id: i64, key: SongKey) -> anyhow::Result<bool> {
        let saved = self.conn().execute(
            "UPDATE songs SET key = ?2 WHERE item_id = ?1",
            params![item_id, i64::from(key)],
        )?;
        Ok(saved > 0)
    }

    /// Records the song of an entry, in the place of the one it had, whose key it keeps. `false` when
    /// the entry is no longer there.
    pub fn save_song(&self, item_id: i64, song: &Song) -> anyhow::Result<bool> {
        let lyrics = &song.lyrics;
        let saved = self.conn().execute(
            "INSERT OR REPLACE INTO songs
                (item_id, folder, ms, source, marks, reviewed, lines, prepared_at, has_voice, key)
             SELECT id, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
                COALESCE((SELECT key FROM songs WHERE item_id = ?1), 0)
             FROM downloads WHERE id = ?1",
            params![
                item_id,
                song.folder.to_string(),
                i64::try_from(song.ms)?,
                wire_name(&lyrics.source),
                wire_name(&lyrics.marks),
                lyrics.reviewed,
                serde_json::to_string(&lyrics.lines)?,
                super::normalize_time(None),
                song.has_voice,
            ],
        )?;
        Ok(saved > 0)
    }

    /// Changes the lyrics of the song that is in `folder`. `false` when it is no longer that one:
    /// it was prepared again, or removed. With other lines, its marks start again.
    pub fn save_lyrics(
        &self,
        item_id: i64,
        folder: &JobId,
        lyrics: &Lyrics,
    ) -> anyhow::Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let place = params![item_id, folder.to_string()];
        let before = tx
            .query_row(
                "SELECT lines, best FROM songs WHERE item_id = ?1 AND folder = ?2",
                place,
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?;
        let Some((lines, best)) = before else {
            return Ok(false);
        };
        let best = if are_saved(&lines, &lyrics.lines) {
            best
        } else {
            serde_json::to_string(&Best::new())?
        };
        tx.execute(
            "UPDATE songs SET source = ?3, marks = ?4, reviewed = ?5, lines = ?6, best = ?7
             WHERE item_id = ?1 AND folder = ?2",
            params![
                item_id,
                folder.to_string(),
                wire_name(&lyrics.source),
                wire_name(&lyrics.marks),
                lyrics.reviewed,
                serde_json::to_string(&lyrics.lines)?,
                best,
            ],
        )?;
        tx.commit()?;
        Ok(true)
    }

    /// Keeps a mark of the song that is in `folder`, if it is better than the one there was. `false`
    /// when it is not, or the song is another one by now: its lyrics are no longer the `lines` that
    /// were sung, it was prepared again, or removed.
    pub fn save_mark(
        &self,
        item_id: i64,
        folder: &JobId,
        lines: &[LyricLine],
        mark: SongMark,
    ) -> anyhow::Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let song = tx
            .query_row(
                "SELECT lines, best FROM songs WHERE item_id = ?1 AND folder = ?2",
                params![item_id, folder.to_string()],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?;
        let Some((_, best)) = song.filter(|(saved, _)| are_saved(saved, lines)) else {
            return Ok(false);
        };
        let mut best = marks(&best);
        let SongMark {
            difficulty,
            points,
            name,
        } = mark;
        let before = best.get(&difficulty).map_or(0, |mark| mark.points);
        if points <= before {
            return Ok(false);
        }
        best.insert(difficulty, Mark { points, name });
        tx.execute(
            "UPDATE songs SET best = ?2 WHERE item_id = ?1",
            params![item_id, serde_json::to_string(&best)?],
        )?;
        tx.commit()?;
        Ok(true)
    }

    pub fn remove_song(&self, item_id: i64) -> anyhow::Result<()> {
        self.conn()
            .execute("DELETE FROM songs WHERE item_id = ?1", [item_id])?;
        Ok(())
    }

    /// The folders that are of some song, and the entry of each one. A name that ymd doesn't give
    /// is of none.
    pub fn song_folders(&self) -> anyhow::Result<HashMap<JobId, i64>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT folder, item_id FROM songs")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))?;
        let folders = rows.map(|row| {
            let (folder, item_id) = row?;
            Ok(JobId::try_parse(&folder).ok().map(|id| (id, item_id)))
        });
        Ok(folders
            .filter_map(Result::transpose)
            .collect::<rusqlite::Result<_>>()?)
    }
}

/// The entries of `filepath` go, and the song of the one with this same video stays with the new
/// one: downloading a song again does not take it out of Karaoke.
pub(super) fn replace_entries(
    tx: &Transaction<'_>,
    filepath: &str,
    new: i64,
) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE OR IGNORE songs SET item_id = ?1 WHERE item_id = (
            SELECT old.id FROM downloads AS old JOIN downloads AS new ON new.id = ?1
            WHERE old.filepath = ?2 AND old.id <> ?1 AND old.video_id = new.video_id
            AND old.extractor IS new.extractor AND old.clip = 0 AND new.clip = 0
            ORDER BY old.id DESC LIMIT 1)",
        params![new, filepath],
    )?;
    tx.execute(
        "DELETE FROM downloads WHERE filepath = ?1 AND id <> ?2",
        params![filepath, new],
    )?;
    Ok(())
}
