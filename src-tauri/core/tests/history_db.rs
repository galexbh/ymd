//! History: record/query/delete/clear, search escaping, exists flag, migrations.

use pretty_assertions::assert_eq;
use std::path::Path;
use ymd_core::history::albums::AlbumName;
use ymd_core::history::songs::{Lyrics, Song};
use ymd_core::history::{History, Newer, Noted, Own, SCHEMA_VERSION};
use ymd_core::model::*;
use ymd_core::settings::builtin_presets;
use ymd_core::ytdlp::progress::SavedFile;

#[path = "support/own.rs"]
mod own;
use own::own;

fn job(n: u64, title: Option<&str>, filepath: Option<&str>, kind: MediaKind) -> Job {
    Job {
        id: JobId::from_u128(n.into()),
        seq: n,
        url: format!("https://example.com/watch?v={n}"),
        title: title.map(Into::into),
        thumbnail: Some(format!("https://img.example.com/{n}.jpg")),
        preset_id: "best".into(),
        kind,
        stage: JobStage::Done,
        progress: 1.0,
        downloaded_bytes: Some(1000 + n),
        total_bytes: Some(1000 + n),
        speed: None,
        eta: None,
        output_dir: "/out".into(),
        filepath: filepath.map(Into::into),
        error: None,
        playlist_index: None,
        playlist_count: None,
        created_at: "2024-01-01T00:00:00Z".into(),
        // Distinct, increasing completion times.
        finished_at: Some(format!("2024-01-01T00:{:02}:00Z", n % 60)),
        clip: None,
        not_filed: false,
        no_album: false,
    }
}

fn q(search: Option<&str>, kind: Option<MediaKind>, limit: u32, offset: u32) -> HistoryQuery {
    HistoryQuery {
        search: search.map(Into::into),
        kind,
        album: None,
        limit,
        offset,
    }
}

fn titles(p: &HistoryPage) -> Vec<&str> {
    p.items.iter().map(|i| i.title.as_str()).collect()
}

fn preset() -> Preset {
    builtin_presets().remove(0)
}

/// Records the file the job points at, with nothing else known about it.
fn record(h: &History, job: &Job, preset: &Preset) -> anyhow::Result<()> {
    let file = SavedFile {
        path: job.filepath.clone().unwrap_or_default(),
        ..SavedFile::default()
    };
    h.record(job, preset, &file)
}

fn seeded() -> History {
    let h = History::open_in_memory().unwrap();
    let p = preset();
    let rows = [
        ("Plain video", "/out/plain.mp4", MediaKind::Video),
        ("50% off sale", "/out/sale.mp4", MediaKind::Video),
        ("snake_case talk", "/out/snake.mp4", MediaKind::Video),
        ("Canción ÁRBOL", "/out/cancion.mp3", MediaKind::Audio),
        ("Back\\slash", "/out/back.mp3", MediaKind::Audio),
        ("5000 off", "/out/5000.mp4", MediaKind::Video),
        ("snakeXcase", "/out/snakex.mp4", MediaKind::Video),
    ];
    for (i, (t, f, k)) in rows.iter().enumerate() {
        record(&h, &job(i as u64 + 1, Some(t), Some(f), *k), &p).unwrap();
    }
    h
}

#[test]
fn record_returns_item_and_query_lists_newest_first() {
    let h = seeded();
    let page = h.query(&q(None, None, 50, 0)).unwrap();
    assert_eq!(page.total, 7);
    assert_eq!(
        titles(&page),
        [
            "snakeXcase",
            "5000 off",
            "Back\\slash",
            "Canción ÁRBOL",
            "snake_case talk",
            "50% off sale",
            "Plain video"
        ]
    );
    let it = &page.items[6];
    assert_eq!(it.url.as_deref(), Some("https://example.com/watch?v=1"));
    assert_eq!(it.preset_name, "Mejor calidad");
    assert_eq!(it.kind, MediaKind::Video);
    assert_eq!(
        it.thumbnail.as_deref(),
        Some("https://img.example.com/1.jpg")
    );
    assert_eq!(it.completed_at, "2024-01-01T00:01:00.000Z");
    assert_eq!(it.size, Some(1001), "missing file -> job.total_bytes");
}

#[test]
fn search_percent_and_underscore_are_literal() {
    let h = seeded();
    assert_eq!(
        titles(&h.query(&q(Some("50%"), None, 50, 0)).unwrap()),
        ["50% off sale"]
    );
    assert_eq!(
        titles(&h.query(&q(Some("snake_case"), None, 50, 0)).unwrap()),
        ["snake_case talk"]
    );
    assert_eq!(
        titles(&h.query(&q(Some("\\"), None, 50, 0)).unwrap()),
        ["Back\\slash"]
    );
    assert_eq!(h.query(&q(Some("%"), None, 50, 0)).unwrap().total, 1);
    assert_eq!(h.query(&q(Some("_"), None, 50, 0)).unwrap().total, 1);
}

#[test]
fn search_is_case_insensitive_including_unicode() {
    let h = seeded();
    for needle in ["canción", "CANCIÓN", "árbol", "ÁRBOL", "PLAIN"] {
        assert_eq!(
            h.query(&q(Some(needle), None, 50, 0)).unwrap().total,
            1,
            "{needle}"
        );
    }
}

#[test]
fn search_matches_url_and_filepath() {
    let h = seeded();
    assert_eq!(
        titles(&h.query(&q(Some("watch?v=3"), None, 50, 0)).unwrap()),
        ["snake_case talk"]
    );
    assert_eq!(
        titles(&h.query(&q(Some("/OUT/CANCION"), None, 50, 0)).unwrap()),
        ["Canción ÁRBOL"]
    );
    // Blank search = no filter.
    assert_eq!(h.query(&q(Some("   "), None, 50, 0)).unwrap().total, 7);
}

#[test]
fn kind_filter_and_combined_search() {
    let h = seeded();
    let audio = h.query(&q(None, Some(MediaKind::Audio), 50, 0)).unwrap();
    assert_eq!(audio.total, 2);
    assert!(audio.items.iter().all(|i| i.kind == MediaKind::Audio));
    assert_eq!(
        h.query(&q(None, Some(MediaKind::Video), 50, 0))
            .unwrap()
            .total,
        5
    );
    assert_eq!(
        h.query(&q(Some("off"), Some(MediaKind::Audio), 50, 0))
            .unwrap()
            .total,
        0
    );
}

#[test]
fn pagination_and_total() {
    let h = seeded();
    let p1 = h.query(&q(None, None, 3, 0)).unwrap();
    let p2 = h.query(&q(None, None, 3, 3)).unwrap();
    let p3 = h.query(&q(None, None, 3, 6)).unwrap();
    let p4 = h.query(&q(None, None, 3, 9)).unwrap();
    assert_eq!(
        (
            p1.items.len(),
            p2.items.len(),
            p3.items.len(),
            p4.items.len()
        ),
        (3, 3, 1, 0)
    );
    assert!([&p1, &p2, &p3, &p4].iter().all(|p| p.total == 7));
    let mut all: Vec<i64> = [p1, p2, p3]
        .iter()
        .flat_map(|p| p.items.iter().map(|i| i.id))
        .collect();
    all.dedup();
    assert_eq!(all.len(), 7);
}

#[test]
fn limit_is_clamped() {
    let h = seeded();
    assert_eq!(h.query(&q(None, None, 0, 0)).unwrap().items.len(), 1);
    let big = History::open_in_memory().unwrap();
    for i in 0..510 {
        record(
            &big,
            &job(
                i,
                Some("x"),
                Some(&format!("/nope/{i}.mp4")),
                MediaKind::Video,
            ),
            &preset(),
        )
        .unwrap();
    }
    let page = big.query(&q(None, None, 10_000, 0)).unwrap();
    assert_eq!(page.items.len(), 500);
    assert_eq!(page.total, 510);
}

#[test]
fn exists_flag_and_size_from_filesystem() {
    let dir = tempfile::tempdir().unwrap();
    let present = dir.path().join("present.mp4");
    std::fs::write(&present, vec![0u8; 4321]).unwrap();
    let gone = dir.path().join("gone.mp4");

    let h = History::open_in_memory().unwrap();
    for (n, title, path) in [(1, "present", &present), (2, "gone", &gone)] {
        let path = path.to_str().unwrap();
        record(
            &h,
            &job(n, Some(title), Some(path), MediaKind::Video),
            &preset(),
        )
        .unwrap();
    }

    let page = h.query(&q(None, None, 10, 0)).unwrap();
    let by_title = |t: &str| page.items.iter().find(|i| i.title == t).unwrap();
    assert!(by_title("present").exists);
    assert_eq!(by_title("present").size, Some(4321));
    assert!(!by_title("gone").exists);
    assert_eq!(by_title("gone").size, Some(1002), "the job's own count");

    // Deleting the file flips the flag on the next query.
    std::fs::remove_file(&present).unwrap();
    let page = h.query(&q(None, None, 10, 0)).unwrap();
    assert!(page.items.iter().all(|i| !i.exists));
}

#[test]
fn record_without_filepath_errors() {
    let h = History::open_in_memory().unwrap();
    assert!(record(&h, &job(1, Some("t"), None, MediaKind::Video), &preset()).is_err());
    assert!(record(
        &h,
        &job(2, Some("t"), Some("  "), MediaKind::Video),
        &preset()
    )
    .is_err());
    assert_eq!(h.query(&q(None, None, 10, 0)).unwrap().total, 0);
}

#[test]
fn title_falls_back_to_url() {
    let h = History::open_in_memory().unwrap();
    for (n, title) in [(1, None), (2, Some("  "))] {
        record(
            &h,
            &job(n, title, Some("/x/a.mp4"), MediaKind::Video),
            &preset(),
        )
        .unwrap();
        let newest = &h.query(&q(None, None, 1, 0)).unwrap().items[0];
        assert_eq!(newest.title, format!("https://example.com/watch?v={n}"));
    }
}

#[test]
fn missing_finished_at_uses_now() {
    let h = History::open_in_memory().unwrap();
    let mut j = job(1, Some("t"), Some("/x/a.mp4"), MediaKind::Video);
    j.finished_at = None;
    record(&h, &j, &preset()).unwrap();
    let it = &h.query(&q(None, None, 1, 0)).unwrap().items[0];
    assert!(chrono::DateTime::parse_from_rfc3339(&it.completed_at).is_ok());
    assert!(it.completed_at.as_str() > "2024-01-01");
}

/// What «Abrir» opens: looked up by id, never given by the UI.
#[test]
fn file_of_a_recorded_download() {
    let h = seeded();
    let page = h.query(&q(Some("plain"), None, 1, 0)).unwrap();
    let id = page.items[0].id;
    assert_eq!(h.file_of(id).unwrap().as_deref(), Some("/out/plain.mp4"));
    assert_eq!(h.file_of(-1).unwrap(), None);
    h.delete(id).unwrap();
    assert_eq!(h.file_of(id).unwrap(), None);
}

#[test]
fn delete_and_clear() {
    let h = seeded();
    let first = h.query(&q(None, None, 1, 0)).unwrap().items[0].id;
    h.delete(first).unwrap();
    h.delete(999_999).unwrap(); // unknown id is a no-op
    let page = h.query(&q(None, None, 50, 0)).unwrap();
    assert_eq!(page.total, 6);
    assert!(page.items.iter().all(|i| i.id != first));
    h.clear().unwrap();
    assert_eq!(h.query(&q(None, None, 50, 0)).unwrap().total, 0);
}

#[test]
fn clear_missing_forgets_only_the_files_that_are_gone() {
    let dir = tempfile::tempdir().unwrap();
    let kept = dir.path().join("kept.mp4");
    let gone = dir.path().join("gone.mp4");
    let back = dir.path().join("back.mp4");
    std::fs::write(&kept, b"x").unwrap();

    let h = History::open_in_memory().unwrap();
    let files = [
        ("kept", kept.to_str().unwrap()),
        ("gone", gone.to_str().unwrap()),
        ("back", back.to_str().unwrap()),
        // A drive that is not connected: its files may still be there.
        ("unplugged", "/Volumes/ymd-test-unplugged/a.mp4"),
    ];
    for (n, (title, path)) in (1..).zip(files) {
        record(
            &h,
            &job(n, Some(title), Some(path), MediaKind::Video),
            &preset(),
        )
        .unwrap();
    }
    assert_eq!(h.missing().unwrap(), 2);

    // It comes back between the count and the clean-up.
    std::fs::write(&back, b"x").unwrap();
    h.clear_missing().unwrap();
    let page = h.query(&q(None, None, 50, 0)).unwrap();
    assert_eq!(titles(&page), ["unplugged", "back", "kept"]);
    assert_eq!(h.missing().unwrap(), 0);
    assert_eq!(h.max_seq_hint(), 4, "numbers are not reused");
}

#[test]
fn max_seq_hint_never_decreases() {
    let h = History::open_in_memory().unwrap();
    assert_eq!(h.max_seq_hint(), 0);
    for i in 1..=3 {
        record(
            &h,
            &job(i, Some("t"), Some("/x/a.mp4"), MediaKind::Video),
            &preset(),
        )
        .unwrap();
    }
    assert_eq!(h.max_seq_hint(), 3);
    h.clear().unwrap();
    assert_eq!(h.max_seq_hint(), 3);
}

#[test]
fn open_creates_dirs_persists_and_uses_wal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a/b/history.sqlite3");
    {
        let h = History::open(&path).unwrap();
        record(
            &h,
            &job(1, Some("persisted"), Some("/x/a.mp4"), MediaKind::Audio),
            &preset(),
        )
        .unwrap();
        assert_eq!(h.schema_version().unwrap(), SCHEMA_VERSION);
    }
    let conn = rusqlite::Connection::open(&path).unwrap();
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode.to_lowercase(), "wal");
    drop(conn);

    let h = History::open(&path).unwrap();
    assert_eq!(
        titles(&h.query(&q(None, None, 10, 0)).unwrap()),
        ["persisted"]
    );
    assert_eq!(h.max_seq_hint(), 1);
}

#[test]
fn migrates_existing_v0_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    {
        // A v0 database: valid SQLite file, user_version 0, no tables.
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE unrelated(x); DROP TABLE unrelated;")
            .unwrap();
        let v: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, 0);
    }
    assert!(Path::new(&path).exists());
    let h = History::open(&path).unwrap();
    assert_eq!(h.schema_version().unwrap(), SCHEMA_VERSION);
    record(
        &h,
        &job(
            1,
            Some("after migration"),
            Some("/x/a.mp4"),
            MediaKind::Video,
        ),
        &preset(),
    )
    .unwrap();
    assert_eq!(
        h.query(&q(Some("migration"), None, 10, 0)).unwrap().total,
        1
    );
    drop(h);
    // Re-open is a no-op migration.
    let h = History::open(&path).unwrap();
    assert_eq!(h.query(&q(None, None, 10, 0)).unwrap().total, 1);
}

#[test]
fn refuses_newer_schema() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
    }
    assert!(History::open(&path).is_err());
}

#[test]
fn concurrent_records_from_threads() {
    let h = std::sync::Arc::new(History::open_in_memory().unwrap());
    let handles: Vec<_> = (0..8)
        .map(|t| {
            let h = h.clone();
            std::thread::spawn(move || {
                for i in 0..10 {
                    record(
                        &h,
                        &job(
                            t * 100 + i,
                            Some("t"),
                            Some(&format!("/x/{t}-{i}.mp4")),
                            MediaKind::Video,
                        ),
                        &preset(),
                    )
                    .unwrap();
                }
            })
        })
        .collect();
    for th in handles {
        th.join().unwrap();
    }
    assert_eq!(h.query(&q(None, None, 500, 0)).unwrap().total, 80);
}

#[test]
fn v2_keeps_accession_number_and_preset_id() {
    let h = History::open_in_memory().unwrap();
    let mut j = job(42, Some("Numbered"), Some("/out/n.mp4"), MediaKind::Video);
    j.seq = 4242;
    record(&h, &j, &preset()).unwrap();
    for needle in ["4242", "004242"] {
        let page = h.query(&q(Some(needle), None, 10, 0)).unwrap();
        assert_eq!(page.items.len(), 1, "search by {needle}");
        assert_eq!(page.items[0].seq, Some(4242));
        assert_eq!(page.items[0].preset_id.as_deref(), Some("best"));
    }
    assert!(h.max_seq_hint() >= 4242);
}

// ───────────── pending jobs ─────────────

/// A fixed id for a short readable name.
fn id_of(name: &str) -> JobId {
    JobId::from_u128(name.bytes().fold(0, |n, b| (n << 8) | u128::from(b)))
}

fn pending(id: &str, seq: u64) -> PendingJob {
    PendingJob {
        id: id_of(id),
        seq,
        url: format!("https://example.com/{id}"),
        preset_id: "best".into(),
        playlist_items: None,
        output_dir: "/out".into(),
        title: Some(format!("Title {id}")),
        thumbnail: None,
        kind: MediaKind::Video,
        created_at: "2026-10-01T10:00:00Z".into(),
        needs_secret: false,
        clip: None,
        album: None,
    }
}

#[test]
fn pending_rows_survive_a_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("h.sqlite3");
    let h = History::open(&path).unwrap();
    assert_eq!(h.schema_version().unwrap(), SCHEMA_VERSION);
    assert!(h.pending_list().unwrap().is_empty());
    h.pending_save(&pending("a", 13)).unwrap();
    drop(h);
    let h = History::open(&path).unwrap();
    assert_eq!(h.pending_list().unwrap(), vec![pending("a", 13)]);
}

#[test]
fn pending_rows_round_trip_replace_and_delete() {
    let h = History::open_in_memory().unwrap();
    let mut b = pending("b", 8);
    b.playlist_items = Some(vec![2, 5, 9]);
    b.kind = MediaKind::Audio;
    b.needs_secret = true;
    b.title = None;
    b.thumbnail = Some("https://img/b.jpg".into());
    h.pending_save(&b).unwrap();
    h.pending_save(&pending("a", 3)).unwrap();
    let mut whole = pending("c", 9);
    whole.playlist_items = Some(vec![]);
    h.pending_save(&whole).unwrap();
    assert_eq!(
        h.pending_list().unwrap(),
        vec![pending("a", 3), b.clone(), whole]
    );

    // Same id = same row (resume saves it again).
    let mut b2 = b.clone();
    b2.url = "https://example.com/changed".into();
    h.pending_save(&b2).unwrap();
    assert_eq!(h.pending_list().unwrap().len(), 3);
    assert_eq!(h.pending_list().unwrap()[1].url, b2.url);

    h.pending_delete(&id_of("b")).unwrap();
    h.pending_delete(&id_of("missing")).unwrap();
    let ids: Vec<_> = h
        .pending_list()
        .unwrap()
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(ids, ["a", "c"].map(id_of));
}

#[test]
fn old_pending_rows_expire() {
    let h = History::open_in_memory().unwrap();
    let mut old = pending("old", 1);
    old.created_at = "2026-09-01T10:00:00Z".into();
    let mut offset = pending("offset", 2);
    offset.created_at = "2026-09-14T23:00:00-06:00".into(); // 2026-09-15T05:00Z
    let mut recent = pending("recent", 3);
    recent.created_at = "2026-10-01T10:00:00.123456+00:00".into();
    let mut odd = pending("odd", 4);
    odd.created_at = "not a date".into();
    for p in [&old, &offset, &recent, &odd] {
        h.pending_save(p).unwrap();
    }
    let cutoff = chrono::DateTime::parse_from_rfc3339("2026-09-16T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let mut expired = h.pending_expire(cutoff).unwrap();
    expired.sort();
    assert_eq!(expired, ["old", "offset"].map(id_of));
    let left: Vec<_> = h
        .pending_list()
        .unwrap()
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(left, ["recent", "odd"].map(id_of));
    assert!(h.pending_expire(cutoff).unwrap().is_empty());
}

/// The id names a folder in `tmp/`: a row edited by hand must not point anywhere else.
#[test]
fn a_pending_row_with_a_foreign_id_is_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("h.sqlite3");
    let h = History::open(&path).unwrap();
    h.pending_save(&pending("a", 1)).unwrap();
    h.pending_save(&pending("b", 2)).unwrap();
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute("UPDATE pending_jobs SET id = '../../x' WHERE seq = 1", [])
        .unwrap();
    assert_eq!(h.pending_list().unwrap(), vec![pending("b", 2)]);
}

#[test]
fn next_number_also_counts_pending_jobs() {
    let h = History::open_in_memory().unwrap();
    assert_eq!(h.max_seq_hint(), 0);
    h.pending_save(&pending("a", 50)).unwrap();
    assert_eq!(h.max_seq_hint(), 50);
    let mut j = job(1, Some("t"), Some("/x/a.mp4"), MediaKind::Video);
    j.seq = 70;
    record(&h, &j, &preset()).unwrap();
    assert_eq!(h.max_seq_hint(), 70);
    h.pending_delete(&id_of("a")).unwrap();
    assert_eq!(h.max_seq_hint(), 70);
}

#[test]
fn pending_rows_keep_the_clip() {
    let h = History::open_in_memory().unwrap();
    let mut c = pending("c", 5);
    c.clip = Some(Clip {
        start: 90.5,
        end: 165.25,
    });
    h.pending_save(&c).unwrap();
    h.pending_save(&pending("d", 6)).unwrap();
    assert_eq!(h.pending_list().unwrap(), vec![c, pending("d", 6)]);
}

/// Of an album, the row has which one it is, or the name of the one to make.
#[test]
fn pending_rows_keep_the_album() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("h.sqlite3");
    let h = History::open(&path).unwrap();
    let [mut a, mut b] = ["a", "b"].map(|id| pending(id, 5));
    a.album = Some(AlbumChoice::Id(7));
    b.album = Some(AlbumChoice::Name("Para cantar".into()));
    let rows = [a.clone(), b, pending("c", 6)];
    rows.iter().for_each(|row| h.pending_save(row).unwrap());
    drop(h);
    let h = History::open(&path).unwrap();
    assert_eq!(h.pending_list().unwrap(), rows);
    // What is asked for changes with the row.
    a.album = None;
    h.pending_save(&a).unwrap();
    assert_eq!(h.pending_list().unwrap()[0], a);
}

#[test]
fn migrates_a_v3_database_and_keeps_its_pending_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    {
        // The v3 schema as ymd 0.7 left it, with one unfinished download.
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(&format!(
            "CREATE TABLE downloads (
                id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, title TEXT NOT NULL,
                filepath TEXT NOT NULL, kind TEXT NOT NULL, preset_name TEXT NOT NULL,
                size INTEGER, thumbnail TEXT, extractor TEXT, completed_at TEXT NOT NULL,
                haystack TEXT NOT NULL DEFAULT '', seq INTEGER, preset_id TEXT);
            CREATE TABLE pending_jobs (
                id TEXT PRIMARY KEY, seq INTEGER NOT NULL, url TEXT NOT NULL,
                preset_id TEXT NOT NULL, playlist_items TEXT, output_dir TEXT NOT NULL,
                title TEXT, thumbnail TEXT, kind TEXT NOT NULL, created_at TEXT NOT NULL,
                needs_secret INTEGER NOT NULL DEFAULT 0);
            INSERT INTO pending_jobs (id, seq, url, preset_id, output_dir, title, kind, created_at)
                VALUES ('{}', 4, 'https://example.com/old', 'best', '/out', 'Title old',
                        'video', '2026-10-01T10:00:00Z');
            PRAGMA user_version = 3;",
            id_of("old")
        ))
        .unwrap();
    }
    let h = History::open(&path).unwrap();
    assert_eq!(h.schema_version().unwrap(), SCHEMA_VERSION);
    assert_eq!(h.pending_list().unwrap(), vec![pending("old", 4)]);
    let mut clipped = pending("new", 5);
    clipped.clip = Some(Clip {
        start: 0.0,
        end: 7.0,
    });
    h.pending_save(&clipped).unwrap();
    assert_eq!(h.pending_list().unwrap()[1].clip, clipped.clip);
}

// ───────────── one entry per file, and what is already here ─────────────

/// A job for a playlist: its own link and thumbnail are the list's.
fn playlist_job(n: u64, kind: MediaKind) -> Job {
    let mut j = job(n, Some("Last title seen"), None, kind);
    j.url = "https://www.youtube.com/playlist?list=PLlist".into();
    j.playlist_index = Some(1);
    j.playlist_count = Some(3);
    j
}

fn saved(path: &Path, id: &str) -> SavedFile {
    SavedFile {
        path: path.to_string_lossy().into_owned(),
        video_id: Some(id.into()),
        site: Some("Youtube".into()),
        title: Some(format!("Title {id}")),
        url: Some(format!("https://www.youtube.com/watch?v={id}")),
        thumbnail: Some(format!("https://i.ytimg.com/vi/{id}/default.jpg")),
    }
}

fn video(site: Option<&str>, id: &str) -> MediaRef {
    MediaRef {
        site: site.map(Into::into),
        id: id.into(),
    }
}

/// `(video id, title)` of what is already here.
fn owned(h: &History, videos: &[MediaRef]) -> Vec<(String, String)> {
    h.owned(videos)
        .unwrap()
        .into_iter()
        .map(|o| (o.video_id, o.item.title))
        .collect()
}

#[test]
fn each_file_of_a_playlist_has_its_own_entry() {
    let h = History::open_in_memory().unwrap();
    let j = playlist_job(7, MediaKind::Audio);
    for id in ["aaaaaaaaaaa", "bbbbbbbbbbb"] {
        h.record(
            &j,
            &preset(),
            &saved(Path::new(&format!("/m/{id}.mp3")), id),
        )
        .unwrap();
    }
    let page = h.query(&q(Some("000007"), None, 10, 0)).unwrap();
    assert_eq!(titles(&page), ["Title bbbbbbbbbbb", "Title aaaaaaaaaaa"]);
    let first = &page.items[1];
    assert_eq!(
        first.url.as_deref(),
        Some("https://www.youtube.com/watch?v=aaaaaaaaaaa")
    );
    assert_eq!(
        first.thumbnail.as_deref(),
        Some("https://i.ytimg.com/vi/aaaaaaaaaaa/default.jpg")
    );
    assert_eq!(first.extractor.as_deref(), Some("Youtube"));

    // One video keeps the link it was asked with.
    let mut single = job(8, Some("One"), None, MediaKind::Audio);
    single.url = "https://youtu.be/ccccccccccc".into();
    h.record(
        &single,
        &preset(),
        &saved(Path::new("/m/c.mp3"), "ccccccccccc"),
    )
    .unwrap();
    let newest = &h.query(&q(Some("000008"), None, 1, 0)).unwrap().items[0];
    assert_eq!(newest.url.as_deref(), Some("https://youtu.be/ccccccccccc"));
}

#[test]
fn saving_the_same_file_again_replaces_its_entry() {
    let h = History::open_in_memory().unwrap();
    let file = saved(Path::new("/m/a.mp3"), "aaaaaaaaaaa");
    h.record(&playlist_job(7, MediaKind::Audio), &preset(), &file)
        .unwrap();
    h.record(&playlist_job(9, MediaKind::Audio), &preset(), &file)
        .unwrap();
    let page = h.query(&q(None, None, 10, 0)).unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].seq, Some(9));
}

/// A playlist takes one number, however many files it saves.
#[test]
fn a_playlist_does_not_skip_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    {
        let h = History::open(&path).unwrap();
        for i in 0..50 {
            let file = saved(Path::new(&format!("/m/{i}.mp3")), &format!("id{i:09}"));
            h.record(&playlist_job(14, MediaKind::Audio), &preset(), &file)
                .unwrap();
        }
        assert_eq!(h.max_seq_hint(), 14);
        h.clear().unwrap();
    }
    assert_eq!(History::open(&path).unwrap().max_seq_hint(), 14);
}

#[test]
fn owned_finds_whole_videos_whose_file_is_there() {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name);
    let h = History::open_in_memory().unwrap();
    let add = |n: u64, id: &str, name: &str, kind: MediaKind, clip: Option<Clip>| {
        std::fs::write(at(name), b"x").unwrap();
        let mut j = job(n, None, None, kind);
        j.clip = clip;
        h.record(&j, &preset(), &saved(&at(name), id)).unwrap();
    };
    let clip = Some(Clip {
        start: 1.0,
        end: 2.0,
    });
    add(1, "aaaaaaaaaaa", "a.mp3", MediaKind::Audio, None);
    add(2, "aaaaaaaaaaa", "a.mp4", MediaKind::Video, None);
    add(3, "bbbbbbbbbbb", "b.mp4", MediaKind::Video, None);
    add(4, "ccccccccccc", "c.mp4", MediaKind::Video, clip);
    std::fs::remove_file(at("b.mp4")).unwrap();

    let youtube = Some("Youtube");
    let all =
        ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc", "ddddddddddd"].map(|id| video(youtube, id));
    let found = h.owned(&all).unwrap();
    // Both kinds of the first; not the deleted file, the section or the one never saved.
    let kinds: Vec<_> = found
        .iter()
        .map(|o| (o.video_id.as_str(), o.item.kind, o.item.exists))
        .collect();
    assert_eq!(
        kinds,
        [
            ("aaaaaaaaaaa", MediaKind::Video, true),
            ("aaaaaaaaaaa", MediaKind::Audio, true)
        ]
    );
    // The same id on another site is another video; without a site, the id is enough.
    assert_eq!(owned(&h, &[video(Some("Vimeo"), "aaaaaaaaaaa")]), []);
    assert_eq!(owned(&h, &[video(None, "aaaaaaaaaaa")]).len(), 2);
    assert_eq!(owned(&h, &[]), []);

    // The newest copy answers, and an older one does when the newest is gone.
    add(5, "aaaaaaaaaaa", "newer.mp4", MediaKind::Video, None);
    let number = |h: &History| {
        h.owned(&[video(youtube, "aaaaaaaaaaa")]).unwrap()[0]
            .item
            .seq
    };
    assert_eq!(number(&h), Some(5));
    std::fs::remove_file(at("newer.mp4")).unwrap();
    assert_eq!(number(&h), Some(2));
}

/// Nothing that is for a link finds it, not even by the id that its name has, as the one of a file
/// that yt-dlp downloaded.
#[test]
fn a_file_of_the_person_is_no_download() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("h.sqlite3");
    let h = History::open(&db).unwrap();
    let file = dir.path().join("Mía [aaaaaaaaaaa].mp4");
    std::fs::write(&file, b"x").unwrap();
    h.record(
        &job(7, None, None, MediaKind::Video),
        &preset(),
        &saved(&file, "aaaaaaaaaaa"),
    )
    .unwrap();
    let id = h.saved_by(7).unwrap().unwrap();
    let wanted = [video(Some("Youtube"), "aaaaaaaaaaa")];
    assert!(h.save_song(id, &song()).unwrap());
    assert_eq!(owned(&h, &wanted).len(), 1);
    assert!(h.origin(id).unwrap().is_some());
    own(&db, id);

    let item = &h.query(&q(Some("mía"), None, 10, 0)).unwrap().items[0];
    assert_eq!((item.id, &item.url, item.seq), (id, &None, None));
    let recording = h.recording(id).unwrap().unwrap();
    assert_eq!((&recording.url, recording.site()), (&None, None));
    assert_eq!(owned(&h, &wanted), []);
    assert_eq!(h.made_as(id, ["best", "best"]).unwrap(), None);
    assert!(h.origin(id).unwrap().is_none());
    assert_eq!(h.songs_from("Youtube", "aaaaaaaaaaa").unwrap(), [0; 0]);
    assert!(h.has_song(id).unwrap(), "it is still a song");
}

/// F11. It is the same file with another path, or in capitals where the disk doesn't tell.
#[test]
fn it_knows_which_files_are_of_an_entry() {
    let dir = tempfile::tempdir().unwrap();
    let h = History::open_in_memory().unwrap();
    let at = |name: &str| dir.path().join(name);
    for (n, name) in [(1, "a.mp4"), (2, "gone.mp4")] {
        std::fs::write(at(name), b"x").unwrap();
        let job = job(n, None, None, MediaKind::Video);
        h.record(&job, &preset(), &saved(&at(name), "x")).unwrap();
    }
    std::fs::write(at("b.mp4"), b"x").unwrap();
    std::fs::create_dir(at("sub")).unwrap();
    let around = at("sub").join("..").join("a.mp4");
    let capitals = at("A.MP4");
    let files = [at("a.mp4"), at("b.mp4"), around.clone(), capitals.clone()];
    let files: Vec<_> = files.iter().map(|file| file.as_path()).collect();
    let mut entries = vec![at("a.mp4"), around];
    if capitals.exists() {
        entries.push(capitals.clone());
    }
    assert_eq!(h.entries_among(&files).unwrap(), entries);
    assert!(h.entries_among(&[]).unwrap().is_empty());
}

#[test]
fn it_finds_the_same_video_in_another_format() {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name);
    let h = History::open_in_memory().unwrap();
    let add = |n: u64, id: &str, name: &str, preset_id: &str, clip: Option<Clip>| {
        std::fs::write(at(name), b"x").unwrap();
        let mut j = job(n, None, None, MediaKind::Audio);
        j.clip = clip;
        let mut made_with = preset();
        made_with.id = preset_id.into();
        h.record(&j, &made_with, &saved(&at(name), id)).unwrap();
        h.saved_by(n).unwrap().unwrap()
    };
    let clip = Some(Clip {
        start: 1.0,
        end: 2.0,
    });
    let one = add(1, "aaaaaaaaaaa", "a.m4a", "m4a", None);
    let other = add(2, "aaaaaaaaaaa", "a.mp3", "other-mp3", None);
    add(3, "bbbbbbbbbbb", "b.mp3", "mp3", None);
    add(4, "aaaaaaaaaaa", "part.opus", "opus", clip);
    let made = |presets| h.made_as(one, presets).unwrap();
    assert_eq!(made(["other-mp3", "mp3"]), Some((other, 2)));
    assert_eq!(made(["other-m4a", "m4a"]), Some((one, 1)));
    // Only a section of it, or nothing.
    assert_eq!(made(["other-opus", "opus"]), None);
    assert_eq!(made(["fit-480", "fit-480"]), None);
    assert_eq!(h.made_as(99, ["m4a", "m4a"]).unwrap(), None);

    let newer = add(5, "aaaaaaaaaaa", "newer.mp3", "mp3", None);
    assert_eq!(made(["other-mp3", "mp3"]), Some((newer, 5)));
    std::fs::remove_file(at("newer.mp3")).unwrap();
    assert_eq!(made(["other-mp3", "mp3"]), Some((other, 2)));
}

/// Entries of ymd 0.11 and earlier: no video id, and numbers that follow the row ids.
#[test]
fn migrates_a_v4_database_and_recognizes_its_videos() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    let named = dir.path().join("Song [YE7VzlLtp-4].mp3");
    let linked = dir.path().join("my own name.mp3");
    let section = dir.path().join("Song [jNQXAC9IVRw] [0.03-0.10].mp3");
    let short = dir.path().join("Track 12345.mp3");
    for f in [&named, &linked, &section, &short] {
        std::fs::write(f, b"x").unwrap();
    }
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE downloads (
                id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, title TEXT NOT NULL,
                filepath TEXT NOT NULL, kind TEXT NOT NULL, preset_name TEXT NOT NULL,
                size INTEGER, thumbnail TEXT, extractor TEXT, completed_at TEXT NOT NULL,
                haystack TEXT NOT NULL DEFAULT '', seq INTEGER, preset_id TEXT);
            CREATE TABLE pending_jobs (
                id TEXT PRIMARY KEY, seq INTEGER NOT NULL, url TEXT NOT NULL,
                preset_id TEXT NOT NULL, playlist_items TEXT, output_dir TEXT NOT NULL,
                title TEXT, thumbnail TEXT, kind TEXT NOT NULL, created_at TEXT NOT NULL,
                needs_secret INTEGER NOT NULL DEFAULT 0, clip_start REAL, clip_end REAL);
            PRAGMA user_version = 4;",
        )
        .unwrap();
        let rows = [
            ("https://youtu.be/x", &named),
            ("https://www.youtube.com/watch?v=u9lj-c29dxI&t=5", &linked),
            ("https://example.com/section", &section),
            ("https://example.com/12345", &short),
        ];
        for (n, (url, file)) in (1..).zip(rows) {
            conn.execute(
                "INSERT INTO downloads (url, title, filepath, kind, preset_name, completed_at, seq)
                 VALUES (?1, ?2, ?3, 'audio', 'MP3', ?4, ?5)",
                rusqlite::params![
                    url,
                    format!("row {n}"),
                    file.to_str().unwrap(),
                    format!("2026-12-0{n}T10:00:00.000Z"),
                    n + 20
                ],
            )
            .unwrap();
        }
    }
    let h = History::open(&path).unwrap();
    assert_eq!(h.schema_version().unwrap(), SCHEMA_VERSION);
    assert_eq!(h.query(&q(None, None, 10, 0)).unwrap().total, 4);
    assert_eq!(h.max_seq_hint(), 24, "numbers go on from the last one");

    let youtube = Some("Youtube");
    let asked = ["YE7VzlLtp-4", "u9lj-c29dxI", "jNQXAC9IVRw", "12345"].map(|id| video(youtube, id));
    // By file name and by link; not the section, nor a short id that could be any number.
    assert_eq!(
        owned(&h, &asked),
        [
            ("u9lj-c29dxI".to_string(), "row 2".to_string()),
            ("YE7VzlLtp-4".to_string(), "row 1".to_string())
        ]
    );
}

#[test]
fn the_text_of_a_download_counts_only_while_it_is_there() {
    let dir = tempfile::tempdir().unwrap();
    let media = dir.path().join("Charla.mp4");
    let text = dir.path().join("Charla.es.txt");
    std::fs::write(&media, b"x").unwrap();
    std::fs::write(&text, "Hola.").unwrap();
    let h = History::open_in_memory().unwrap();
    let j = job(1, Some("Charla"), media.to_str(), MediaKind::Video);
    let file = saved(&media, "YE7VzlLtp-4");
    h.record(&j, &preset(), &file).unwrap();

    let entry = || h.query(&q(None, None, 1, 0)).unwrap().items.remove(0);
    let first = entry();
    assert!(!first.transcript);
    assert_eq!(h.transcript_of(first.id).unwrap(), None);
    let recording = h.recording(first.id).unwrap().unwrap();
    assert_eq!(recording.url.as_ref(), Some(&j.url));
    assert_eq!(recording.filepath, media.to_str().unwrap());
    assert_eq!(recording.video_id.as_deref(), Some("YE7VzlLtp-4"));
    assert!(!recording.clip);

    h.set_transcript(first.id, &text).unwrap();
    assert!(entry().transcript);
    assert_eq!(h.transcript_of(first.id).unwrap().as_deref(), text.to_str());
    let known = h.owned(&[video(None, "YE7VzlLtp-4")]).unwrap();
    assert!(known[0].item.transcript);

    // The file is what counts: without it there is nothing to open.
    std::fs::remove_file(&text).unwrap();
    assert!(!entry().transcript);

    // Downloading over the same file makes a new entry, without a transcript.
    std::fs::write(&text, "Hola.").unwrap();
    h.record(&j, &preset(), &file).unwrap();
    let again = entry();
    assert!(!again.transcript);
    assert_ne!(again.id, first.id);
    assert!(h.recording(first.id).unwrap().is_none());
    assert_eq!(h.transcript_of(first.id).unwrap(), None);
    // The old entry is gone, so its text has nowhere to go.
    h.set_transcript(first.id, &text).unwrap();
    assert!(!entry().transcript);
}

fn song() -> Song {
    let word = LyricWord {
        text: "«Ñandú»".into(),
        start: 1000,
        end: 1500,
    };
    Song {
        folder: JobId::new_v4(),
        ms: 241_300,
        has_voice: true,
        lyrics: Lyrics {
            source: LyricsSource::Pasted,
            marks: LyricsMarks::Lines,
            reviewed: false,
            lines: vec![LyricLine {
                start: 1000,
                end: 1500,
                words: vec![word],
                sure: false,
            }],
        },
    }
}

/// F11: whoever deletes the entry, its song goes too.
#[test]
fn a_song_is_of_its_entry_and_leaves_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let h = History::open_in_memory().unwrap();
    let add = |n: u64, id: &str| {
        let path = dir.path().join(format!("{id}.mp3"));
        std::fs::write(&path, b"x").unwrap();
        let file = saved(&path, id);
        let job = job(n, None, None, MediaKind::Audio);
        h.record(&job, &preset(), &file).unwrap();
        h.query(&q(None, None, 1, 0)).unwrap().items[0].id
    };
    let ids =
        [(1, "aaaaaaaaaaa"), (2, "bbbbbbbbbbb"), (3, "ccccccccccc")].map(|(n, id)| add(n, id));
    let songs = [song(), song(), song()];
    for (id, song) in ids.iter().zip(&songs) {
        assert!(h.save_song(*id, song).unwrap());
        assert_eq!(h.song(*id).unwrap().as_ref(), Some(song));
    }
    let listed = h.songs().unwrap();
    assert_eq!(listed[0].title, "Title ccccccccccc");
    assert_eq!(
        (listed[0].item_id, listed[0].ms, listed[0].missing),
        (ids[2], 241_300, false)
    );
    assert_eq!(h.song_folders().unwrap().len(), 3);
    // There is no entry for this one.
    assert!(!h.save_song(99, &song()).unwrap());

    h.delete(ids[0]).unwrap();
    assert!(!h.has_song(ids[0]).unwrap());
    std::fs::remove_file(dir.path().join("bbbbbbbbbbb.mp3")).unwrap();
    assert!(h.songs().unwrap()[1].missing);
    h.clear_missing().unwrap();
    assert_eq!(
        h.song_folders().unwrap(),
        [(songs[2].folder, ids[2])].into()
    );
    h.remove_song(ids[2]).unwrap();
    assert_eq!(h.query(&q(None, None, 10, 0)).unwrap().total, 1);
    assert!(h.save_song(ids[2], &songs[2]).unwrap());
    h.clear().unwrap();
    assert!(h.songs().unwrap().is_empty() && h.song_folders().unwrap().is_empty());
}

#[test]
fn a_song_prepared_again_is_another_one_with_other_lyrics() {
    let h = seeded();
    let id = h.query(&q(None, None, 1, 0)).unwrap().items[0].id;
    let (first, second) = (song(), song());
    assert!(h.save_song(id, &first).unwrap() && h.save_song(id, &second).unwrap());
    let corrected = Lyrics {
        reviewed: true,
        source: LyricsSource::Draft,
        ..song().lyrics
    };
    // What was corrected was of the other one.
    assert!(!h.save_lyrics(id, &first.folder, &corrected).unwrap());
    assert_eq!(h.song(id).unwrap().unwrap(), second);
    assert!(h.save_lyrics(id, &second.folder, &corrected).unwrap());
    let now = h.song(id).unwrap().unwrap();
    assert_eq!((now.folder, now.lyrics), (second.folder, corrected));
}

/// F19: whether somebody sings in the original stays with the song, whatever its lyrics are.
#[test]
fn a_song_without_a_voice_stays_so_until_it_is_prepared_again() {
    let h = seeded();
    let id = h.query(&q(None, None, 1, 0)).unwrap().items[0].id;
    let karaoke = Song {
        has_voice: false,
        ..song()
    };
    let has_voice = || {
        (
            h.song(id).unwrap().unwrap().has_voice,
            h.songs().unwrap()[0].has_voice,
        )
    };
    assert!(h.save_song(id, &karaoke).unwrap());
    assert_eq!(has_voice(), (false, false));
    assert!(h.save_lyrics(id, &karaoke.folder, &song().lyrics).unwrap());
    assert_eq!(has_voice(), (false, false));
    assert!(h.save_song(id, &song()).unwrap());
    assert_eq!(has_voice(), (true, true));
}

/// Downloading a song again does not take it out of Karaoke; another one in its place does.
#[test]
fn a_song_stays_when_its_file_is_downloaded_again() {
    let h = History::open_in_memory().unwrap();
    let path = Path::new("/m/a.mp3");
    let newest = || h.query(&q(None, None, 1, 0)).unwrap().items[0].id;
    let download = |id: &str, clip: Option<Clip>| {
        let mut job = job(1, None, None, MediaKind::Audio);
        job.clip = clip;
        h.record(&job, &preset(), &saved(path, id)).unwrap();
        newest()
    };
    let first = download("aaaaaaaaaaa", None);
    let song = song();
    h.save_song(first, &song).unwrap();
    let again = download("aaaaaaaaaaa", None);
    assert_ne!(again, first);
    assert_eq!(h.song(again).unwrap(), Some(song));
    assert_eq!(h.songs().unwrap().len(), 1);

    let part = Clip {
        start: 1.0,
        end: 9.0,
    };
    let section = download("aaaaaaaaaaa", Some(part));
    assert!(!h.has_song(section).unwrap() && h.songs().unwrap().is_empty());
}

/// Leaves a new database without what v10 added.
const BEFORE_ALBUMS: &str = "DROP TRIGGER entries_leave_their_albums; DROP TABLE album_items;
    DROP TABLE albums; ALTER TABLE pending_jobs DROP COLUMN album_id;
    ALTER TABLE pending_jobs DROP COLUMN album_name;";

/// A catalog of ymd 0.19 and earlier has everything but the songs.
#[test]
fn migrates_a_v6_database_and_keeps_its_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    let h = History::open(&path).unwrap();
    record(
        &h,
        &job(1, Some("Una"), Some("/m/a.mp3"), MediaKind::Audio),
        &preset(),
    )
    .unwrap();
    drop(h);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let back =
        "DROP TRIGGER songs_leave_with_their_entry; DROP TABLE songs; PRAGMA user_version = 6;";
    conn.execute_batch(BEFORE_ALBUMS).unwrap();
    conn.execute_batch(back).unwrap();
    drop(conn);

    let h = History::open(&path).unwrap();
    assert_eq!(h.schema_version().unwrap(), SCHEMA_VERSION);
    let item = h.query(&q(None, None, 1, 0)).unwrap().items.remove(0);
    assert_eq!(item.title, "Una");
    assert!(h.songs().unwrap().is_empty());
    assert!(h.save_song(item.id, &song()).unwrap());
}

/// The songs of ymd 0.21 and earlier have no marks.
#[test]
fn migrates_a_v7_database_and_keeps_its_songs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    let h = History::open(&path).unwrap();
    let audio = job(1, Some("Una"), Some("/m/a.mp3"), MediaKind::Audio);
    record(&h, &audio, &preset()).unwrap();
    let id = h.query(&q(None, None, 1, 0)).unwrap().items[0].id;
    let song = song();
    assert!(h.save_song(id, &song).unwrap());
    drop(h);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let back = "ALTER TABLE songs DROP COLUMN best; ALTER TABLE songs DROP COLUMN has_voice;
                ALTER TABLE songs DROP COLUMN key; PRAGMA user_version = 7;";
    conn.execute_batch(BEFORE_ALBUMS).unwrap();
    conn.execute_batch(back).unwrap();
    drop(conn);

    let h = History::open(&path).unwrap();
    assert_eq!(h.schema_version().unwrap(), SCHEMA_VERSION);
    // Nobody looked for a voice in them, so they are sung as they were.
    assert_eq!(h.song(id).unwrap().unwrap(), song);
    assert_eq!(h.songs().unwrap()[0].best, []);
    let mark = SongMark {
        difficulty: SingDifficulty::Easy,
        points: 1,
        name: "Ana".into(),
    };
    let lines = &song.lyrics.lines;
    assert!(h.save_mark(id, &song.folder, lines, mark.clone()).unwrap());
    assert_eq!(h.songs().unwrap()[0].best, [mark]);
}

/// The songs of ymd 0.23 sound as they were recorded, and keep everything that they had.
#[test]
fn migrates_a_v9_database_and_its_songs_have_the_original_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    let song = song();
    {
        // What `sqlite_schema` says of a catalog of ymd 0.23, with one song that somebody sang.
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE downloads (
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
            , seq INTEGER, preset_id TEXT, video_id TEXT, clip INTEGER NOT NULL DEFAULT 0,
              transcript TEXT);
            CREATE INDEX idx_downloads_completed_at ON downloads(completed_at);
            CREATE INDEX idx_downloads_seq ON downloads(seq);
            CREATE INDEX idx_downloads_filepath ON downloads(filepath);
            CREATE TABLE pending_jobs (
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
            , clip_start REAL, clip_end REAL);
            CREATE TABLE last_number (seq INTEGER NOT NULL);
            CREATE TABLE songs (
                item_id     INTEGER PRIMARY KEY,
                folder      TEXT NOT NULL,
                ms          INTEGER NOT NULL,
                source      TEXT NOT NULL,
                marks       TEXT NOT NULL,
                reviewed    INTEGER NOT NULL DEFAULT 0,
                lines       TEXT NOT NULL,
                prepared_at TEXT NOT NULL
            , best TEXT NOT NULL DEFAULT '{}', has_voice INTEGER NOT NULL DEFAULT 1);
            CREATE TRIGGER songs_leave_with_their_entry AFTER DELETE ON downloads
                BEGIN DELETE FROM songs WHERE item_id = OLD.id; END;
            INSERT INTO last_number VALUES (7);
            INSERT INTO downloads
                (id, url, title, filepath, kind, preset_name, completed_at, seq, extractor, video_id)
                VALUES (3, 'https://example.com/a', 'Una', '/m/a.mp3', 'audio', 'MP3',
                        '2026-12-30T10:00:00.000Z', 7, 'Youtube', 'aaaaaaaaaaa');
            PRAGMA user_version = 9;",
        )
        .unwrap();
        conn.execute(
            r#"INSERT INTO songs VALUES (3, ?1, 241300, 'pasted', 'lines', 0, ?2,
                '2026-12-30T10:05:00.000Z', '{"hard":{"points":8169,"name":"Ana"}}', 1)"#,
            [
                song.folder.to_string(),
                serde_json::to_string(&song.lyrics.lines).unwrap(),
            ],
        )
        .unwrap();
    }
    let h = History::open(&path).unwrap();
    assert_eq!(h.schema_version().unwrap(), SCHEMA_VERSION);
    assert_eq!(h.song(3).unwrap().unwrap(), song);
    let listed = h.songs().unwrap().remove(0);
    assert_eq!(
        (listed.key, listed.best[0].points),
        (SongKey::ORIGINAL, 8169)
    );
    assert_eq!(h.song_key(3).unwrap(), Some(SongKey::ORIGINAL));
    assert!(h.set_song_key(3, key(-2)).unwrap());
    drop(h);
    // It is there the next time, and nothing is done twice.
    let h = History::open(&path).unwrap();
    assert_eq!(h.songs().unwrap()[0].key, key(-2));
}

fn key(semitones: i64) -> SongKey {
    SongKey::try_from(semitones).unwrap()
}

/// F4 of the key: only who sings changes it.
#[test]
fn a_song_keeps_its_key_whatever_is_done_with_it() {
    let h = History::open_in_memory().unwrap();
    let path = Path::new("/m/a.mp3");
    let download = || {
        let job = job(1, None, None, MediaKind::Audio);
        h.record(&job, &preset(), &saved(path, "aaaaaaaaaaa"))
            .unwrap();
        h.query(&q(None, None, 1, 0)).unwrap().items[0].id
    };
    let first = download();
    assert!(!h.set_song_key(first, key(3)).unwrap(), "it is no song yet");
    assert_eq!(h.song_key(first).unwrap(), None);
    let before = song();
    assert!(h.save_song(first, &before).unwrap());
    assert_eq!(h.song_key(first).unwrap(), Some(SongKey::ORIGINAL));
    assert!(h.set_song_key(first, key(3)).unwrap());

    let mark = SongMark {
        difficulty: SingDifficulty::Easy,
        points: 1,
        name: "Ana".into(),
    };
    let lines = &before.lyrics.lines;
    assert!(h.save_mark(first, &before.folder, lines, mark).unwrap());
    let corrected = Lyrics {
        reviewed: true,
        lines: vec![],
        ..before.lyrics
    };
    assert!(h.save_lyrics(first, &before.folder, &corrected).unwrap());
    assert_eq!(h.song_key(first).unwrap(), Some(key(3)));
    // Prepared again it is another song, but for that.
    assert!(h.save_song(first, &song()).unwrap());
    let listed = h.songs().unwrap().remove(0);
    assert_eq!((listed.key, listed.best), (key(3), vec![]));
    // And it is still there when the file is downloaded again.
    let again = download();
    assert_ne!(again, first);
    assert_eq!(h.song_key(again).unwrap(), Some(key(3)));
    // Out of Karaoke, it is forgotten.
    h.remove_song(again).unwrap();
    assert!(h.save_song(again, &song()).unwrap());
    assert_eq!(h.song_key(again).unwrap(), Some(SongKey::ORIGINAL));
}

/// What the file says is not trusted, and no song is lost for it.
#[test]
fn a_key_that_makes_no_sense_is_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    let h = History::open(&path).unwrap();
    let audio = job(1, Some("Una"), Some("/m/a.mp3"), MediaKind::Audio);
    record(&h, &audio, &preset()).unwrap();
    let id = h.query(&q(None, None, 1, 0)).unwrap().items[0].id;
    assert!(h.save_song(id, &song()).unwrap());
    let conn = rusqlite::Connection::open(&path).unwrap();
    for wrong in ["7", "-7", "4000000000", "2.5", "'high'", "''", "x'02'"] {
        let sql = format!("UPDATE songs SET key = {wrong}");
        conn.execute(&sql, []).unwrap();
        assert_eq!(h.songs().unwrap()[0].key, SongKey::ORIGINAL, "{wrong}");
        assert_eq!(h.song_key(id).unwrap(), Some(SongKey::ORIGINAL), "{wrong}");
        assert!(h.set_song_key(id, key(-6)).unwrap());
        assert_eq!(h.songs().unwrap()[0].key, key(-6));
    }
}

/// The lyrics can change while somebody sings: what they did is not of the new ones.
#[test]
fn a_mark_is_of_the_lyrics_that_were_sung() {
    let dir = tempfile::tempdir().unwrap();
    let h = History::open(&dir.path().join("history.sqlite3")).unwrap();
    let audio = job(1, Some("Una"), Some("/m/a.mp3"), MediaKind::Audio);
    record(&h, &audio, &preset()).unwrap();
    let id = h.query(&q(None, None, 1, 0)).unwrap().items[0].id;
    let mut song = song();
    assert!(h.save_song(id, &song).unwrap());
    let sung = song.lyrics.lines.clone();
    let mark = SongMark {
        difficulty: SingDifficulty::Easy,
        points: 1,
        name: "Ana".into(),
    };
    let save = |lines: &[LyricLine]| h.save_mark(id, &song.folder, lines, mark.clone());
    song.lyrics.lines[0].words[0].text.push('s');
    assert!(h.save_lyrics(id, &song.folder, &song.lyrics).unwrap());
    assert!(!save(&sung).unwrap());
    assert!(!save(&[]).unwrap());
    assert_eq!(h.songs().unwrap()[0].best, []);
    assert!(save(&song.lyrics.lines).unwrap());
    assert_eq!(h.songs().unwrap()[0].best, [mark]);
}

/// A song is not lost for its marks: those that cannot be read are none, and the next one stays.
#[test]
fn a_mark_that_makes_no_sense_is_no_mark() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    let h = History::open(&path).unwrap();
    let audio = job(1, Some("Una"), Some("/m/a.mp3"), MediaKind::Audio);
    record(&h, &audio, &preset()).unwrap();
    let id = h.query(&q(None, None, 1, 0)).unwrap().items[0].id;
    let song = song();
    assert!(h.save_song(id, &song).unwrap());
    let lines = &song.lyrics.lines;
    let mark = |difficulty, points| SongMark {
        difficulty,
        points,
        name: "Ana".into(),
    };
    let conn = rusqlite::Connection::open(&path).unwrap();
    for best in [
        "",
        "7",
        r#"{"easy":7}"#,
        r#"{"nobody":{"points":1,"name":"a"}}"#,
    ] {
        conn.execute("UPDATE songs SET best = ?1", [best]).unwrap();
        assert_eq!(h.songs().unwrap()[0].best, [], "{best}");
        let hard = mark(SingDifficulty::Hard, 100);
        assert!(h.save_mark(id, &song.folder, lines, hard.clone()).unwrap());
        assert_eq!(h.songs().unwrap()[0].best, [hard]);
    }
    // From the easiest one, and never a worse one.
    let easy = mark(SingDifficulty::Easy, 50);
    assert!(h.save_mark(id, &song.folder, lines, easy.clone()).unwrap());
    let worse = mark(SingDifficulty::Hard, 100);
    assert!(!h.save_mark(id, &song.folder, lines, worse.clone()).unwrap());
    assert_eq!(h.songs().unwrap()[0].best, [easy, worse]);
    assert!(!h
        .save_mark(id + 1, &song.folder, lines, mark(SingDifficulty::Easy, 90))
        .unwrap());
}

#[test]
fn a_damaged_catalog_is_set_aside_and_a_new_one_begins() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("history.sqlite3");
    let damaged = b"this is not a database, whatever its name says".repeat(100);
    std::fs::write(&db, &damaged).unwrap();
    assert!(History::open(&db).is_err());

    let h = History::open_or_begin_again(&db).unwrap();
    assert_eq!(h.query(&q(None, None, 10, 0)).unwrap().total, 0);
    let names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".bak-"))
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
    assert_eq!(std::fs::read(dir.path().join(&names[0])).unwrap(), damaged);
}

#[test]
fn a_catalog_of_a_newer_ymd_is_left_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("history.sqlite3");
    let newer = rusqlite::Connection::open(&db).unwrap();
    newer
        .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
        .unwrap();
    drop(newer);
    let error = History::open_or_begin_again(&db).err().unwrap();
    assert!(error.is::<Newer>(), "{error:#}");
    let left = std::fs::read_dir(dir.path()).unwrap().flatten();
    assert!(left
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .all(|name| !name.contains(".bak-")));
}

// ───────────── albums ─────────────

fn album(h: &History, name: &str, items: &[i64]) -> i64 {
    let id = h.create_album(&AlbumName::new(name).unwrap()).unwrap().id;
    let change = AlbumItemsChange {
        item_ids: items.into(),
        add: vec![id],
        remove: vec![],
    };
    h.change_album_items(&change).unwrap();
    id
}

/// `(name, how many entries)`.
fn albums(h: &History) -> Vec<(String, u64)> {
    let albums = h.albums().unwrap().into_iter();
    albums.map(|album| (album.name, album.count)).collect()
}

fn first(h: &History) -> HistoryItem {
    h.query(&q(None, None, 1, 0)).unwrap().items.remove(0)
}

/// F2.
#[test]
fn an_album_filters_with_the_rest() {
    let h = seeded();
    let [sale, talk, song, slash] = [2, 3, 4, 5].map(|n| h.saved_by(n).unwrap().unwrap());
    let mixed = album(&h, "Mezcla", &[sale, talk, song, slash]);
    let other = album(&h, "Otro", &[song]);
    let of = |album: i64, search: Option<&str>, kind: Option<MediaKind>, limit, offset| {
        let page = h.query(&HistoryQuery {
            album: Some(album),
            ..q(search, kind, limit, offset)
        });
        let page = page.unwrap();
        let titles = titles(&page).into_iter().map(String::from);
        (titles.collect::<Vec<_>>(), page.total)
    };
    let all = [
        "Back\\slash",
        "Canción ÁRBOL",
        "snake_case talk",
        "50% off sale",
    ];
    let some = |titles: &[&str], total: u64| {
        let titles = titles.iter().map(|title| title.to_string());
        (titles.collect::<Vec<_>>(), total)
    };
    assert_eq!(of(mixed, None, None, 50, 0), some(&all, 4));
    assert_eq!(of(mixed, None, None, 2, 2), some(&all[2..], 4));
    // «5000 off» and «snakeXcase» are not in it.
    assert_eq!(of(mixed, Some("off"), None, 50, 0), some(&all[3..], 1));
    let audio = Some(MediaKind::Audio);
    assert_eq!(of(mixed, None, audio, 50, 0), some(&all[..2], 2));
    assert_eq!(of(mixed, Some("árbol"), audio, 50, 0), some(&all[1..2], 1));
    assert_eq!(of(mixed, Some("árbol"), Some(MediaKind::Video), 50, 0).1, 0);
    assert_eq!(of(other, None, None, 50, 0), some(&all[1..2], 1));
    // One that is not there has nothing.
    assert_eq!(of(99, None, None, 50, 0), some(&[], 0));

    let page = h.query(&q(None, None, 50, 0)).unwrap();
    let of_each: Vec<_> = page.items.iter().map(|item| &*item.albums).collect();
    let (one, two) = (&[mixed][..], &[mixed, other][..]);
    assert_eq!(of_each, [&[], &[], one, two, one, one, &[]]);
}

/// F5.
#[test]
fn deleting_an_album_keeps_its_entries() {
    let h = seeded();
    let id = first(&h).id;
    let (gone, stays) = (album(&h, "Una", &[id]), album(&h, "Dos", &[id]));
    h.delete_album(gone).unwrap();
    assert_eq!(h.query(&q(None, None, 50, 0)).unwrap().total, 7);
    assert_eq!(first(&h).albums, [stays]);
    // The next one does not get what was in it.
    let next = album(&h, "Una", &[]);
    assert_ne!(next, gone);
    assert_eq!(albums(&h), [("Dos".into(), 1), ("Una".into(), 0)]);
}

/// F10: also what the song of an entry does not outlive, as a file that nobody knows what video is.
#[test]
fn downloading_again_keeps_the_albums() {
    let h = seeded();
    let old = h.saved_by(3).unwrap().unwrap();
    let ids = [album(&h, "Una", &[old]), album(&h, "Dos", &[old])];
    let again = job(20, Some("Talk"), Some("/out/snake.mp4"), MediaKind::Video);
    record(&h, &again, &preset()).unwrap();
    let new = first(&h);
    assert_ne!(new.id, old);
    assert_eq!((&*new.title, &*new.albums), ("Talk", &ids[..]));
    assert_eq!(albums(&h), [("Dos".into(), 1), ("Una".into(), 1)]);
    // Another file takes nothing of it.
    let other = job(21, Some("Other"), Some("/out/other.mp4"), MediaKind::Video);
    record(&h, &other, &preset()).unwrap();
    assert_eq!(first(&h).albums, [0; 0]);

    // Neither does adding it by hand: it is there already.
    let own = Own {
        filepath: "/out/snake.mp4".into(),
        title: "Talk".into(),
        kind: MediaKind::Video,
        size: 1,
    };
    let noted = h.add_own(&[own], None).unwrap().0.remove(0);
    let Noted::Already(there) = noted else {
        panic!("{noted:?}")
    };
    assert_eq!((there.id, &*there.albums), (new.id, &ids[..]));
}

/// F10: a section has no song, and it is as much of its albums as any other.
#[test]
fn a_clip_keeps_its_albums() {
    let dir = tempfile::tempdir().unwrap();
    let h = History::open_in_memory().unwrap();
    let path = dir.path().join("a [0.01-0.09].mp3");
    std::fs::write(&path, b"x").unwrap();
    let download = |clip: Option<Clip>| {
        let mut job = job(1, None, None, MediaKind::Audio);
        job.clip = clip;
        let file = saved(&path, "aaaaaaaaaaa");
        h.record(&job, &preset(), &file).unwrap();
        first(&h)
    };
    let part = Some(Clip {
        start: 1.0,
        end: 9.0,
    });
    let id = album(&h, "Una", &[download(part).id]);
    assert_eq!(download(part).albums, [id]);
    assert_eq!(download(None).albums, [id]);
    // Whoever asks for it by its video is told too.
    let known = h.owned(&[video(None, "aaaaaaaaaaa")]).unwrap();
    assert_eq!(known[0].item.albums, [id]);
    assert_eq!(download(part).albums, [id]);
    assert_eq!(albums(&h), [("Una".into(), 1)]);
}

/// F12: Karaoke knows the albums of each song, whatever is done with the song, its entry or them.
#[test]
fn a_song_says_which_albums_it_is_in() {
    let h = History::open_in_memory().unwrap();
    let download = |id: &str| {
        let path = Path::new("/m").join(format!("{id}.mp3"));
        let job = job(1, None, None, MediaKind::Audio);
        h.record(&job, &preset(), &saved(&path, id)).unwrap();
        first(&h).id
    };
    let [one, two, alone, unsung] =
        ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc", "ddddddddddd"].map(&download);
    for id in [one, two, alone] {
        assert!(h.save_song(id, &song()).unwrap());
    }
    let sing = album(&h, "Para cantar", &[two, unsung, one]);
    let party = album(&h, "Fiesta", &[two]);
    let places = || {
        let songs = h.songs().unwrap().into_iter();
        let mut places: Vec<_> = songs.map(|song| (song.item_id, song.albums)).collect();
        places.sort();
        places
    };
    let wanted = [(one, vec![sing]), (two, vec![sing, party]), (alone, vec![])];
    assert_eq!(places(), wanted);
    // Neither preparing one again nor downloading it again takes it out.
    assert!(h.save_song(one, &song()).unwrap());
    let again = download("bbbbbbbbbbb");
    assert_ne!(again, two);
    let wanted = [
        (one, vec![sing]),
        (alone, vec![]),
        (again, vec![sing, party]),
    ];
    assert_eq!(places(), wanted);
    h.delete_album(sing).unwrap();
    let wanted = [(one, vec![]), (alone, vec![]), (again, vec![party])];
    assert_eq!(places(), wanted);
}

/// F13: whichever way it goes. The albums stay, because the person gave them their name.
#[test]
fn an_entry_leaves_its_albums() {
    let dir = tempfile::tempdir().unwrap();
    let h = History::open_in_memory().unwrap();
    let ids = [1, 2, 3].map(|n| {
        let path = dir.path().join(format!("{n}.mp4"));
        std::fs::write(&path, b"x").unwrap();
        let job = job(n, Some("Una"), path.to_str(), MediaKind::Video);
        record(&h, &job, &preset()).unwrap();
        first(&h).id
    });
    album(&h, "Todo", &ids);
    let count = |h: &History| albums(h)[0].1;
    assert_eq!(count(&h), 3);
    h.delete(ids[0]).unwrap();
    assert_eq!(count(&h), 2);
    std::fs::remove_file(dir.path().join("2.mp4")).unwrap();
    h.clear_missing().unwrap();
    assert_eq!(count(&h), 1);
    h.clear().unwrap();
    assert_eq!(albums(&h), [("Todo".into(), 0)]);
}
