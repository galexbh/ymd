//! Download history in SQLite. Owner: D.
//!
//! Schema is versioned with `PRAGMA user_version` (see [`MIGRATIONS`]). Search is
//! case-insensitive for all of Unicode: a lowercased `haystack` column (title + url +
//! filepath) is written on insert and matched with `LIKE ... ESCAPE '\'` against the
//! lowercased, escaped query, so `%` and `_` in user input are literal.

use crate::model::{
    Clip, HistoryItem, HistoryPage, HistoryQuery, Job, JobId, MediaKind, PendingJob, Preset,
};
use anyhow::{bail, Context};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

pub const LIMIT_MIN: u32 = 1;
pub const LIMIT_MAX: u32 = 500;
/// Largest size (bytes) the WAL file is truncated back to after a checkpoint.
pub const JOURNAL_SIZE_LIMIT: i64 = 4 * 1024 * 1024;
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
];

pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

pub struct History {
    conn: Mutex<Connection>,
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
        Self::init(conn)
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

    /// Highest id ever recorded (0 when empty). Used to keep job accession numbers
    /// increasing across sessions. `AUTOINCREMENT` means ids never go back down, even
    /// after deletes or `clear`.
    pub fn max_seq_hint(&self) -> u64 {
        let conn = self.conn();
        let from_seq: Option<i64> = conn
            .query_row(
                "SELECT seq FROM sqlite_sequence WHERE name = 'downloads'",
                [],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        let from_max: Option<i64> = conn
            .query_row("SELECT MAX(id) FROM downloads", [], |r| r.get(0))
            .ok()
            .flatten();
        let from_job_seq: Option<i64> = conn
            .query_row("SELECT MAX(seq) FROM downloads", [], |r| r.get(0))
            .ok()
            .flatten();
        // Unfinished downloads keep their number: the next one must come after them too.
        let from_pending: Option<i64> = conn
            .query_row("SELECT MAX(seq) FROM pending_jobs", [], |r| r.get(0))
            .ok()
            .flatten();
        from_seq
            .max(from_max)
            .max(from_job_seq)
            .max(from_pending)
            .unwrap_or(0)
            .max(0) as u64
    }

    /// Remember a queued download (replaces the row with the same id).
    pub fn pending_save(&self, p: &PendingJob) -> anyhow::Result<()> {
        let items = p
            .playlist_items
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        self.conn().execute(
            "INSERT OR REPLACE INTO pending_jobs
                (id, seq, url, preset_id, playlist_items, output_dir, title, thumbnail, kind, created_at, needs_secret, clip_start, clip_end)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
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
            "SELECT id, seq, url, preset_id, playlist_items, output_dir, title, thumbnail, kind, created_at, needs_secret, clip_start, clip_end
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
            }))
        })?;
        Ok(rows
            .filter_map(Result::transpose)
            .collect::<Result<_, _>>()?)
    }

    /// Record a completed job (needs `filepath`).
    pub fn record(&self, job: &Job, preset: &Preset) -> anyhow::Result<()> {
        let filepath = match job.filepath.as_deref().map(str::trim) {
            Some(p) if !p.is_empty() => p,
            _ => bail!("job {} has no filepath; cannot record history", job.id),
        };
        let title = job
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or(&job.url);
        let size = std::fs::metadata(filepath)
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .or(job.total_bytes);
        let completed_at = normalize_time(job.finished_at.as_deref());
        let kind = kind_str(job.kind);
        let haystack = haystack(title, &job.url, filepath, job.seq);

        let conn = self.conn();
        conn.execute(
            "INSERT INTO downloads
                (url, title, filepath, kind, preset_name, size, thumbnail, completed_at, haystack, seq, preset_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                job.url,
                title,
                filepath,
                kind,
                preset.name,
                size.map(|s| s as i64),
                job.thumbnail,
                completed_at,
                haystack,
                job.seq as i64,
                preset.id,
            ],
        )?;
        Ok(())
    }

    /// Search title/url/filepath (case-insensitive), filter by kind, newest first; fills `exists`.
    pub fn query(&self, q: &HistoryQuery) -> anyhow::Result<HistoryPage> {
        let limit = q.limit.clamp(LIMIT_MIN, LIMIT_MAX) as i64;
        let offset = q.offset as i64;
        let pattern = q
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", escape_like(&s.to_lowercase())));
        let kind = q.kind.map(kind_str);

        const WHERE: &str = "WHERE (?1 IS NULL OR haystack LIKE ?1 ESCAPE '\\')
                               AND (?2 IS NULL OR kind = ?2)";
        let conn = self.conn();
        let total: i64 = conn.query_row(
            &format!("SELECT COUNT(*) FROM downloads {WHERE}"),
            params![pattern, kind],
            |r| r.get(0),
        )?;
        let mut stmt = conn.prepare(&format!(
            "SELECT id, url, title, filepath, kind, preset_name, size, thumbnail, extractor, completed_at, seq, preset_id
             FROM downloads {WHERE}
             ORDER BY completed_at DESC, id DESC
             LIMIT ?3 OFFSET ?4"
        ))?;
        let rows = stmt.query_map(params![pattern, kind, limit, offset], |r| {
            let kind: String = r.get(4)?;
            let size: Option<i64> = r.get(6)?;
            let seq: Option<i64> = r.get(10)?;
            Ok(HistoryItem {
                id: r.get(0)?,
                seq: seq.and_then(|s| u64::try_from(s).ok()),
                preset_id: r.get(11)?,
                url: r.get(1)?,
                title: r.get(2)?,
                filepath: r.get(3)?,
                kind: parse_kind(&kind),
                preset_name: r.get(5)?,
                size: size.and_then(|s| u64::try_from(s).ok()),
                thumbnail: r.get(7)?,
                extractor: r.get(8)?,
                completed_at: r.get(9)?,
                exists: false,
            })
        })?;
        let mut items = rows.collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        drop(conn);
        for it in &mut items {
            it.exists = Path::new(&it.filepath).exists();
        }
        Ok(HistoryPage {
            items,
            total: total.max(0) as u64,
        })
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
        // Each drive is checked once: a network one that is off takes seconds to answer.
        let mut connected = std::collections::HashMap::new();
        Ok(files
            .iter()
            .filter_map(|(id, file)| {
                let file = Path::new(file);
                let drive = drive_of(file);
                let gone = *connected.entry(drive).or_insert_with(|| drive.exists())
                    && matches!(file.try_exists(), Ok(false));
                gone.then_some(*id)
            })
            .collect())
    }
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
        bail!("history database schema v{current} is newer than this app (v{SCHEMA_VERSION})");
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

fn haystack(title: &str, url: &str, filepath: &str, seq: u64) -> String {
    // The accession number is searchable bare ("42") and zero-padded ("000042").
    format!("{title}\n{url}\n{filepath}\n{seq} {seq:06}").to_lowercase()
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
