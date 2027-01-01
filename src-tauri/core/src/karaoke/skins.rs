//! What others draw for Karaoke comes from one gallery, be it who sings ([`super::characters`]) or
//! where ([`super::venues`]). Here is only what both do in the same way:
//!
//! - its lists are signed ([`signed`]), with the same key;
//! - what is downloaded is what the list says, or nothing ([`fetch`]);
//! - a name can be of any script, and nothing in it is hidden ([`text`]).

pub mod fetch;
pub mod signed;
pub mod text;

use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::path::Path;

/// The id of the one that is being tried. None of the gallery can have it.
pub const MINE: &str = "mine";
/// The longest id.
const ID_CHARS: usize = 40;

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
