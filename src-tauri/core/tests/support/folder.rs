//! The folder of a test that leaves ymd running when it ends.

use std::cell::RefCell;
use std::path::PathBuf;

thread_local! {
    static FOLDERS: RefCell<Vec<tempfile::TempDir>> = const { RefCell::new(Vec::new()) };
}

/// A new folder, deleted when the thread of the test ends. Each test has its own, and its runtime
/// goes before it. Among the variables of the test it would go too soon: a task that is about to
/// end still has the database open, and Windows does not delete an open file.
pub fn new() -> PathBuf {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_path_buf();
    FOLDERS.with_borrow_mut(|folders| folders.push(folder));
    path
}
