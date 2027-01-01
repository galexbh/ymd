//! Runs `ymd-karaoke` for who draws a character: `template` leaves what there is to paint, and
//! `character` makes a new sheet out of what was painted. `docs/specs/personajes.md` describes the
//! conversation.
//!
//! What somebody painted is never opened here: that program, apart from ymd and for as long as its
//! limit, says what is wrong with it or leaves a sheet with nothing else of the original file.

use super::data;
use crate::addon::program::{self, Failure, Lines, Silence, PROTOCOL};
use crate::karaoke::skins::{self, text};
use crate::model::{
    CharacterData, CharacterFault, CharacterPiece, CharacterTrial, CommandError, ErrorCode,
};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value;
use std::future::Future;
use std::path::Path;
use std::time::Duration;
use tokio::process::{ChildStdout, Command};

const NAME: &str = "the karaoke program";
/// The files of a folder: that of who draws, and that of what comes out of it.
pub const SHEET: &str = "sheet.png";
pub const DATA: &str = "character.json";
/// The one with the cells, that goes below what is painted.
pub const GUIDE: &str = "guide.png";
/// Bytes of the `character.json` of who draws, and of the one that comes out.
pub const DATA_MAX: u64 = 8 * 1024;
const MADE_MAX: u64 = 64 * 1024;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Said {
    Ready {
        protocol: u32,
    },
    Done,
    Error {
        kind: String,
        #[serde(default)]
        why: Option<String>,
        #[serde(default)]
        piece: Option<String>,
        #[serde(default)]
        detail: String,
    },
    /// Something a later version adds.
    #[serde(other)]
    Other,
}

/// What is wrong with a character, and in which piece if it is of only one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wrong {
    pub fault: CharacterFault,
    pub piece: Option<CharacterPiece>,
}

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

fn failed(why: &str) -> Failure {
    Failure::Failed(format!("{NAME} {why}"))
}

/// The one of ymd with the name that the program says, if there is one.
fn known<T: DeserializeOwned>(name: Option<String>) -> Option<T> {
    serde_json::from_value(Value::String(name?)).ok()
}

/// Reads the program until it says how it ended. What is wrong with the character goes to `wrong`.
async fn listen(out: ChildStdout, wrong: &mut Option<Wrong>) -> Result<Option<()>, Failure> {
    // The limit is that of all of it.
    let mut lines = Lines::new(out, Duration::MAX);
    let mut ready = false;
    loop {
        match lines.next::<Said>().await {
            Ok(Said::Ready { protocol }) if protocol != PROTOCOL => {
                return Err(failed(&format!("speaks protocol {protocol}")));
            }
            Ok(Said::Ready { .. }) => ready = true,
            Ok(Said::Done) if !ready => return Err(failed("did not say that it started")),
            Ok(Said::Done) => return Ok(Some(())),
            Ok(Said::Error {
                kind,
                why,
                piece,
                detail,
            }) => {
                let detail = program::detail(&format!("{kind}: {detail}"));
                let fault = why.filter(|_| kind == "character");
                *wrong = known(fault).map(|fault| Wrong {
                    fault,
                    piece: known(piece),
                });
                return Err(match kind.as_str() {
                    "disk" => {
                        Failure::Stopped(CommandError::new(ErrorCode::DiskFull, detail).into())
                    }
                    _ => Failure::Failed(detail),
                });
            }
            Ok(Said::Other) => {}
            Err(Silence::Over) => return Ok(None),
            Err(Silence::TooLong) => return Err(failed("stopped answering")),
            Err(Silence::Senseless(why)) => return Err(failed(&why)),
        }
    }
}

/// Runs it, and closes it if when `limit` ends it has not said how it ended, whatever it does meanwhile.
/// It is gone when this ends: nothing holds its files nor the folder where it worked.
async fn run(
    mut command: Command,
    limit: impl Future<Output = ()>,
    wrong: &mut Option<Wrong>,
    cancel: impl Future<Output = ()>,
) -> Result<(), Failure> {
    let heard = |out| async move {
        tokio::select! {
            // If it ends just in time, it ended.
            biased;
            ended = listen(out, wrong) => ended,
            () = limit => Err(failed("took too long")),
        }
    };
    program::run(NAME, &mut command, heard, cancel).await
}

/// Leaves in `out`, a folder that is there and has nothing, what there is to paint.
pub async fn template(
    exe: &Path,
    out: &Path,
    limit: impl Future<Output = ()>,
    cancel: impl Future<Output = ()>,
) -> Result<(), Failure> {
    let mut command = crate::process::command(exe);
    command
        .args(["template", "--protocol", "1", "--out"])
        .arg(out);
    run(command, limit, &mut None, cancel).await
}

/// Makes a sheet in `out`, a folder that is there and has nothing, out of the folder of who draws, or
/// says what is wrong with it.
pub async fn clean(
    exe: &Path,
    folder: &Path,
    out: &Path,
    limit: impl Future<Output = ()>,
    cancel: impl Future<Output = ()>,
) -> Result<Result<(), Wrong>, Failure> {
    let mut command = crate::process::command(exe);
    command.args(["character", "--protocol", "1", "--in"]);
    command.arg(folder).arg("--out").arg(out);
    let mut wrong = None;
    let ended = run(command, limit, &mut wrong, cancel).await;
    match wrong {
        Some(wrong) => Ok(Err(wrong)),
        None => ended.map(Ok),
    }
}

/// What the program left in `out`, with the same limits as the characters of the gallery. May block
/// (disk).
pub fn made(out: &Path) -> Result<Result<Drawn, Wrong>, Failure> {
    let odd = |what: &str| failed(&format!("left {what}"));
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
