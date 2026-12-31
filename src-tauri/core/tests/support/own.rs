use std::path::Path;

/// Leaves an entry of the catalog in `db` like the one of a file of the person: without anything
/// that only a download has.
pub fn own(db: &Path, id: i64) {
    let changed = rusqlite::Connection::open(db).unwrap().execute(
        "UPDATE downloads SET url = '', preset_name = '', preset_id = NULL, seq = NULL, \
         extractor = NULL, video_id = NULL, thumbnail = NULL WHERE id = ?1",
        [id],
    );
    assert_eq!(changed.unwrap(), 1);
}
