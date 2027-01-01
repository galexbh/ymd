//! What somebody draws for Karaoke, a character or a stage. It is tried again and again while it is
//! being painted: from the second time on, ymd knows which folder it is.

use super::App;
use crate::model::{CharacterTrial, CmdResult, VenueTrial};
use std::future::Future;
use std::path::PathBuf;

/// The `last` folder, to try it `again`, or the one that `ask` brings. `ask` gets the last one, to
/// begin there.
async fn last_or<A>(
    last: Option<PathBuf>,
    again: bool,
    ask: impl FnOnce(Option<PathBuf>) -> A,
) -> CmdResult<Option<PathBuf>>
where
    A: Future<Output = CmdResult<Option<PathBuf>>>,
{
    match last {
        Some(folder) if again => Ok(Some(folder)),
        last => ask(last).await,
    }
}

impl App {
    /// «Probar» a character: the folder that `ask` brings, or `again` the one there is. `None` if it
    /// brings nothing.
    pub async fn try_character<A>(
        &self,
        again: bool,
        ask: impl FnOnce(Option<PathBuf>) -> A,
    ) -> CmdResult<Option<CharacterTrial>>
    where
        A: Future<Output = CmdResult<Option<PathBuf>>>,
    {
        match last_or(self.characters.folder(), again, ask).await? {
            Some(folder) => self.characters.try_out(folder).await.map(Some),
            None => Ok(None),
        }
    }

    /// The same, with a stage.
    pub async fn try_venue<A>(
        &self,
        again: bool,
        ask: impl FnOnce(Option<PathBuf>) -> A,
    ) -> CmdResult<Option<VenueTrial>>
    where
        A: Future<Output = CmdResult<Option<PathBuf>>>,
    {
        match last_or(self.venues.folder(), again, ask).await? {
            Some(folder) => self.venues.try_out(folder).await.map(Some),
            None => Ok(None),
        }
    }
}
