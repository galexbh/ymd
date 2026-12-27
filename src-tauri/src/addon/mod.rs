//! What the works of the add-ons have in common: each one is a run in a list, that uses a program of
//! its own on a file of the catalog and leaves the result next to it.

pub mod files;
pub mod media;
pub mod program;

use crate::model::{CmdResult, CommandError, ErrorCode};
use std::time::Duration;
use tokio::sync::watch;

/// How long quitting waits for yt-dlp to go and for files being replaced. A folder that doesn't
/// answer, such as one of a network drive, must not keep ymd open.
pub const SHUTDOWN_LIMIT: Duration = Duration::from_secs(5);

/// Tells a run's work that the run is no longer in the list.
#[derive(Clone)]
pub struct Gone(watch::Receiver<()>);

impl Gone {
    pub fn new(alive: watch::Receiver<()>) -> Self {
        Self(alive)
    }

    pub async fn wait(mut self) {
        while self.0.changed().await.is_ok() {}
    }
}

/// Why a run did not get to its end.
#[derive(Debug)]
pub enum Stop {
    /// Nobody wants it any more.
    Canceled,
    Failed(CommandError),
}

impl From<CommandError> for Stop {
    fn from(error: CommandError) -> Self {
        Self::Failed(error)
    }
}

pub fn changed(why: &str) -> CommandError {
    CommandError::new(ErrorCode::FileChanged, why)
}

/// Runs `f` where it may block: disk, SQLite, keychain.
pub async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> CmdResult<T> + Send + 'static,
) -> CmdResult<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(CommandError::unknown)?
}
