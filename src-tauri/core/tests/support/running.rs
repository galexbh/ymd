//! Asks whether the fakes that note their pid still run (see `note_pid` in `fake_ytdlp.rs`).

use std::fs::{File, TryLockError};
use std::path::Path;

/// Whether one of those that added their pid to `file` is still there.
pub fn is_running(file: &Path) -> bool {
    let pids = std::fs::read_to_string(file).unwrap();
    pids.lines().any(|pid| {
        let held = File::open(format!("{}.{pid}", file.display())).unwrap();
        match held.try_lock() {
            Ok(()) => false,
            Err(TryLockError::WouldBlock) => true,
            Err(TryLockError::Error(e)) => panic!("{pid}: {e}"),
        }
    })
}
