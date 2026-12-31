//! The fake program under the name of another one, where ymd looks for it.

use std::path::Path;

const FAKE: &str = env!("CARGO_BIN_EXE_fake-ytdlp");

/// Linux runs no program that somebody has open to write in it. While a test makes a copy, another one
/// that starts anything has that file open too, for a moment. So it is the same file with one more name:
/// nobody writes in it. Windows has no such rule, and there it deletes no name of a file that runs, so
/// each test has its own copy.
pub fn put(program: &Path) {
    if cfg!(windows) || std::fs::hard_link(FAKE, program).is_err() {
        std::fs::copy(FAKE, program).unwrap();
    }
}
