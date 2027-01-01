//! What `ymd-karaoke` makes of the folder of who draws a stage.

use super::data;
use crate::karaoke::skins::folder::SHEET;
use crate::karaoke::skins::{self, program, text};
use crate::model::{CmdResult, ErrorCode, VenueBox, VenueData, VenueFault, VenuePiece, VenueTrial};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// What the program calls one, when it is asked for it and when it says what is wrong with it.
pub const KIND: &str = "stage";
/// The data of a folder: that of who draws, and that of what comes out of it.
pub const DATA: &str = "stage.json";
/// Bytes of the `stage.json` that comes out.
const MADE_MAX: u64 = 8 * 1024;

/// What is wrong with a stage.
pub type Wrong = program::Wrong<VenueFault, VenuePiece>;

/// What came out of a folder.
pub struct Drawn {
    pub author: String,
    pub license: String,
    pub data: VenueData,
    /// The new sheet. It is kept only here: nobody else sees it.
    pub sheet: Vec<u8>,
}

/// `stage.json` as the program leaves it. There is nothing else in it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Made {
    name: String,
    author: String,
    license: String,
    pieces: BTreeMap<VenuePiece, VenueBox>,
}

/// What the program left in `out`, with the same limits as the stages of the gallery. May block
/// (disk).
pub fn made(out: &Path) -> CmdResult<Result<Drawn, Wrong>> {
    let odd = |what: &str| program::left(ErrorCode::VenueFailed, what);
    let sheet = out.join(SHEET);
    let weighs = std::fs::metadata(&sheet).map_err(|_| odd("no sheet"))?;
    if weighs.len() > data::SHEET_MAX {
        // The gallery does not take it either: it is for who draws to know.
        return Ok(Err(Wrong {
            fault: VenueFault::Size,
            piece: None,
        }));
    }
    let made = skins::read(&out.join(DATA), MADE_MAX).map_err(|_| odd("no data"))?;
    // What serde says of a wrong value can quote it.
    let made = serde_json::from_slice(&made);
    let Made {
        name,
        author,
        license,
        pieces,
    } = made.map_err(|e| odd(&format!("other data, at column {}", e.column())))?;
    let (Some(author), Some(license)) = (text::line(&author), text::line(&license)) else {
        return Err(odd("no author or no license"));
    };
    let data = data::checked(VenueData { name, pieces });
    let data = data.map_err(|what| odd(&format!("{what} as it cannot be")))?;
    let sheet = skins::read(&sheet, data::SHEET_MAX).map_err(|_| odd("no sheet"))?;
    if !data::is_sheet(&sheet, &data) {
        return Err(odd("what is not the sheet of those pieces"));
    }
    Ok(Ok(Drawn {
        author,
        license,
        data,
        sheet,
    }))
}

/// What the window is told of something that is wrong.
pub fn faulty(folder: String, wrong: Wrong) -> VenueTrial {
    VenueTrial {
        folder,
        venue: None,
        fault: Some(wrong.fault),
        piece: wrong.piece,
    }
}
