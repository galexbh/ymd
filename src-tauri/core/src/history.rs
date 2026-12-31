//! Download history in SQLite. Owner: D.
//!
//! Schema is versioned with `PRAGMA user_version` (see [`MIGRATIONS`]). Search is
//! case-insensitive for all of Unicode: a lowercased `haystack` column (title + url +
//! filepath) is written on insert and matched with `LIKE ... ESCAPE '\'` against the
//! lowercased, escaped query, so `%` and `_` in user input are literal.

use crate::model::{
    AlbumChoice, Clip, HistoryItem, HistoryPage, HistoryQuery, Job, JobId, MediaKind, MediaRef,
    OwnedItem, PendingJob, Preset,
};
use crate::ytdlp::progress::SavedFile;
use albums::Placed;
use anyhow::{bail, Context};
use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

pub mod albums;
pub mod songs;

pub const LIMIT_MIN: u32 = 1;
pub const LIMIT_MAX: u32 = 500;
/// Largest size (bytes) the WAL file is truncated back to after a checkpoint.
pub const JOURNAL_SIZE_LIMIT: i64 = 4 * 1024 * 1024;
/// How much of the catalog SQLite keeps in memory, if there is that much. With its own limit, 2 MB,
/// a large catalog was read from the disk again in each query.
const CACHE_KIB: i64 = 8 * 1024;
/// From how many entries on it is worth looking for those of an album in the whole catalog.
const MANY: i64 = 500;
/// Unfinished downloads older than this are forgotten at start-up (row and partial files).
pub const PENDING_MAX_AGE_DAYS: i64 = 14;

/// Ordered migrations; index `i` upgrades `user_version` from `i` to `i + 1`.
const MIGRATIONS: &[&str] = &[
    // v1
    "CREATE TABLE IF NOT EXISTS downloads (
        id           INTEGER PRIMARY KEY AUTOINCREMENT,
        url          TEXT NOT NULL,
        title        TEXT NOT NULL,
        filepath     TEXT NOT NULL,
        kind         TEXT NOT NULL,
        preset_name  TEXT NOT NULL,
        size         INTEGER,
        thumbnail    TEXT,
        extractor    TEXT,
        completed_at TEXT NOT NULL,
        haystack     TEXT NOT NULL DEFAULT ''
    );
    CREATE INDEX IF NOT EXISTS idx_downloads_completed_at ON downloads(completed_at);",
    // v2: keep the accession number and the preset id with each archived download.
    "ALTER TABLE downloads ADD COLUMN seq INTEGER;
    ALTER TABLE downloads ADD COLUMN preset_id TEXT;
    CREATE INDEX IF NOT EXISTS idx_downloads_seq ON downloads(seq);",
    // v3: downloads still queued or running when ymd closed, so they can be resumed. Never
    // holds a video password or 2FA code: `needs_secret` only records that one was given.
    "CREATE TABLE IF NOT EXISTS pending_jobs (
        id             TEXT PRIMARY KEY,
        seq            INTEGER NOT NULL,
        url            TEXT NOT NULL,
        preset_id      TEXT NOT NULL,
        playlist_items TEXT,
        output_dir     TEXT NOT NULL,
        title          TEXT,
        thumbnail      TEXT,
        kind           TEXT NOT NULL,
        created_at     TEXT NOT NULL,
        needs_secret   INTEGER NOT NULL DEFAULT 0
    );",
    // v4: the time range (seconds) of a download that cuts a section of the video.
    "ALTER TABLE pending_jobs ADD COLUMN clip_start REAL;
    ALTER TABLE pending_jobs ADD COLUMN clip_end REAL;",
    // v5: one row per saved file. `video_id` (with the site in `extractor`) tells whether a link
    // is already here; `clip` marks a section, which is not the whole video (older ones are
    // known by the ` [1.30-2.45]` their name ends with). A playlist takes one number and many
    // rows, so the last number no longer follows the row ids and has its own counter.
    "ALTER TABLE downloads ADD COLUMN video_id TEXT;
    ALTER TABLE downloads ADD COLUMN clip INTEGER NOT NULL DEFAULT 0;
    UPDATE downloads SET clip = 1
        WHERE filepath GLOB '* [[][0-9]*.[0-9][0-9]-[0-9]*.[0-9][0-9]].*';
    CREATE INDEX IF NOT EXISTS idx_downloads_filepath ON downloads(filepath);
    CREATE TABLE last_number (seq INTEGER NOT NULL);
    INSERT INTO last_number SELECT MAX(
        COALESCE((SELECT seq FROM sqlite_sequence WHERE name = 'downloads'), 0),
        COALESCE((SELECT MAX(seq) FROM downloads), 0));",
    // v6: path of the text of a download's last transcript.
    "ALTER TABLE downloads ADD COLUMN transcript TEXT;",
    // v7: the songs of Karaoke. The lines are a list in JSON: nothing looks inside them. A song
    // leaves with its entry, whoever deletes it.
    "CREATE TABLE songs (
        item_id     INTEGER PRIMARY KEY,
        folder      TEXT NOT NULL,
        ms          INTEGER NOT NULL,
        source      TEXT NOT NULL,
        marks       TEXT NOT NULL,
        reviewed    INTEGER NOT NULL DEFAULT 0,
        lines       TEXT NOT NULL,
        prepared_at TEXT NOT NULL
    );
    CREATE TRIGGER songs_leave_with_their_entry AFTER DELETE ON downloads
        BEGIN DELETE FROM songs WHERE item_id = OLD.id; END;",
    // v8: the best mark of a song in each difficulty, in JSON: nothing looks inside it. With its
    // song it goes wherever that goes, and a song that is prepared again has none.
    "ALTER TABLE songs ADD COLUMN best TEXT NOT NULL DEFAULT '{}';",
    // v9: whether the original of a song has a voice. Nobody looked at it before, so those that
    // were already there have one, until they are prepared again.
    "ALTER TABLE songs ADD COLUMN has_voice INTEGER NOT NULL DEFAULT 1;",
    // v10: the albums, and which entries are in each one. `name_key` is the name in lowercase, to
    // compare them. An entry or an album that goes leaves no trace here, whoever deletes it. A
    // download that is not over will remember its album, or the name of the one it makes.
    "CREATE TABLE albums (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        name       TEXT NOT NULL,
        name_key   TEXT NOT NULL UNIQUE,
        created_at TEXT NOT NULL
    );
    CREATE TABLE album_items (
        album_id INTEGER NOT NULL,
        item_id  INTEGER NOT NULL,
        PRIMARY KEY (album_id, item_id)
    ) WITHOUT ROWID;
    CREATE INDEX album_items_by_item ON album_items(item_id);
    CREATE TRIGGER entries_leave_their_albums AFTER DELETE ON downloads
        BEGIN DELETE FROM album_items WHERE item_id = OLD.id; END;
    CREATE TRIGGER albums_leave_their_entries AFTER DELETE ON albums
        BEGIN DELETE FROM album_items WHERE album_id = OLD.id; END;
    ALTER TABLE pending_jobs ADD COLUMN album_id INTEGER;
    ALTER TABLE pending_jobs ADD COLUMN album_name TEXT;",
    // v11: how many semitones lower or higher than the original a song sounds. It stays when the
    // song is prepared again.
    "ALTER TABLE songs ADD COLUMN key INTEGER NOT NULL DEFAULT 0;",
];

pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

/// What [`history_item`] reads, in its order.
const ITEM_COLUMNS: &str = "id, url, title, filepath, kind, preset_name, size, thumbnail, \
                            extractor, completed_at, seq, preset_id, transcript";

pub struct History {
    conn: Mutex<Connection>,
}

/// The catalog was written by a later version of ymd.
#[derive(Debug, thiserror::Error)]
#[error("history database schema v{0} is newer than this app (v{SCHEMA_VERSION})")]
pub struct Newer(i64);

/// Whether SQLite says that the file is not a database, or that it is broken.
fn is_damaged(e: &anyhow::Error) -> bool {
    use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
    e.chain()
        .filter_map(|cause| cause.downcast_ref::<rusqlite::Error>())
        .filter_map(rusqlite::Error::sqlite_error_code)
        .any(|code| matches!(code, DatabaseCorrupt | NotADatabase))
}

/// What it takes to transcribe a recorded download.
#[derive(Debug, Clone)]
pub struct Recording {
    pub id: i64,
    /// `None` for a file of the person: there is no site to ask.
    pub url: Option<String>,
    pub title: String,
    pub filepath: String,
    pub kind: MediaKind,
    /// The site's id of the video; `None` before v5.
    pub video_id: Option<String>,
    /// A section, not the whole video.
    pub clip: bool,
    /// The one it was downloaded with; `None` before v2.
    pub preset_id: Option<String>,
}

impl Recording {
    /// The page whose captions are the ones of this file: a section has other times, and a file of the
    /// person has no page.
    pub fn site(&self) -> Option<&str> {
        self.url.as_deref().filter(|_| !self.clip)
    }
}

/// A file of the person, to note where it is.
#[derive(Debug, Clone)]
pub struct Own {
    pub filepath: String,
    pub title: String,
    pub kind: MediaKind,
    pub size: u64,
}

/// What [`History::add_own`] did with a file.
#[derive(Debug)]
pub enum Noted {
    New(HistoryItem),
    /// Its entry is as it was.
    Already(HistoryItem),
}

impl History {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let conn = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let mode: String = conn.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            log::warn!("history: journal_mode is {mode}, WAL unavailable");
        }
        // ymd may run for weeks: keep the WAL file from growing past this after checkpoints.
        let _: i64 = conn.query_row(
            &format!("PRAGMA journal_size_limit = {JOURNAL_SIZE_LIMIT}"),
            [],
            |r| r.get(0),
        )?;
        conn.pragma_update(None, "cache_size", -CACHE_KIB)?;
        Self::init(conn)
    }

    /// [`History::open`], for the start of ymd: a damaged database is set aside and a new one
    /// begins, or ymd could never open again.
    pub fn open_or_begin_again(path: &Path) -> anyhow::Result<Self> {
        let damage = match Self::open(path) {
            Err(e) if is_damaged(&e) => e,
            opened => return opened,
        };
        let aside = crate::paths::set_aside(path).context("setting the damaged catalog aside")?;
        // They belong to the old one, and SQLite would apply them to the new one.
        for ext in ["-wal", "-shm"] {
            let with = |file: &Path| {
                let mut name = file.as_os_str().to_owned();
                name.push(ext);
                PathBuf::from(name)
            };
            match std::fs::rename(with(path), with(&aside)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(e).context("setting the damaged catalog aside")
                }
                _ => {}
            }
        }
        log::error!(
            "history: {damage:#}; starting a new one, the damaged file is now {}",
            aside.display()
        );
        Self::open(path)
    }

    pub fn open_in_memory() -> anyhow::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> anyhow::Result<Self> {
        migrate(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Current `user_version` of the database.
    pub fn schema_version(&self) -> anyhow::Result<i64> {
        Ok(self
            .conn()
            .query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    /// Highest accession number ever recorded (0 when none), so the next session goes on from
    /// it. It never goes back down, even after deletes or `clear`.
    pub fn max_seq_hint(&self) -> u64 {
        let conn = self.conn();
        let highest = |sql: &str| -> Option<i64> {
            conn.query_row(sql, [], |r| r.get(0)).unwrap_or_else(|e| {
                log::warn!("history: cannot read the last number: {e}");
                None
            })
        };
        let recorded = highest("SELECT MAX(seq) FROM last_number");
        // Unfinished downloads keep their number: the next one must come after them too.
        let from_pending = highest("SELECT MAX(seq) FROM pending_jobs");
        recorded.max(from_pending).unwrap_or(0).max(0) as u64
    }

    /// Remember a queued download (replaces the row with the same id).
    pub fn pending_save(&self, p: &PendingJob) -> anyhow::Result<()> {
        let items = p
            .playlist_items
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let (album_id, album_name) = albums::columns(p.album.as_ref());
        self.conn().execute(
            "INSERT OR REPLACE INTO pending_jobs
                (id, seq, url, preset_id, playlist_items, output_dir, title, thumbnail, kind, created_at, needs_secret, clip_start, clip_end, album_id, album_name)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                p.id.to_string(),
                p.seq as i64,
                p.url,
                p.preset_id,
                items,
                p.output_dir,
                p.title,
                p.thumbnail,
                kind_str(p.kind),
                p.created_at,
                p.needs_secret as i64,
                p.clip.map(|c| c.start),
                p.clip.map(|c| c.end),
                album_id,
                album_name,
            ],
        )?;
        Ok(())
    }

    /// Forget a download (it finished, failed, was canceled or discarded).
    pub fn pending_delete(&self, id: &JobId) -> anyhow::Result<()> {
        self.conn()
            .execute("DELETE FROM pending_jobs WHERE id = ?1", [id.to_string()])?;
        Ok(())
    }

    /// Forgets unfinished downloads created before `cutoff` (nobody resumed them for weeks)
    /// and returns their ids, so the caller can delete their partial files too. Rows whose
    /// date can't be read are kept.
    pub fn pending_expire(
        &self,
        cutoff: chrono::DateTime<chrono::Utc>,
    ) -> anyhow::Result<Vec<JobId>> {
        let expired: Vec<JobId> = self
            .pending_list()?
            .into_iter()
            .filter(|p| {
                chrono::DateTime::parse_from_rfc3339(&p.created_at)
                    .is_ok_and(|t| t.with_timezone(&chrono::Utc) < cutoff)
            })
            .map(|p| p.id)
            .collect();
        for id in &expired {
            self.pending_delete(id)?;
        }
        Ok(expired)
    }

    /// Downloads left unfinished, oldest number first. A row whose id is not one of ymd's
    /// (a hand-edited one) can't be resumed and is left out.
    pub fn pending_list(&self) -> anyhow::Result<Vec<PendingJob>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, seq, url, preset_id, playlist_items, output_dir, title, thumbnail, kind, created_at, needs_secret, clip_start, clip_end, album_id, album_name
             FROM pending_jobs ORDER BY seq ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let id: String = r.get(0)?;
            let Ok(id) = JobId::try_parse(&id) else {
                return Ok(None);
            };
            let seq: i64 = r.get(1)?;
            let items: Option<String> = r.get(4)?;
            let kind: String = r.get(8)?;
            let needs: i64 = r.get(10)?;
            let clip_start: Option<f64> = r.get(11)?;
            let clip_end: Option<f64> = r.get(12)?;
            let album: Option<i64> = r.get(13)?;
            let album_name: Option<String> = r.get(14)?;
            Ok(Some(PendingJob {
                id,
                seq: u64::try_from(seq).unwrap_or(0),
                url: r.get(2)?,
                preset_id: r.get(3)?,
                // A corrupt list falls back to the whole playlist rather than losing the row.
                playlist_items: items.map(|s| serde_json::from_str(&s).unwrap_or_default()),
                output_dir: r.get(5)?,
                title: r.get(6)?,
                thumbnail: r.get(7)?,
                kind: parse_kind(&kind),
                created_at: r.get(9)?,
                needs_secret: needs != 0,
                // Half a range (a hand-edited row) means the whole video.
                clip: clip_start
                    .zip(clip_end)
                    .map(|(start, end)| Clip { start, end }),
                album: album
                    .map(AlbumChoice::Id)
                    .or(album_name.map(AlbumChoice::Name)),
            }))
        })?;
        Ok(rows
            .filter_map(Result::transpose)
            .collect::<Result<_, _>>()?)
    }

    /// Records a file `job` saved. A file has one entry: saving it again (a retry, the same
    /// link twice) replaces the old one, and is in the albums that it was in.
    pub fn record(&self, job: &Job, preset: &Preset, file: &SavedFile) -> anyhow::Result<()> {
        self.record_in(job, preset, file, None).map(drop)
    }

    /// The same, and in that same change its entry goes in `album` too, which is made if it is the
    /// first one. The answer is what the download goes on with, and its row has it already.
    pub fn record_in(
        &self,
        job: &Job,
        preset: &Preset,
        file: &SavedFile,
        album: Option<&AlbumChoice>,
    ) -> anyhow::Result<Placed> {
        let filepath = file.path.trim();
        if filepath.is_empty() {
            bail!("job {} saved a file without a path", job.id);
        }
        // In a playlist the job's link and thumbnail are the list's; each file has its own.
        let listed = job.playlist_count.is_some().then_some(file);
        let url = listed.and_then(|f| f.url.as_deref()).unwrap_or(&job.url);
        let thumbnail = listed
            .and_then(|f| f.thumbnail.as_deref())
            .or(job.thumbnail.as_deref());
        let title = [&file.title, &job.title]
            .into_iter()
            .filter_map(|t| t.as_deref().map(str::trim))
            .find(|t| !t.is_empty())
            .unwrap_or(url);
        let size = std::fs::metadata(filepath)
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .or(job.total_bytes);
        let completed_at = normalize_time(job.finished_at.as_deref());
        let kind = kind_str(job.kind);
        let haystack = haystack(title, url, filepath, Some(job.seq));

        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO downloads
                (url, title, filepath, kind, preset_name, size, thumbnail, completed_at, haystack, seq, preset_id, extractor, video_id, clip)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                url,
                title,
                filepath,
                kind,
                preset.name,
                size.map(|s| s as i64),
                thumbnail,
                completed_at,
                haystack,
                job.seq as i64,
                preset.id,
                file.site,
                file.video_id,
                job.clip.is_some(),
            ],
        )?;
        let id = tx.last_insert_rowid();
        albums::inherit(&tx, filepath, id)?;
        let placed = match album {
            Some(asked) => albums::place(&tx, &job.id, asked, id)?,
            None => Placed::Nowhere,
        };
        songs::replace_entries(&tx, filepath, id)?;
        tx.execute(
            "UPDATE last_number SET seq = MAX(seq, ?1)",
            [job.seq as i64],
        )?;
        tx.commit()?;
        Ok(placed)
    }

    /// Notes the files of the person, the first one as the newest of the catalog. One that is there,
    /// also as a download, stays as it is. Looking for them and noting them is one change, so a file
    /// that is added twice at once has one entry. All of them go in `album` in that same change, also
    /// those that were there, and it comes back if they did: without it, they are only in the catalog.
    /// May block (disk).
    pub fn add_own(
        &self,
        files: &[Own],
        album: Option<i64>,
    ) -> anyhow::Result<(Vec<Noted>, Option<i64>)> {
        let now = normalize_time(None);
        let mut conn = self.conn();
        // Nobody else writes between looking and noting.
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut there = {
            let mut stmt = tx.prepare("SELECT filepath, id FROM downloads ORDER BY id")?;
            let rows =
                stmt.query_map([], |r| Ok((same_path(&r.get::<_, String>(0)?), r.get(1)?)))?;
            rows.collect::<Result<HashMap<String, i64>, _>>()?
        };
        let mut noted = Vec::with_capacity(files.len());
        // At the same time, the last one that is noted is the first of the list.
        for file in files.iter().rev() {
            let path = same_path(&file.filepath);
            if let Some(id) = there.get(&path) {
                noted.push((*id, false));
                continue;
            }
            tx.execute(
                "INSERT INTO downloads
                    (url, title, filepath, kind, preset_name, size, completed_at, haystack)
                 VALUES ('', ?1, ?2, ?3, '', ?4, ?5, ?6)",
                params![
                    file.title,
                    file.filepath,
                    kind_str(file.kind),
                    i64::try_from(file.size)?,
                    now,
                    haystack(&file.title, "", &file.filepath, None),
                ],
            )?;
            let id = tx.last_insert_rowid();
            there.insert(path, id);
            noted.push((id, true));
        }
        let album = match album {
            Some(album) => {
                let ids: Vec<_> = noted.iter().map(|(id, _)| *id).collect();
                albums::put(&tx, album, &ids)?.then_some(album)
            }
            None => None,
        };
        let sql = format!("SELECT {ITEM_COLUMNS} FROM downloads WHERE id = ?1");
        let items = noted.into_iter().rev().map(|(id, is_new)| {
            let (mut item, transcript) = tx.query_row(&sql, [id], history_item)?;
            // They were just read.
            item.exists = true;
            Ok((item, transcript, is_new))
        });
        let mut items = items.collect::<rusqlite::Result<Vec<_>>>()?;
        albums::fill(&tx, items.iter_mut().map(|(item, ..)| item))?;
        tx.commit()?;
        drop(conn);
        let noted = items.into_iter().map(|(mut item, transcript, is_new)| {
            if is_new {
                return Noted::New(item);
            }
            item.transcript = is_there(&transcript);
            Noted::Already(item)
        });
        Ok((noted.collect(), album))
    }

    /// Search title/url/filepath (case-insensitive), filter by kind and album, newest first; fills
    /// `exists`.
    pub fn query(&self, q: &HistoryQuery) -> anyhow::Result<HistoryPage> {
        self.page(q, &mut Drives::default())
    }

    fn page(&self, q: &HistoryQuery, drives: &mut Drives) -> anyhow::Result<HistoryPage> {
        let limit = q.limit.clamp(LIMIT_MIN, LIMIT_MAX) as i64;
        let offset = q.offset as i64;
        let pattern = q
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", escape_like(&s.to_lowercase())));
        let kind = q.kind.map(kind_str);

        const FILTER: &str = "(?1 IS NULL OR haystack LIKE ?1 ESCAPE '\\')
                              AND (?2 IS NULL OR kind = ?2)";
        let of_album = "album_items JOIN downloads ON id = item_id WHERE album_id = ?3";
        let all = "downloads WHERE ?3 IS NULL";
        let from = q.album.map_or(all, |_| of_album);
        let conn = self.conn();
        let total: i64 = conn.query_row(
            &format!("SELECT COUNT(*) FROM {from} AND {FILTER}"),
            params![pattern, kind, q.album],
            |r| r.get(0),
        )?;
        // With many in the album, a page is found sooner from the newest entry on.
        let from = match q.album {
            Some(_) if total > MANY => {
                "downloads WHERE EXISTS
                    (SELECT 1 FROM album_items WHERE album_id = ?3 AND item_id = id)"
            }
            _ => from,
        };
        let mut stmt = conn.prepare(&format!(
            "SELECT {ITEM_COLUMNS} FROM {from} AND {FILTER}
             ORDER BY completed_at DESC, id DESC
             LIMIT ?4 OFFSET ?5"
        ))?;
        let rows = stmt.query_map(params![pattern, kind, q.album, limit, offset], history_item)?;
        let mut items = rows.collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        albums::fill(&conn, items.iter_mut().map(|(item, _)| item))?;
        drop(conn);
        for (it, transcript) in &mut items {
            let mut on = |file: &str| drives.connected(Path::new(file));
            it.exists = on(&it.filepath) && Path::new(&it.filepath).exists();
            it.transcript = transcript.as_deref().is_some_and(on) && is_there(transcript);
        }
        Ok(HistoryPage {
            items: items.into_iter().map(|(item, _)| item).collect(),
            total: total.max(0) as u64,
        })
    }

    /// The newest entry of each kind that holds each of these videos whole, with its file still
    /// on disk. Entries from before v5 have no id: they count when the video's id is in their
    /// link or file name, where ymd's default template puts it.
    pub fn owned(&self, videos: &[MediaRef]) -> anyhow::Result<Vec<OwnedItem>> {
        let wanted: HashMap<&str, &MediaRef> = videos.iter().map(|v| (v.id.as_str(), v)).collect();
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let found = {
            let conn = self.conn();
            let mut stmt = conn.prepare(&format!(
                "SELECT {ITEM_COLUMNS}, video_id FROM downloads
                 WHERE clip = 0 ORDER BY completed_at DESC, id DESC"
            ))?;
            let rows = stmt.query_map([], |r| {
                let (item, transcript) = history_item(r)?;
                let own_id: Option<String> = r.get(13)?;
                let video = match &own_id {
                    Some(id) => wanted
                        .get(id.as_str())
                        .copied()
                        .filter(|v| same_site(v.site.as_deref(), item.extractor.as_deref())),
                    None => mentioned(&item, &wanted),
                };
                Ok(video.map(|v| (v.id.as_str(), item, transcript)))
            })?;
            rows.filter_map(Result::transpose)
                .collect::<Result<Vec<_>, _>>()?
        };
        // Newest first: an older copy only counts when the newer one's file is gone.
        let mut drives = Drives::default();
        let mut seen = HashSet::new();
        let mut owned = Vec::new();
        for (video_id, mut item, transcript) in found {
            let key = (video_id, kind_str(item.kind));
            let file = Path::new(&item.filepath);
            if seen.contains(&key) || !drives.connected(file) || !file.exists() {
                continue;
            }
            seen.insert(key);
            item.exists = true;
            item.transcript = is_there(&transcript);
            owned.push(OwnedItem {
                video_id: video_id.to_string(),
                item,
            });
        }
        albums::fill(&self.conn(), owned.iter_mut().map(|o| &mut o.item))?;
        Ok(owned)
    }

    /// Path of the file a recorded download saved.
    pub fn file_of(&self, id: i64) -> anyhow::Result<Option<String>> {
        Ok(self
            .conn()
            .query_row("SELECT filepath FROM downloads WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?)
    }

    /// What the download with this number saved: the last one, if it was a playlist.
    pub fn saved_by(&self, seq: u64) -> anyhow::Result<Option<i64>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT id FROM downloads WHERE seq = ?1 ORDER BY id DESC LIMIT 1",
                [i64::try_from(seq)?],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// The newest download of the same video as `id`, whole and with its file still on disk, that
    /// was made with one of these two presets. Returns its number too.
    pub fn made_as(&self, id: i64, presets: [&str; 2]) -> anyhow::Result<Option<(i64, u64)>> {
        let found = {
            let conn = self.conn();
            let mut stmt = conn.prepare(
                "SELECT other.id, COALESCE(other.seq, 0), other.filepath FROM downloads AS other
                 JOIN downloads AS this ON this.id = ?1
                 WHERE other.video_id = this.video_id AND other.extractor IS this.extractor
                 AND other.clip = 0 AND other.preset_id IN (?2, ?3)
                 ORDER BY other.completed_at DESC, other.id DESC",
            )?;
            let row = |r: &Row| Ok((r.get(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?));
            let rows = stmt.query_map(params![id, presets[0], presets[1]], row)?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        let mut drives = Drives::default();
        let there = found.into_iter().find(|(_, _, file)| {
            let file = Path::new(file);
            drives.connected(file) && file.exists()
        });
        Ok(match there {
            Some((id, seq, _)) => Some((id, u64::try_from(seq)?)),
            None => None,
        })
    }

    /// Whether some recorded download is this file.
    pub fn has_file(&self, filepath: &str) -> anyhow::Result<bool> {
        Ok(self.conn().query_row(
            "SELECT EXISTS (SELECT 1 FROM downloads WHERE filepath = ?1)",
            [filepath],
            |r| r.get(0),
        )?)
    }

    /// Those of `files` that are the file of an entry. The disk says which are the same: a name can
    /// be written in capitals, and a folder can have two paths. May block (disk).
    pub fn entries_among<'f>(&self, files: &[&'f Path]) -> anyhow::Result<Vec<&'f Path>> {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        let entries = {
            let conn = self.conn();
            let mut stmt = conn.prepare("SELECT filepath FROM downloads")?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            rows.collect::<Result<Vec<String>, _>>()?
        };
        let is_entry = |file: &&&Path| entries.iter().any(|e| same_file(Path::new(e), file));
        Ok(files.iter().filter(is_entry).copied().collect())
    }

    /// The recorded download `id`, to transcribe it.
    pub fn recording(&self, id: i64) -> anyhow::Result<Option<Recording>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT id, url, title, filepath, kind, video_id, clip, preset_id FROM downloads
                 WHERE id = ?1",
                [id],
                |r| {
                    let kind: String = r.get(4)?;
                    Ok(Recording {
                        id: r.get(0)?,
                        url: link(r, 1)?,
                        title: r.get(2)?,
                        filepath: r.get(3)?,
                        kind: parse_kind(&kind),
                        video_id: r.get(5)?,
                        clip: r.get(6)?,
                        preset_id: r.get(7)?,
                    })
                },
            )
            .optional()?)
    }

    /// Path of the text of a recorded download's transcript: the original, not a translation.
    pub fn transcript_of(&self, id: i64) -> anyhow::Result<Option<String>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT transcript FROM downloads WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .flatten())
    }

    /// Notes where the original text of a recorded download is.
    pub fn set_transcript(&self, id: i64, text: &Path) -> anyhow::Result<()> {
        self.conn().execute(
            "UPDATE downloads SET transcript = ?2 WHERE id = ?1",
            params![id, text.to_string_lossy()],
        )?;
        Ok(())
    }

    pub fn delete(&self, id: i64) -> anyhow::Result<()> {
        self.conn()
            .execute("DELETE FROM downloads WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn clear(&self) -> anyhow::Result<()> {
        self.conn().execute("DELETE FROM downloads", [])?;
        Ok(())
    }

    /// How many recorded downloads [`clear_missing`](Self::clear_missing) would forget.
    pub fn missing(&self) -> anyhow::Result<u64> {
        Ok(self.missing_ids()?.len() as u64)
    }

    /// Forgets the downloads whose file was moved or deleted. Looks at the disk again, so a
    /// file that came back since the last count is kept.
    pub fn clear_missing(&self) -> anyhow::Result<()> {
        let ids = self.missing_ids()?;
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for id in ids {
            tx.execute("DELETE FROM downloads WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Downloads whose file is gone for sure. One on a drive that is not connected, or that
    /// can't be checked, is left out: the file may still be there.
    fn missing_ids(&self) -> anyhow::Result<Vec<i64>> {
        let files = {
            let conn = self.conn();
            let mut stmt = conn.prepare("SELECT id, filepath FROM downloads")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<Result<Vec<(i64, String)>, _>>()?
        };
        let mut drives = Drives::default();
        Ok(files
            .iter()
            .filter_map(|(id, file)| {
                let file = Path::new(file);
                let gone = drives.connected(file) && matches!(file.try_exists(), Ok(false));
                gone.then_some(*id)
            })
            .collect())
    }
}

fn is_there(file: &Option<String>) -> bool {
    file.as_deref().is_some_and(|f| Path::new(f).is_file())
}

/// The link in a column. A file of the person has none, which is kept as an empty one: no download
/// gets in without its link.
fn link(r: &Row, column: usize) -> rusqlite::Result<Option<String>> {
    let link: String = r.get(column)?;
    Ok((!link.is_empty()).then_some(link))
}

/// The item and the path of its transcript. Its albums are for the caller to fill in, and whether
/// the files are there, once it has let go of the database.
fn history_item(r: &Row) -> rusqlite::Result<(HistoryItem, Option<String>)> {
    let kind: String = r.get(4)?;
    let size: Option<i64> = r.get(6)?;
    let seq: Option<i64> = r.get(10)?;
    let item = HistoryItem {
        id: r.get(0)?,
        seq: seq.and_then(|s| u64::try_from(s).ok()),
        preset_id: r.get(11)?,
        url: link(r, 1)?,
        title: r.get(2)?,
        filepath: r.get(3)?,
        kind: parse_kind(&kind),
        preset_name: r.get(5)?,
        size: size.and_then(|s| u64::try_from(s).ok()),
        thumbnail: r.get(7)?,
        extractor: r.get(8)?,
        completed_at: r.get(9)?,
        exists: false,
        transcript: false,
        albums: Vec::new(),
    };
    Ok((item, r.get(12)?))
}

/// What two ways of writing the path of a file have in common. Two paths to it, as with a link, are
/// not the same.
fn same_path(path: &str) -> String {
    let path: PathBuf = Path::new(path).components().collect();
    let path = path.to_string_lossy();
    if cfg!(windows) {
        path.to_lowercase()
    } else {
        path.into_owned()
    }
}

/// Whether both paths lead to the same file. Only the ones with the same name are looked for in the
/// disk: that of another entry can be off, and takes seconds to say so.
fn same_file(a: &Path, b: &Path) -> bool {
    let name = |path: &Path| Some(path.file_name()?.to_string_lossy().to_lowercase());
    let real = |path: &Path| path.canonicalize().ok();
    a == b || (name(a) == name(b) && real(a).zip(real(b)).is_some_and(|(a, b)| a == b))
}

/// Ids repeat between sites, so both must agree when both are known.
fn same_site(a: Option<&str>, b: Option<&str>) -> bool {
    a.zip(b).is_none_or(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// The wanted video whose id appears whole in the item's link or file name. Short ids are left
/// out: they could be any word or number of a title. A file without a link is no download, whatever
/// its name says.
fn mentioned<'v>(item: &HistoryItem, wanted: &HashMap<&str, &'v MediaRef>) -> Option<&'v MediaRef> {
    const MIN_ID: usize = 8;
    let url = item.url.as_deref()?;
    let name = Path::new(&item.filepath).file_name()?.to_str()?;
    [url, name]
        .into_iter()
        .flat_map(|text| text.split(|c: char| !(c.is_ascii_alphanumeric() || "-_".contains(c))))
        .filter(|word| word.len() >= MIN_ID)
        .find_map(|word| wanted.get(word).copied())
}

/// Which drives are connected, asking each one once: a network one that is off takes seconds to
/// answer.
#[derive(Default)]
struct Drives(HashMap<PathBuf, bool>);

impl Drives {
    fn connected(&mut self, file: &Path) -> bool {
        let drive = drive_of(file);
        if let Some(known) = self.0.get(drive) {
            return *known;
        }
        let there = is_on(drive.try_exists());
        self.0.insert(drive.to_path_buf(), there);
        there
    }
}

/// What a drive answers when asked whether it is there. One that refuses is: in a company, the
/// root of a shared one is often closed, and only some of its folders can be read.
fn is_on(answer: std::io::Result<bool>) -> bool {
    answer.unwrap_or_else(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
}

/// The folder that is only there while the drive holding `path` is connected: `D:\` or
/// `\\server\share\` on Windows, the mount folder of a removable drive on macOS and Linux.
fn drive_of(path: &Path) -> &Path {
    // Where they are mounted, and how many folders below it name the drive.
    const MOUNTS: [(&str, usize); 4] = [
        ("/Volumes", 1),
        ("/run/media", 2),
        ("/media", 2),
        ("/mnt", 1),
    ];
    MOUNTS
        .iter()
        .find_map(|(base, names)| {
            let below = path.strip_prefix(base).ok()?.components().count();
            path.ancestors().nth(below.saturating_sub(*names))
        })
        .or_else(|| path.ancestors().last())
        .unwrap_or(path)
}

fn migrate(conn: &mut Connection) -> anyhow::Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if current > SCHEMA_VERSION {
        return Err(Newer(current).into());
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current.max(0) as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)
            .with_context(|| format!("history migration v{}", i + 1))?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

fn kind_str(k: MediaKind) -> &'static str {
    match k {
        MediaKind::Video => "video",
        MediaKind::Audio => "audio",
    }
}

fn parse_kind(s: &str) -> MediaKind {
    match s {
        "audio" => MediaKind::Audio,
        _ => MediaKind::Video,
    }
}

fn haystack(title: &str, url: &str, filepath: &str, seq: Option<u64>) -> String {
    // The accession number is searchable bare ("42") and zero-padded ("000042").
    let number = seq.map_or_else(String::new, |seq| format!("{seq} {seq:06}"));
    format!("{title}\n{url}\n{filepath}\n{number}").to_lowercase()
}

/// Escapes `\`, `%` and `_` for `LIKE ... ESCAPE '\'`.
fn escape_like(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// RFC3339 in UTC with millisecond precision so lexicographic order == chronological order.
fn normalize_time(t: Option<&str>) -> String {
    let dt = t
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map(|d| d.with_timezone(&chrono::Utc))
        .unwrap_or_else(chrono::Utc::now);
    dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wal_size_is_capped() {
        let dir = tempfile::tempdir().unwrap();
        let h = History::open(&dir.path().join("h.sqlite3")).unwrap();
        let limit: i64 = h
            .conn()
            .query_row("PRAGMA journal_size_limit", [], |r| r.get(0))
            .unwrap();
        assert_eq!(limit, JOURNAL_SIZE_LIMIT);
    }

    #[test]
    fn drive_of_removable_mounts_and_the_root() {
        for (path, drive) in [
            ("/Volumes/USB/videos/a.mp4", "/Volumes/USB"),
            ("/run/media/me/USB/a.mp4", "/run/media/me/USB"),
            ("/media/me/USB/videos/a.mp4", "/media/me/USB"),
            ("/mnt/nas/a.mp4", "/mnt/nas"),
            ("/home/me/Videos/a.mp4", "/"),
        ] {
            assert_eq!(drive_of(Path::new(path)), Path::new(drive), "{path}");
        }
    }

    #[test]
    fn each_drive_is_asked_once() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.mp4");
        let mut drives = Drives::default();
        assert!(drives.connected(&file));
        // A known answer is not asked again.
        drives.0.values_mut().for_each(|there| *there = false);
        assert!(!drives.connected(&dir.path().join("b.mp4")));
        assert_eq!(drives.0.len(), 1);
    }

    #[test]
    fn it_finds_what_a_download_saved() {
        let h = History::open_in_memory().unwrap();
        for (name, seq) in [("a", 1), ("b", 2), ("c", 2)] {
            let row = "INSERT INTO downloads
                (url, title, filepath, kind, preset_name, completed_at, seq)
                VALUES ('', ?1, ?1, 'video', '', '', ?2)";
            h.conn().execute(row, (name, seq)).unwrap();
        }
        assert_eq!(h.saved_by(1).unwrap(), Some(1));
        assert_eq!(h.saved_by(2).unwrap(), Some(3));
        assert_eq!(h.saved_by(3).unwrap(), None);
        assert!(h.saved_by(u64::MAX).is_err());
    }

    #[test]
    fn a_file_without_a_number_is_not_found_by_one() {
        let own = haystack("Mi Canción", "", "C:/a.wav", None);
        assert_eq!(own, "mi canción\n\nc:/a.wav\n");
        assert!(haystack("", "", "", Some(42)).ends_with("42 000042"));
    }

    #[test]
    fn a_page_asks_each_drive_once() {
        let dir = tempfile::tempdir().unwrap();
        let h = History::open_in_memory().unwrap();
        for name in ["a", "b", "c"] {
            let [file, text] = ["mp4", "txt"].map(|ext| dir.path().join(name).with_extension(ext));
            std::fs::write(&file, "x").unwrap();
            std::fs::write(&text, "x").unwrap();
            let row = "INSERT INTO downloads
                (url, title, filepath, transcript, kind, preset_name, completed_at)
                VALUES ('', ?1, ?2, ?3, 'video', '', '')";
            let paths = [&file, &text].map(|path| path.to_str().unwrap());
            h.conn().execute(row, [name, paths[0], paths[1]]).unwrap();
        }
        let all = HistoryQuery {
            search: None,
            kind: None,
            album: None,
            limit: 10,
            offset: 0,
        };
        let mut drives = Drives::default();
        let page = h.page(&all, &mut drives).unwrap();
        assert_eq!(page.items.len(), 3);
        assert!(page.items.iter().all(|i| i.exists && i.transcript));
        assert_eq!(drives.0.len(), 1);

        // Nobody looks for a file in a drive that is off.
        drives.0.values_mut().for_each(|there| *there = false);
        let page = h.page(&all, &mut drives).unwrap();
        assert!(page.items.iter().all(|i| !i.exists && !i.transcript));
    }

    #[test]
    fn a_drive_that_refuses_is_connected() {
        use std::io::ErrorKind::{NotFound, PermissionDenied, TimedOut};
        assert!(is_on(Ok(true)) && is_on(Err(PermissionDenied.into())));
        assert!(!is_on(Ok(false)) && !is_on(Err(NotFound.into())) && !is_on(Err(TimedOut.into())));
    }

    #[cfg(windows)]
    #[test]
    fn drive_of_windows_letters_and_shares() {
        for (path, drive) in [
            (r"D:\Videos\a.mp4", r"D:\"),
            (r"\\nas\media\Videos\a.mp4", r"\\nas\media\"),
        ] {
            assert_eq!(drive_of(Path::new(path)), Path::new(drive), "{path}");
        }
    }

    #[test]
    fn escape_like_escapes_wildcards() {
        assert_eq!(escape_like(r"50%_off\x"), r"50\%\_off\\x");
    }

    #[test]
    fn normalize_time_converts_to_utc() {
        assert_eq!(
            normalize_time(Some("2024-05-01T10:00:00-06:00")),
            "2024-05-01T16:00:00.000Z"
        );
        assert!(normalize_time(Some("garbage")).ends_with('Z'));
    }
}
