//! What is drawn for Karaoke: who sings ([`super::characters`]) and where ([`super::venues`]), that come
//! from one gallery, and what comes with its program ([`super::included`]). Here is only what they do
//! in the same way:
//!
//! - they see the outside world through one port ([`SkinEnv`]);
//! - `ymd-karaoke` works for each one, one thing at a time ([`program`]);
//! - who draws gets a folder ([`folder`]), and what was downloaded is on a shelf ([`shelf`]);
//! - its lists are signed ([`signed`]), with the same key;
//! - what is downloaded is what the list says, or nothing ([`fetch`]);
//! - a name can be of any script, and nothing in it is hidden ([`text`]).

pub mod fetch;
pub mod folder;
pub mod program;
pub mod shelf;
pub mod signed;
pub mod text;

use crate::addon::Later;
use crate::deps::karaoke::Karaoke as Program;
use crate::model::{CmdResult, CommandError, ErrorCode};
use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The id of the one that is being tried. None of the gallery can have it.
pub const MINE: &str = "mine";
/// The longest id.
const ID_CHARS: usize = 40;

/// Everything the drawings need from the outside world; faked in tests.
pub trait SkinEnv: Send + Sync + 'static {
    /// The program that has those of Karaoke inside, and that reads what somebody drew.
    fn karaoke(&self) -> Later<'_, Program>;
    /// Whether ymd speaks English now.
    fn english(&self) -> bool;
    fn tmp_dir(&self) -> PathBuf;
    /// Where the characters that were downloaded are.
    fn characters_dir(&self) -> PathBuf;
    /// Where the stages that were downloaded are.
    fn venues_dir(&self) -> PathBuf;
    /// Where the gallery is.
    fn gallery(&self) -> &str {
        fetch::GALLERY
    }
    /// Who signs its lists. Without a key there is no gallery.
    fn gallery_key(&self) -> Option<&str> {
        fetch::GALLERY_KEY
    }
    /// Opens a page in the browser. May block, as the next two.
    fn open_page(&self, page: &str) -> CmdResult<()>;
    fn open_folder(&self, folder: &Path) -> CmdResult<()>;
    /// Shows a file in the folder it is in.
    fn show_file(&self, file: &Path) -> CmdResult<()>;
    /// Ends when the program has had its time ([`program::LIMIT`]), since this begins to be waited for.
    fn time_is_up(&self) -> Later<'_, ()> {
        // Made beforehand, it would also count what the system takes to start the program.
        Box::pin(async { tokio::time::sleep(program::LIMIT).await })
    }
}

/// Why a folder could not be made in the place that somebody chose. `code` is for what has no name.
fn not_made(code: ErrorCode, e: &io::Error) -> CommandError {
    let code = match e.kind() {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => ErrorCode::FolderNotWritable,
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => ErrorCode::DiskFull,
        _ => code,
    };
    CommandError::new(code, format!("the folder cannot be made: {e}"))
}

pub fn locked<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether it can be the id of one of the gallery: lower case letters, numbers and hyphens, and at
/// the end the number of its proposal. It is the name of its files.
pub fn is_id(id: &str) -> bool {
    let known = |b: u8| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-');
    let named = |(name, number): (&str, &str)| {
        !name.is_empty()
            && !name.starts_with('-')
            && !number.is_empty()
            && number.bytes().all(|b| b.is_ascii_digit())
    };
    id.len() <= ID_CHARS && id.bytes().all(known) && id.rsplit_once('-').is_some_and(named)
}

/// What `file` has, unless it has more than `most` bytes. May block (disk).
pub fn read(file: &Path, most: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(file)?.take(most + 1).read_to_end(&mut bytes)?;
    match bytes.len() as u64 > most {
        true => Err(ErrorKind::FileTooLarge.into()),
        false => Ok(bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_a_name_for_a_file() {
        let long = format!("{}-1", "a".repeat(ID_CHARS - 2));
        for id in ["xolo-1", "la-luna-2-30", "3-4", long.as_str()] {
            assert!(is_id(id), "{id}");
        }
        let long = format!("a{long}");
        for id in [
            "", "-1", "xolo", "xolo-", "xolo-a", "--1", "Xolo-1", "ñu-1", "../a-1", "a/b-1",
            "a b-1", "a.png-1", "com1", MINE, "kiri", "amate", &long,
        ] {
            assert!(!is_id(id), "{id}");
        }
    }
}
