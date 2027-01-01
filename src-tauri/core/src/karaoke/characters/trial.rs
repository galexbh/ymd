//! What `ymd-karaoke` makes of the folder of who draws a character. `docs/specs/personajes.md` describes
//! it.

use super::data;
use crate::karaoke::skins::folder::SHEET;
use crate::karaoke::skins::{self, program, text};
use crate::model::{
    CharacterData, CharacterFault, CharacterPiece, CharacterTrial, CmdResult, ErrorCode,
};
use serde::Deserialize;
use std::path::Path;

/// What the program calls one, when it is asked for it and when it says what is wrong with it.
pub const KIND: &str = "character";
/// The data of a folder: that of who draws, and that of what comes out of it.
pub const DATA: &str = "character.json";
/// Bytes of the `character.json` of who draws, and of the one that comes out.
pub const DATA_MAX: u64 = 8 * 1024;
const MADE_MAX: u64 = 64 * 1024;

/// What is wrong with a character.
pub type Wrong = program::Wrong<CharacterFault, CharacterPiece>;

/// What came out of a folder.
pub struct Drawn {
    pub author: String,
    pub license: String,
    pub data: CharacterData,
    /// The new sheet. It is kept only here: nobody else sees it.
    pub sheet: Vec<u8>,
}

/// `character.json` as the program leaves it.
#[derive(Deserialize)]
struct Made {
    author: String,
    license: String,
    #[serde(flatten)]
    data: CharacterData,
}

/// What the program left in `out`, with the same limits as the characters of the gallery. May block
/// (disk).
pub fn made(out: &Path) -> CmdResult<Result<Drawn, Wrong>> {
    let odd = |what: &str| program::left(ErrorCode::CharacterFailed, what);
    let sheet = out.join(SHEET);
    let weighs = std::fs::metadata(&sheet).map_err(|_| odd("no sheet"))?;
    if weighs.len() > data::SHEET_MAX {
        // The gallery does not take it either: it is for who draws to know.
        return Ok(Err(Wrong {
            fault: CharacterFault::Size,
            piece: None,
        }));
    }
    let sheet = skins::read(&sheet, data::SHEET_MAX).map_err(|_| odd("no sheet"))?;
    if !data::is_sheet(&sheet) {
        return Err(odd("what is not a sheet"));
    }
    let made = skins::read(&out.join(DATA), MADE_MAX).map_err(|_| odd("no data"))?;
    // What serde says of a wrong value can quote it.
    let made = serde_json::from_slice(&made);
    let Made {
        author,
        license,
        data,
    } = made.map_err(|e| odd(&format!("other data, at column {}", e.column())))?;
    let (Some(author), Some(license)) = (text::line(&author), text::line(&license)) else {
        return Err(odd("no author or no license"));
    };
    let data = data::checked(data).map_err(|what| odd(&format!("{what} as it cannot be")))?;
    Ok(Ok(Drawn {
        author,
        license,
        data,
        sheet,
    }))
}

/// What the window is told of something that is wrong.
pub fn faulty(folder: String, wrong: Wrong) -> CharacterTrial {
    CharacterTrial {
        folder,
        character: None,
        fault: Some(wrong.fault),
        piece: wrong.piece,
    }
}
