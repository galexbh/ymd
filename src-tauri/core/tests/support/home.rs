//! A folder in the home of whoever runs the tests: what ymd says of it must not tell whose it is.

use std::path::Path;

/// On Windows the temporary folder of a person is in their home. The one of the tests may not be:
/// CI puts it in a faster disk.
pub fn folder() -> tempfile::TempDir {
    match std::env::var_os("LOCALAPPDATA") {
        Some(local) if cfg!(windows) => tempfile::tempdir_in(Path::new(&local).join("Temp")),
        _ => tempfile::tempdir(),
    }
    .unwrap()
}
