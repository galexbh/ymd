use super::super::{HistoryPage, HistoryQuery, Newer, Own, MIGRATIONS, SCHEMA_VERSION};
use super::{
    of_songs, Album, AlbumChoice, AlbumItemsChange, AlbumName, ErrorCode, History, ItemAlbums,
    Placed, MOST, NAME_CHARS,
};
use crate::model::{Job, JobId, MediaKind, PendingJob};
use crate::ytdlp::progress::SavedFile;
use pretty_assertions::assert_eq;
use rusqlite::{params, Connection};
use std::path::Path;
use std::time::{Duration, Instant};

fn name(text: &str) -> AlbumName {
    AlbumName::new(text).unwrap()
}

fn code<T: std::fmt::Debug>(result: anyhow::Result<T>) -> ErrorCode {
    crate::model::CommandError::from(result.unwrap_err()).code
}

/// Adds an entry, as a download leaves it.
fn entry(conn: &Connection, title: &str, thumbnail: Option<&str>) -> i64 {
    conn.execute(
        "INSERT INTO downloads
            (url, title, filepath, kind, preset_name, thumbnail, completed_at, haystack)
         VALUES ('https://example.com', ?1, '/m/' || ?1, 'audio', 'MP3', ?2, '2026-12-31', ?1)",
        params![title, thumbnail],
    )
    .unwrap();
    conn.last_insert_rowid()
}

fn put(h: &History, album: i64, items: &[i64]) {
    let change = AlbumItemsChange {
        item_ids: items.into(),
        add: vec![album],
        remove: vec![],
    };
    h.change_album_items(&change).unwrap();
}

fn page(h: &History, album: i64, search: Option<&str>, limit: u32) -> HistoryPage {
    h.query(&HistoryQuery {
        search: search.map(Into::into),
        kind: None,
        album: Some(album),
        limit,
        offset: 0,
    })
    .unwrap()
}

fn counts(h: &History) -> Vec<(String, u64)> {
    let albums = h.albums().unwrap().into_iter();
    albums.map(|album| (album.name, album.count)).collect()
}

/// F6.
#[test]
fn a_name_is_one_short_line() {
    assert_eq!(name("  Para \t cantar\n").as_str(), "Para cantar");
    let longest = "ñ".repeat(NAME_CHARS);
    assert_eq!(name(&longest).as_str(), longest);
    assert_eq!(name(&format!("{longest}o")).as_str(), longest);
    // It does not end in the space where it was cut.
    let cut = format!("{} b", "a".repeat(NAME_CHARS - 1));
    assert_eq!(name(&cut).as_str(), "a".repeat(NAME_CHARS - 1));
    for nothing in ["", " \n\t", "\u{200b}\u{202e}", "\u{200d}"] {
        let refused = AlbumName::new(nothing).unwrap_err();
        assert_eq!(refused.code, ErrorCode::AlbumNameInvalid, "{nothing:?}");
    }
}

/// S1: whoever named a playlist does not decide how the window looks.
#[test]
fn the_name_of_a_list_is_cleaned() {
    let odd = "Mix\u{202e}\u{0}\r\n de\u{2028}\u{feff} <b>Ana</b>\u{1b}[31m";
    assert_eq!(name(odd).as_str(), "Mix de <b>Ana</b> [31m");
    let endless = "lista ".repeat(50_000);
    assert!(name(&endless).as_str().chars().count() <= NAME_CHARS);
    // Some languages join their letters with these, and an emoji its pieces.
    for whole in ["می\u{200c}خواهم", "👩\u{200d}🍳 Cocina"] {
        assert_eq!(name(whole).as_str(), whole);
    }
}

/// F6.
#[test]
fn two_albums_never_share_a_name() {
    let h = History::open_in_memory().unwrap();
    let songs = h.create_album(&name("Canción")).unwrap();
    let family = h.create_album(&name("Familia")).unwrap();
    for same in ["Canción", " CANCIÓN ", "canción\n"] {
        let taken = ErrorCode::AlbumNameTaken;
        assert_eq!(code(h.create_album(&name(same))), taken, "{same:?}");
        assert_eq!(code(h.rename_album(family.id, &name(same))), taken);
    }
    // Its own name, written in another way, and one that is free again.
    h.rename_album(songs.id, &name("CANCIÓN")).unwrap();
    h.rename_album(family.id, &name("Viajes")).unwrap();
    h.create_album(&name("Familia")).unwrap();
    let names: Vec<_> = counts(&h).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["CANCIÓN", "Familia", "Viajes"]);
}

/// S3.
#[test]
fn a_change_is_whole_or_nothing() {
    let h = History::open_in_memory().unwrap();
    let [a, b] = ["a", "b"].map(|title| entry(&h.conn(), title, None));
    let [first, second] = ["Una", "Dos"].map(|text| h.create_album(&name(text)).unwrap().id);
    put(&h, first, &[a]);
    let change = |item_ids: &[i64], add: &[i64], remove: &[i64]| {
        h.change_album_items(&AlbumItemsChange {
            item_ids: item_ids.into(),
            add: add.into(),
            remove: remove.into(),
        })
    };
    let there = || [("Dos", 0), ("Una", 1)].map(|(name, count)| (name.to_string(), count));

    // An album that is gone stops all of it, also what was done before looking at it.
    let gone = second + 1;
    assert_eq!(
        code(change(&[a, b], &[second, gone], &[first])),
        ErrorCode::AlbumGone
    );
    assert_eq!(counts(&h), there());
    let many: Vec<i64> = (0..=500).collect();
    for (items, add, remove) in [
        (&*many, &[second][..], &[][..]),
        (&[a][..], &*many, &[][..]),
        (&[a][..], &[][..], &*many),
    ] {
        assert_eq!(code(change(items, add, remove)), ErrorCode::Unknown);
        assert_eq!(counts(&h), there());
    }

    // An entry that is gone is left out, and leaving an album that is gone is done already.
    change(&[a, b, 99], &[second], &[first, gone]).unwrap();
    assert_eq!(
        counts(&h),
        [("Dos", 2), ("Una", 0)].map(|(n, c)| (n.into(), c))
    );
    // Twice is the same as once, also in the same change.
    change(&[a, b, b, a], &[second, second], &[first, first]).unwrap();
    change(&[a, b], &[second], &[]).unwrap();
    let items = page(&h, second, None, 9).items;
    let albums: Vec<_> = items
        .into_iter()
        .map(|item| (item.id, item.albums))
        .collect();
    assert_eq!(albums, [(b, vec![second]), (a, vec![second])]);
    assert_eq!(
        code(h.rename_album(gone, &name("Tres"))),
        ErrorCode::AlbumGone
    );
    h.delete_album(gone).unwrap();
}

/// S3: what is selected in the window can be gone.
#[test]
fn only_what_is_there_has_albums() {
    let h = History::open_in_memory().unwrap();
    let [a, b, c] = ["a", "b", "c"].map(|title| entry(&h.conn(), title, None));
    let [first, second] = ["Una", "Dos"].map(|text| h.create_album(&name(text)).unwrap().id);
    put(&h, second, &[a, c]);
    put(&h, first, &[a]);
    h.delete(c).unwrap();
    let of = |id, albums: &[i64]| ItemAlbums {
        id,
        albums: albums.into(),
    };
    assert_eq!(
        h.albums_of(&[b, c, a, 99, -1, b]).unwrap(),
        [of(b, &[]), of(a, &[first, second]), of(b, &[])]
    );
    assert_eq!(h.albums_of(&[]).unwrap(), []);
    let most: Vec<i64> = (0..500).collect();
    assert_eq!(h.albums_of(&most).unwrap().len(), 2);
    let many: Vec<i64> = (0..=500).collect();
    assert_eq!(code(h.albums_of(&many)), ErrorCode::Unknown);
}

/// F11: a file of the person is never noted without the album that was asked for, unless it is gone.
#[test]
fn a_file_is_noted_with_its_album_or_not_at_all() {
    let h = History::open_in_memory().unwrap();
    let album = h.create_album(&name("Una")).unwrap().id;
    let own = [Own {
        filepath: "/m/mia.mp3".into(),
        title: "Mía".into(),
        kind: MediaKind::Audio,
        size: 1,
    }];
    let fails = "CREATE TRIGGER fails BEFORE INSERT ON album_items
        BEGIN SELECT RAISE(ABORT, 'no room'); END";
    h.conn().execute_batch(fails).unwrap();
    assert_eq!(code(h.add_own(&own, Some(album))), ErrorCode::Unknown);
    let all = || {
        let sql = "SELECT COUNT(*) FROM downloads";
        h.conn().query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap()
    };
    assert_eq!(all(), 0);
    let (noted, there) = h.add_own(&own, Some(album + 1)).unwrap();
    assert_eq!((noted.len(), there, all()), (1, None, 1));
    h.conn().execute_batch("DROP TRIGGER fails").unwrap();
    // It was in the catalog: now it is in the album too.
    assert_eq!(h.add_own(&own, Some(album)).unwrap().1, Some(album));
    assert_eq!(counts(&h), [("Una".to_string(), 1)]);
    assert_eq!(all(), 1);
}

/// F8 and S3: the album, the file and what the download remembers are one change.
#[test]
fn a_download_makes_its_album_with_its_file_or_not_at_all() {
    let h = History::open_in_memory().unwrap();
    let id = JobId::from_u128(1);
    let mut row = serde_json::json!({
        "id": id, "seq": 1, "url": "https://example.com", "presetId": "mp3", "title": "Mix",
        "playlistItems": [], "outputDir": "/m", "thumbnail": null, "kind": "audio",
        "createdAt": "2026-12-31T10:00:00Z", "needsSecret": false, "album": { "name": "Mix" },
    });
    let waits: PendingJob = serde_json::from_value(row.clone()).unwrap();
    h.pending_save(&waits).unwrap();
    (row["stage"], row["progress"]) = ("downloading".into(), 0.into());
    let job: Job = serde_json::from_value(row).unwrap();
    let file = SavedFile {
        path: "/m/a.mp3".into(),
        site: None,
        video_id: None,
        title: None,
        url: None,
        thumbnail: None,
    };
    let preset = crate::settings::builtin_presets().remove(0);
    let record = |asked: &AlbumChoice| h.record_in(&job, &preset, &file, Some(asked));
    let mix = AlbumChoice::Name("Mix".into());
    let waiting = || h.pending_list().unwrap().remove(0).album;

    // It fails in the last thing it does.
    let fails = "CREATE TRIGGER fails BEFORE UPDATE ON last_number
        BEGIN SELECT RAISE(ABORT, 'no room'); END";
    h.conn().execute_batch(fails).unwrap();
    record(&mix).unwrap_err();
    assert_eq!((counts(&h), waiting()), (vec![], Some(mix.clone())));
    h.conn().execute_batch("DROP TRIGGER fails").unwrap();

    let Placed::In(album) = record(&mix).unwrap() else {
        panic!("it has an album");
    };
    assert_eq!(counts(&h), [("Mix".to_string(), 1)]);
    assert_eq!(waiting(), Some(AlbumChoice::Id(album)));
    // Gone, the row does not ask for it any more.
    h.delete_album(album).unwrap();
    let gone = record(&AlbumChoice::Id(album)).unwrap();
    assert_eq!((gone, waiting()), (Placed::Nowhere, None));
    // Only a row that somebody changed has a name with nothing to read.
    let odd = record(&AlbumChoice::Name("\u{202e}".into())).unwrap();
    assert_eq!((odd, counts(&h)), (Placed::Nowhere, vec![]));
}

#[test]
fn there_is_a_limit_of_albums() {
    let h = History::open_in_memory().unwrap();
    for n in 0..MOST {
        h.create_album(&name(&format!("{n}"))).unwrap();
    }
    assert_eq!(
        code(h.create_album(&name("Uno más"))),
        ErrorCode::TooManyAlbums
    );
    let first = h.albums().unwrap().remove(0);
    h.delete_album(first.id).unwrap();
    h.create_album(&name("Uno más")).unwrap();
    assert_eq!(h.count_albums().unwrap(), 500);
}

/// With more than `MANY` they are looked for in another way, and what is found is the same.
#[test]
fn a_large_album_is_read_in_the_same_order() {
    let h = History::open_in_memory().unwrap();
    // The newest entry is not the last one that was noted.
    let all = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 1500)
         INSERT INTO downloads (url, title, filepath, kind, preset_name, completed_at, haystack)
         SELECT 'https://example.com', i, '/m/' || i, iif(i % 2, 'audio', 'video'), 'MP3',
            strftime('%Y-%m-%dT%H:%M:%fZ', '2026-01-01', '+' || (i * 7 % 100) || ' minutes'), i
         FROM n";
    h.conn().execute_batch(all).unwrap();
    // Both are there from the start: neither has to show what is of the other.
    let both = [("large", "id % 3 > 0"), ("small", "id % 3 = 0")].map(|(text, among)| {
        let id = h.create_album(&name(text)).unwrap().id;
        let put = format!("INSERT INTO album_items SELECT {id}, id FROM downloads WHERE {among}");
        h.conn().execute_batch(&put).unwrap();
        (text, among, id)
    });
    for (name, among, id) in both {
        for (search, kind) in [(None, None), (Some("1"), Some(MediaKind::Video))] {
            let found = format!(
                "SELECT id FROM downloads WHERE {among} {} ORDER BY completed_at DESC, id DESC",
                search.map_or("", |_| "AND haystack LIKE '%1%' AND kind = 'video'")
            );
            let conn = h.conn();
            let mut stmt = conn.prepare(&found).unwrap();
            let ids = stmt.query_map([], |r| r.get(0)).unwrap();
            let ids: Vec<i64> = ids.collect::<Result<_, _>>().unwrap();
            drop(stmt);
            drop(conn);
            let mut read = Vec::new();
            while read.len() < ids.len() {
                let query = HistoryQuery {
                    search: search.map(Into::into),
                    kind,
                    album: Some(id),
                    limit: 90,
                    offset: u32::try_from(read.len()).unwrap(),
                };
                let page = h.query(&query).unwrap();
                assert_eq!(page.total, ids.len() as u64, "{name} {search:?}");
                assert!(!page.items.is_empty());
                read.extend(page.items.into_iter().map(|item| item.id));
            }
            assert_eq!(read, ids, "{name} {search:?}");
        }
    }
}

/// F1: that of the newest of its entries that has one.
#[test]
fn the_cover_is_the_newest_there_is() {
    let h = History::open_in_memory().unwrap();
    let album = h.create_album(&name("Una")).unwrap();
    let items = [Some("1.jpg"), Some("2.jpg"), None].map(|cover| entry(&h.conn(), "a", cover));
    let other = entry(&h.conn(), "b", Some("other.jpg"));
    let cover = || h.albums().unwrap().remove(0).cover;
    assert_eq!(cover(), None);
    put(&h, album.id, &items);
    assert_eq!(cover().as_deref(), Some("2.jpg"));
    h.delete(items[1]).unwrap();
    assert_eq!(cover().as_deref(), Some("1.jpg"));
    put(&h, album.id, &[other]);
    let with_other = Album {
        count: 3,
        cover: Some("other.jpg".into()),
        ..album
    };
    assert_eq!(h.albums().unwrap(), [with_other]);
}

/// S4: who has nothing to write in a log cannot write a name there.
#[test]
fn it_writes_in_no_log() {
    let source = include_str!("../albums.rs");
    assert!(!source.contains("log::") && !source.contains("tracing"));
}

/// The catalog as ymd 0.23 leaves it, with something of everything.
fn catalog_of_0_23(path: &Path) -> Connection {
    let conn = Connection::open(path).unwrap();
    for sql in &MIGRATIONS[..9] {
        conn.execute_batch(sql).unwrap();
    }
    let songs = entry(&conn, "Una", Some("una.jpg"));
    entry(&conn, "Dos", None);
    let [folder, job] = [1, 2].map(|n| JobId::from_u128(n).to_string());
    conn.execute(
        "INSERT INTO songs (item_id, folder, ms, source, marks, lines, prepared_at, best)
         VALUES (?1, ?2, 1000, 'pasted', 'lines', '[]', '2026-12-31', '{}')",
        params![songs, folder],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO pending_jobs
            (id, seq, url, preset_id, output_dir, kind, created_at, clip_start, clip_end)
         VALUES (?1, 12, 'https://example.com/b', 'best', '/m', 'video', '2026-12-31', 1, 2)",
        [job],
    )
    .unwrap();
    conn.execute_batch("UPDATE last_number SET seq = 11; PRAGMA user_version = 9;")
        .unwrap();
    conn
}

fn is_whole(h: &History) {
    assert_eq!(h.schema_version().unwrap(), SCHEMA_VERSION);
    let all = HistoryQuery {
        search: None,
        kind: Some(MediaKind::Audio),
        album: None,
        limit: 9,
        offset: 0,
    };
    let page = h.query(&all).unwrap();
    let titles: Vec<_> = page.items.iter().map(|i| (&*i.title, &*i.albums)).collect();
    assert_eq!(titles, [("Dos", &[][..]), ("Una", &[][..])]);
    assert_eq!(h.songs().unwrap()[0].title, "Una");
    let pending = h.pending_list().unwrap();
    assert_eq!((pending[0].seq, pending[0].clip.unwrap().end), (12, 2.0));
    assert_eq!(h.max_seq_hint(), 12);
    assert_eq!(h.albums().unwrap(), []);
}

#[test]
fn migrates_a_v9_database_and_keeps_everything() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    drop(catalog_of_0_23(&path));
    let h = History::open(&path).unwrap();
    is_whole(&h);
    let album = h.create_album(&name("Para cantar")).unwrap();
    put(&h, album.id, &[1, 2]);
    drop(h);
    // The next time there is nothing to do.
    let h = History::open(&path).unwrap();
    assert_eq!(counts(&h), [("Para cantar".to_string(), 2)]);
    assert_eq!(page(&h, album.id, None, 9).total, 2);
}

/// If a step fails, the catalog is the one there was: nothing of the new version is left, and no
/// other catalog takes its place.
#[test]
fn a_migration_that_fails_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    // It comes after the first table: that one was made already.
    let in_the_way = "CREATE TABLE album_items (x)";
    catalog_of_0_23(&path).execute_batch(in_the_way).unwrap();
    let why = History::open_or_begin_again(&path).err().unwrap();
    assert!(
        format!("{why:#}").contains("history migration v10"),
        "{why:#}"
    );
    assert!(why.downcast_ref::<Newer>().is_none());

    let conn = Connection::open(&path).unwrap();
    let number = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(number("PRAGMA user_version"), 9);
    let left = "SELECT COUNT(*) FROM sqlite_master WHERE name LIKE '%album%'";
    assert_eq!(number(left), 1, "only what was in the way");
    let columns = "SELECT COUNT(*) FROM pragma_table_info('pending_jobs') WHERE name LIKE 'album%'";
    assert_eq!(number(columns), 0);
    let aside = std::fs::read_dir(dir.path()).unwrap();
    let aside = aside.filter(|file| {
        let name = file.as_ref().unwrap().file_name();
        !name.to_string_lossy().starts_with("history.sqlite3")
    });
    assert_eq!(aside.count(), 0);
    conn.execute_batch("DROP TABLE album_items").unwrap();
    drop(conn);
    is_whole(&History::open_or_begin_again(&path).unwrap());
}

/// The limits of the spec, with a large catalog: 20 000 files, 300 albums, one of them with 5000
/// files, and 45 000 places in all. It takes what the computer takes, so it is run by hand:
/// `cargo test -p ymd-core --release albums_answer_in_time -- --ignored --nocapture`.
#[test]
#[ignore = "it measures times"]
fn albums_answer_in_time() {
    let dir = tempfile::tempdir().unwrap();
    let h = History::open(&dir.path().join("history.sqlite3")).unwrap();
    let batch = |sql: &str| h.conn().execute_batch(sql).unwrap();
    batch(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 20000)
         INSERT INTO downloads
            (url, title, filepath, kind, preset_name, thumbnail, completed_at, haystack)
         SELECT 'https://www.youtube.com/watch?v=' || i, 'Un título de los de siempre ' || i,
            'C:/Users/ana/Videos/Un título de los de siempre ' || i || '.mp4',
            iif(i % 3, 'video', 'audio'), 'MP4 1080p', iif(i % 7, 'https://i/' || i || '.jpg', NULL),
            strftime('%Y-%m-%dT%H:%M:%fZ', '2024-01-01', '+' || i || ' minutes'),
            'un título de los de siempre ' || i || ' c:/users/ana/videos/ https://www.youtube.com/'
         FROM n",
    );
    for n in 0..300 {
        h.create_album(&name(&format!("Álbum {n}"))).unwrap();
    }
    batch(
        "INSERT INTO album_items SELECT 1, id FROM downloads WHERE id % 4 = 0;
         INSERT OR IGNORE INTO album_items
            SELECT albums.id, 1 + (albums.id * 7919 + n.id * 104729) % 20000
            FROM albums JOIN downloads AS n ON n.id <= 134 WHERE albums.id > 1",
    );
    let places = "SELECT COUNT(*) FROM album_items";
    let places: i64 = h.conn().query_row(places, [], |r| r.get(0)).unwrap();
    assert!((44_000..46_000).contains(&places), "{places}");
    let all = usize::try_from(places).unwrap();
    let few = h.create_album(&name("Dos")).unwrap().id;
    put(&h, few, &[1, 2]);

    // The median of 15.
    let time = |what: &str, most: u64, run: &dyn Fn()| {
        let mut times: Vec<_> = (0..15)
            .map(|_| {
                let began = Instant::now();
                run();
                began.elapsed()
            })
            .collect();
        times.sort();
        println!("{what}: {:.1} ms", times[7].as_secs_f64() * 1000.0);
        assert!(times[7] < Duration::from_millis(most), "{what}");
    };
    time("the albums", 50, &|| {
        assert_eq!(h.albums().unwrap().len(), 301);
    });
    time("a page of one with 5000", 10, &|| {
        assert_eq!(page(&h, 1, None, 20).total, 5000);
    });
    time("a page of one with 2", 10, &|| {
        assert_eq!(page(&h, few, None, 20).total, 2);
    });
    time("looking for something in one with 5000", 10, &|| {
        assert_eq!(page(&h, 1, Some("siempre 1996"), 20).total, 4);
    });
    let everything = HistoryQuery {
        search: None,
        kind: None,
        album: None,
        limit: 20,
        offset: 0,
    };
    time("a page of the whole catalog", 10, &|| {
        assert_eq!(h.query(&everything).unwrap().total, 20_000);
    });
    let items: Vec<i64> = (1..=500).collect();
    time("putting 500 in an album and taking them out", 50, &|| {
        put(&h, few, &items);
        let item_ids = items.clone();
        let (add, remove) = (vec![], vec![few]);
        h.change_album_items(&AlbumItemsChange {
            item_ids,
            add,
            remove,
        })
        .unwrap();
    });
    time("the albums of 500 that are selected", 10, &|| {
        assert_eq!(h.albums_of(&items).unwrap().len(), 500);
    });
    // Every file is a song. The query of each one is not here: ymd also looks for its file.
    batch(
        "INSERT INTO songs (item_id, folder, ms, source, marks, reviewed, lines, prepared_at)
         SELECT id, 'x' || id, 1000, 'written', 'lines', 1, '[]', completed_at FROM downloads",
    );
    time("the albums of 20 000 songs", 50, &|| {
        let songs = of_songs(&h.conn()).unwrap();
        assert_eq!(songs.values().map(Vec::len).sum::<usize>(), all);
    });
    // Nobody has a cover: they are all looked at. It is the catalog of who only adds files.
    batch("UPDATE downloads SET thumbnail = NULL");
    time("the albums without a cover", 50, &|| {
        assert!(h.albums().unwrap().iter().all(|a| a.cover.is_none()));
    });
    let began = Instant::now();
    h.delete_album(1).unwrap();
    println!("deleting the one with 5000: {:?}", began.elapsed());
    assert!(began.elapsed() < Duration::from_millis(50));
    assert_eq!(h.query(&everything).unwrap().total, 20_000);
}
