//! What the works of the add-ons have in common: each one is a run in a list, that uses a program of
//! its own on a file of the catalog and leaves the result next to it.

pub mod files;
pub mod media;
pub mod program;
pub mod runs;

use crate::model::{CmdResult, CommandError, ErrorCode};
use std::future::Future;
use std::pin::Pin;
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// How long quitting waits for yt-dlp to go and for files being replaced. A folder that doesn't
/// answer, such as one of a network drive, must not keep ymd open.
pub const SHUTDOWN_LIMIT: Duration = Duration::from_secs(5);

/// Before this much work, how fast it goes says little.
const ETA_AFTER: Duration = Duration::from_secs(2);

/// What takes its time.
pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// How far a work is, to tell no more than what a person would notice.
#[derive(Default)]
pub struct Meter {
    began: Option<Instant>,
    shown: Option<(f64, Option<u64>)>,
}

impl Meter {
    /// With `done` of it done, from 0 to 1: the same to the hundredth and the seconds that are
    /// left, once there is a way to tell. Nothing if it is what it said last.
    pub fn at(&mut self, done: f64) -> Option<(f64, Option<u64>)> {
        let took = self.began.get_or_insert_with(Instant::now).elapsed();
        let eta = (done > 0.0 && took >= ETA_AFTER)
            .then(|| (took.as_secs_f64() * (1.0 - done) / done).ceil() as u64);
        let now = ((done * 100.0).floor() / 100.0, eta);
        (self.shown.replace(now) != Some(now)).then_some(now)
    }
}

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

/// Whether `work` waits for a thread where it may block, instead of taking the one it is in.
#[cfg(test)]
pub fn waits_for_a_thread(work: impl std::future::Future) -> bool {
    use futures_util::FutureExt;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    let (free, busy) = std::sync::mpsc::channel::<()>();
    runtime.block_on(async {
        // The only one there is.
        tokio::task::spawn_blocking(move || busy.recv());
        let waits = work.now_or_never().is_none();
        drop(free);
        waits
    })
}
