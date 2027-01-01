//! The folder of who draws: a name for it that is free, what there is to paint, and what to do in the
//! language of ymd.

use super::not_made;
use super::program::Seat;
use crate::addon::blocking;
use crate::model::{CmdResult, ErrorCode};
use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

/// What is painted, in the folder of who draws and in the one of what comes out of it.
pub const SHEET: &str = "sheet.png";
/// The one with the cells, that goes below what is painted.
pub const GUIDE: &str = "guide.png";
pub const README: &str = "README.txt";
/// How many names are tried.
const NAMES: usize = 1000;

/// What the folder is called and what its text says, in a language.
pub struct Words {
    pub name: &'static str,
    pub readme: &'static str,
}

/// What somebody gets to draw something of a kind.
pub struct Kit {
    /// What the program is asked for.
    pub order: &'static str,
    /// The name of the file with its data.
    pub data: &'static str,
    pub english: Words,
    pub spanish: Words,
    /// The error of one that cannot be made.
    pub code: ErrorCode,
}

impl Kit {
    fn words(&self, english: bool) -> &Words {
        match english {
            true => &self.english,
            false => &self.spanish,
        }
    }

    /// Makes one inside `place`. Nothing stays of one that could not be filled.
    pub async fn make(
        &'static self,
        seat: &Seat<'_>,
        place: PathBuf,
        english: bool,
    ) -> CmdResult<PathBuf> {
        let not_made = |e| not_made(self.code, &e);
        let made = blocking(move || self.create(&place, english).map_err(not_made)).await?;
        let left = seat.leave(self.order, &made).await;
        blocking(move || {
            let explained = left.and_then(|()| self.explain(&made, english).map_err(not_made));
            explained.inspect_err(|_| self.take_back(&made))?;
            Ok(made)
        })
        .await
    }

    /// Creates a folder inside `place`, with a name that nothing has. May block (disk), as the next
    /// two.
    pub fn create(&self, place: &Path, english: bool) -> io::Result<PathBuf> {
        let name = self.words(english).name;
        for n in 1..=NAMES {
            let folder = place.join(match n {
                1 => name.to_owned(),
                n => format!("{name} {n}"),
            });
            match std::fs::create_dir(&folder) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                made => return made.map(|()| folder),
            }
        }
        Err(ErrorKind::AlreadyExists.into())
    }

    /// Leaves what to do next to what there is to paint.
    pub fn explain(&self, folder: &Path, english: bool) -> io::Result<()> {
        let text = self.words(english).readme;
        File::create_new(folder.join(README))?.write_all(text.as_bytes())
    }

    /// Takes back a folder that could not be filled. Only what goes in one: anything else stays, and
    /// the folder with it.
    pub fn take_back(&self, folder: &Path) {
        for name in [SHEET, GUIDE, self.data, README] {
            match crate::tmp::while_in_use(|| std::fs::remove_file(folder.join(name))) {
                Err(e) if e.kind() != ErrorKind::NotFound => {
                    log::warn!("karaoke: a file to draw stays: {}", e.kind());
                }
                // Some did not get to be there.
                _ => {}
            }
        }
        if let Err(e) = std::fs::remove_dir(folder) {
            log::warn!("karaoke: a folder stays half made: {}", e.kind());
        }
    }
}
