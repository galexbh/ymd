//! ymd without its window: what the commands ask for, and the rules they follow.
//!
//! - [`Core`] is what everything shares: folders, settings, tools, catalog and accounts. It is
//!   the real side of the `JobEnv`, `TranscriptEnv`, `SeparateEnv`, `KaraokeEnv`, `SkinEnv`,
//!   `TelegramEnv`, `CloudEnv` and `RoomsEnv` ports.
//! - [`App`] has the queue, the add-ons, Telegram and the rooms on top of it. Its methods are the
//!   use cases, by subject: [`accounts`], [`catalog`], [`diagnostics`], [`drawn`], [`own`],
//!   [`queue`], [`settings`], [`start`] and [`tools`].
//! - [`remove_all`] is what is left to do without any of it: removing ymd.
//! - What only a window can do goes through [`Shell`]. The commands of the app receive,
//!   call a method of these and answer: a rule there could not be tested without a window.

pub mod accounts;
pub mod catalog;
pub mod core;
pub mod diagnostics;
pub mod drawn;
pub mod own;
pub mod queue;
pub mod remove_all;
pub mod rooms;
pub mod settings;
pub mod shell;
pub mod start;
pub mod tools;

pub use self::core::Core;
pub use shell::{Event, Shell};
pub use start::Folders;

use self::core::Works;
use crate::jobs::JobManager;
use crate::karaoke::characters::Characters;
use crate::karaoke::included::Included;
use crate::karaoke::venues::Venues;
use crate::karaoke::Karaoke;
use crate::model::{CmdResult, CommandError};
use crate::rooms::cloud::Cloud;
use crate::rooms::Rooms;
use crate::separate::Separations;
use crate::telegram::Telegram;
use crate::transcribe::Transcripts;
use std::sync::Arc;

pub struct App {
    pub core: Arc<Core>,
    pub jobs: Arc<JobManager>,
    pub transcripts: Arc<Transcripts>,
    pub separations: Arc<Separations>,
    pub karaoke: Arc<Karaoke>,
    pub characters: Arc<Characters>,
    pub venues: Arc<Venues>,
    /// The drawings that come with Karaoke.
    pub included: Arc<Included>,
    pub telegram: Arc<Telegram>,
    /// The server of the rooms of the person.
    pub cloud: Arc<Cloud>,
    pub rooms: Arc<Rooms>,
    dropped: own::Dropped,
}

impl App {
    pub fn new(core: Core) -> Arc<Self> {
        Self::with_telegram(core, |core| Telegram::new(core))
    }

    /// For tests: the real one talks to Telegram.
    pub fn with_telegram(
        core: Core,
        telegram: impl FnOnce(Arc<Core>) -> Arc<Telegram>,
    ) -> Arc<Self> {
        let core = Arc::new(core);
        // What the add-ons do is heavy, so it goes one at a time.
        let turn = Arc::new(tokio::sync::Semaphore::new(1));
        let transcripts = Transcripts::new(core.clone(), Arc::clone(&turn));
        let separations = Separations::new(core.clone(), Arc::clone(&turn));
        let karaoke = Karaoke::new(core.clone(), turn);
        let characters = Characters::new(core.clone());
        let venues = Venues::new(core.clone());
        let included = Included::new(core.clone());
        let telegram = telegram(core.clone());
        let cloud = Cloud::new(core.clone());
        let jobs = JobManager::new(core.clone());
        let rooms = Rooms::new(core.clone(), Arc::clone(&karaoke));
        core.serves(Works {
            jobs: Arc::downgrade(&jobs),
            transcripts: Arc::downgrade(&transcripts),
            separations: Arc::downgrade(&separations),
            karaoke: Arc::downgrade(&karaoke),
            telegram: Arc::downgrade(&telegram),
            cloud: Arc::downgrade(&cloud),
            rooms: Arc::downgrade(&rooms),
        });
        Arc::new(Self {
            jobs,
            transcripts,
            separations,
            karaoke,
            characters,
            venues,
            included,
            telegram,
            cloud,
            rooms,
            dropped: own::Dropped::default(),
            core,
        })
    }

    /// Stops everything, keeping what was downloaded so far to go on with it the next time.
    pub async fn shutdown(&self) {
        tokio::join!(
            // The first one: what it says of the downloads must not be that they stopped.
            self.telegram.shutdown(),
            self.rooms.shutdown(),
            self.jobs.shutdown(),
            self.transcripts.shutdown(),
            self.separations.shutdown(),
            self.karaoke.shutdown(),
            self.characters.shutdown(),
            self.venues.shutdown(),
            self.included.shutdown(),
            self.cloud.shutdown()
        );
    }
}

/// Runs `f` on tokio's blocking pool. For the disk, SQLite and above all the keychain, which
/// can wait for the user to unlock it: a command must not hold a thread downloads run on.
pub async fn blocking<T, E>(f: impl FnOnce() -> Result<T, E> + Send + 'static) -> CmdResult<T>
where
    T: Send + 'static,
    E: Into<CommandError> + Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(CommandError::unknown)?
        .map_err(Into::into)
}
