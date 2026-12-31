//! The albums: some entries of the catalog with a name. No file is moved.
//!
//! An album is only a note, and an entry can be in several. A trigger of the database takes an entry
//! out of them when it goes, whichever way it goes, and the album stays. Its name says something of
//! the person: it is here and in the window, never in a log, a path or an argument.

use super::{normalize_time, History};
use crate::model::{
    Album, AlbumChoice, AlbumItemsChange, CmdResult, CommandError, ErrorCode, HistoryItem,
    ItemAlbums, JobId,
};
use crate::text::plain;
use anyhow::bail;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use std::collections::HashMap;

/// Characters of a name. The window has the same limit (`NAME_CHARS`).
pub const NAME_CHARS: usize = 60;
/// How many albums there can be, and how many entries change at once.
pub const MOST: usize = 500;

/// The name of an album: one short line, with nothing in it that cannot be seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumName(String);

impl AlbumName {
    /// Cleans what somebody wrote: the person, or whoever named a playlist.
    pub fn new(text: &str) -> CmdResult<Self> {
        let name: String = plain(text).chars().take(NAME_CHARS).collect();
        // It can be cut just after a word.
        let name = name.trim_end();
        if name.is_empty() {
            let why = "there is nothing to read in the name";
            return Err(CommandError::new(ErrorCode::AlbumNameInvalid, why));
        }
        Ok(Self(name.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Two names with the same one are the same name.
    fn key(&self) -> String {
        self.0.to_lowercase()
    }
}

/// Where the file of a download went. It is what the download goes on with: from its first file on it
/// remembers the album and not the name, so another name makes no other album, and one that was
/// deleted does not come back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placed {
    In(i64),
    /// Only in the catalog: it asked for no album, or it is gone.
    Nowhere,
    /// The same, because there are [`MOST`] albums and none has the name it asked for.
    NoRoom,
}

impl Placed {
    /// What the next file of the download asks for.
    pub fn next(self) -> Option<AlbumChoice> {
        match self {
            Self::In(id) => Some(AlbumChoice::Id(id)),
            Self::Nowhere | Self::NoRoom => None,
        }
    }
}

fn gone() -> CommandError {
    CommandError::new(ErrorCode::AlbumGone, "the album is no longer there")
}

/// What it means that the database does not take a name: there are no two with the same key.
fn refused(e: rusqlite::Error) -> anyhow::Error {
    if e.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation) {
        let why = "another album has that name";
        return CommandError::new(ErrorCode::AlbumNameTaken, why).into();
    }
    e.into()
}

impl History {
    /// Every album, by its name in lowercase: the window puts them in the order of its language.
    pub fn albums(&self) -> anyhow::Result<Vec<Album>> {
        let conn = self.conn();
        // The last entry that was noted is the newest.
        let mut stmt = conn.prepare(
            "SELECT id, name,
                (SELECT COUNT(*) FROM album_items WHERE album_id = albums.id),
                (SELECT thumbnail FROM album_items JOIN downloads ON downloads.id = item_id
                 WHERE album_id = albums.id AND thumbnail IS NOT NULL
                 ORDER BY item_id DESC LIMIT 1)
             FROM albums ORDER BY name_key",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)?, r.get(3)?))
        })?;
        rows.map(|row| {
            let (id, name, count, cover) = row?;
            Ok(Album {
                id,
                name,
                count: u64::try_from(count)?,
                cover,
            })
        })
        .collect()
    }

    /// How many albums there are, for who may not know their names.
    pub fn count_albums(&self) -> anyhow::Result<u64> {
        let count: i64 = self
            .conn()
            .query_row("SELECT COUNT(*) FROM albums", [], |r| r.get(0))?;
        Ok(u64::try_from(count)?)
    }

    pub fn create_album(&self, name: &AlbumName) -> anyhow::Result<Album> {
        let Some(id) = make(&self.conn(), name)? else {
            let why = format!("there are {MOST} albums already");
            return Err(CommandError::new(ErrorCode::TooManyAlbums, why).into());
        };
        Ok(Album {
            id,
            name: name.as_str().into(),
            count: 0,
            cover: None,
        })
    }

    pub fn rename_album(&self, id: i64, name: &AlbumName) -> anyhow::Result<()> {
        let renamed = self.conn().execute(
            "UPDATE albums SET name = ?2, name_key = ?3 WHERE id = ?1",
            params![id, name.as_str(), name.key()],
        );
        if renamed.map_err(refused)? == 0 {
            return Err(gone().into());
        }
        Ok(())
    }

    /// Its entries stay in the catalog. One that is not there is deleted already.
    pub fn delete_album(&self, id: i64) -> anyhow::Result<()> {
        self.conn()
            .execute("DELETE FROM albums WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Puts entries in albums and takes them out of others, all of it or nothing. What is gone is left
    /// out, except an album that somebody chose to put them in.
    pub fn change_album_items(&self, change: &AlbumItemsChange) -> anyhow::Result<()> {
        let AlbumItemsChange {
            item_ids,
            add,
            remove,
        } = change;
        if [item_ids, add, remove].iter().any(|ids| ids.len() > MOST) {
            bail!("at most {MOST} files and {MOST} albums change at once");
        }
        let mut conn = self.conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        {
            let mut take =
                tx.prepare("DELETE FROM album_items WHERE album_id = ?1 AND item_id = ?2")?;
            for album in remove {
                for item in item_ids {
                    take.execute([album, item])?;
                }
            }
        }
        for album in add {
            if !put(&tx, *album, item_ids)? {
                return Err(gone().into());
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// The albums of some entries, for who has them selected. One that is gone is not in the answer.
    pub fn albums_of(&self, item_ids: &[i64]) -> anyhow::Result<Vec<ItemAlbums>> {
        if item_ids.len() > MOST {
            bail!("at most {MOST} files are looked at once");
        }
        let conn = self.conn();
        let mut is_there = conn.prepare("SELECT EXISTS (SELECT 1 FROM downloads WHERE id = ?1)")?;
        let mut albums = conn.prepare(OF_ITEM)?;
        let mut there = Vec::with_capacity(item_ids.len());
        for &id in item_ids {
            if is_there.query_row([id], |r| r.get(0))? {
                let albums = albums.query_map([id], |r| r.get(0))?;
                let albums = albums.collect::<Result<_, _>>()?;
                there.push(ItemAlbums { id, albums });
            }
        }
        Ok(there)
    }
}

const OF_ITEM: &str = "SELECT album_id FROM album_items WHERE item_id = ?1 ORDER BY album_id";

/// Makes an album, if there is room for one more.
fn make(conn: &Connection, name: &AlbumName) -> anyhow::Result<Option<i64>> {
    let made = conn.execute(
        "INSERT INTO albums (name, name_key, created_at)
         SELECT ?1, ?2, ?3 WHERE (SELECT COUNT(*) FROM albums) < ?4",
        params![
            name.as_str(),
            name.key(),
            normalize_time(None),
            i64::try_from(MOST)?
        ],
    );
    Ok((made.map_err(refused)? > 0).then(|| conn.last_insert_rowid()))
}

/// The album with this name. If there is none, it is made, unless there is no room.
fn named(tx: &Transaction<'_>, name: &AlbumName) -> anyhow::Result<Option<i64>> {
    let there = "SELECT id FROM albums WHERE name_key = ?1";
    let there = tx.query_row(there, [name.key()], |r| r.get(0)).optional()?;
    there.map_or_else(|| make(tx, name), |id| Ok(Some(id)))
}

/// Puts the entry of a file that `job` saved in the album it asks for, and notes in the row of the
/// download what it goes on with. An album that only had a name is made here, in the change that notes
/// the file: a download that saves nothing leaves no empty album.
pub(super) fn place(
    tx: &Transaction<'_>,
    job: &JobId,
    asked: &AlbumChoice,
    item: i64,
) -> anyhow::Result<Placed> {
    let album = match asked {
        AlbumChoice::Id(id) => Some(*id),
        AlbumChoice::Name(name) => match AlbumName::new(name) {
            Ok(name) => named(tx, &name)?,
            // The queue takes no such name: somebody wrote it in the row.
            Err(_) => return Ok(Placed::Nowhere),
        },
    };
    let placed = match album {
        Some(id) if put(tx, id, &[item])? => Placed::In(id),
        Some(_) => Placed::Nowhere,
        None => Placed::NoRoom,
    };
    let next = placed.next();
    if next.as_ref() != Some(asked) {
        let (id, _) = columns(next.as_ref());
        tx.execute(
            "UPDATE pending_jobs SET album_id = ?2, album_name = NULL WHERE id = ?1",
            params![job.to_string(), id],
        )?;
    }
    Ok(placed)
}

/// What a download asks for, as its row has it: the album, or the name of the one it is to make.
pub(super) fn columns(asked: Option<&AlbumChoice>) -> (Option<i64>, Option<&str>) {
    match asked {
        Some(AlbumChoice::Id(id)) => (Some(*id), None),
        Some(AlbumChoice::Name(name)) => (None, Some(name)),
        None => (None, None),
    }
}

/// Puts entries in an album. Without the album there is nowhere to put them, and it says `false`.
pub(super) fn put(tx: &Transaction<'_>, album: i64, items: &[i64]) -> rusqlite::Result<bool> {
    let is_there = "SELECT EXISTS (SELECT 1 FROM albums WHERE id = ?1)";
    if !tx.query_row(is_there, [album], |r| r.get(0))? {
        return Ok(false);
    }
    let mut put = tx.prepare_cached(
        "INSERT OR IGNORE INTO album_items (album_id, item_id)
         SELECT ?1, id FROM downloads WHERE id = ?2",
    )?;
    for item in items {
        put.execute([album, *item])?;
    }
    Ok(true)
}

/// Notes in each entry the albums it is in.
pub(super) fn fill<'i>(
    conn: &Connection,
    items: impl Iterator<Item = &'i mut HistoryItem>,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(OF_ITEM)?;
    for item in items {
        let albums = stmt.query_map([item.id], |r| r.get(0))?;
        item.albums = albums.collect::<Result<_, _>>()?;
    }
    Ok(())
}

/// The albums of the entries that can be sung, by entry. All of them at once: so are they shown.
pub(super) fn of_songs(conn: &Connection) -> rusqlite::Result<HashMap<i64, Vec<i64>>> {
    let mut stmt = conn.prepare(
        "SELECT item_id, album_id FROM songs JOIN album_items USING (item_id)
         ORDER BY item_id, album_id",
    )?;
    let mut albums: HashMap<i64, Vec<i64>> = HashMap::new();
    for place in stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))? {
        let (item, album) = place?;
        albums.entry(item).or_default().push(album);
    }
    Ok(albums)
}

/// The entry that takes the place of those of `filepath` goes in their albums, whatever it is: a
/// section is still what the person put there. It has to be before they go, because a trigger takes
/// their albums with them.
pub(super) fn inherit(tx: &Transaction<'_>, filepath: &str, new: i64) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT OR IGNORE INTO album_items (album_id, item_id)
         SELECT album_id, ?1 FROM album_items JOIN downloads ON id = item_id
         WHERE filepath = ?2 AND id <> ?1",
        params![new, filepath],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
