//! How `ymd-karaoke` works for the drawings: what comes with it, the folder of who draws, and a new
//! sheet out of what was painted. `docs/specs/personajes.md` describes the conversation.
//!
//! What somebody painted is never opened in ymd: that program, apart from it and for as long as its
//! limit, says what is wrong with it or leaves a sheet with nothing else of the original file.

use super::{locked, not_made, SkinEnv};
use crate::addon::program::{self, Failure, Lines, Silence, PROTOCOL};
use crate::addon::{Later, Stop};
use crate::karaoke::{closing, ready};
use crate::model::{CmdResult, CommandError, ErrorCode, JobId};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::process::{ChildStdout, Command};
use tokio::sync::{watch, Semaphore, SemaphorePermit};

const NAME: &str = "the karaoke program";
/// How long the program may take with one drawing. It usually takes less than two seconds.
pub const LIMIT: Duration = Duration::from_secs(10);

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

/// What the program says of something that it could not do.
struct Complaint {
    kind: String,
    why: Option<String>,
    piece: Option<String>,
}

/// What is wrong with a drawing, and in which piece if it is of only one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wrong<F, P> {
    pub fault: F,
    pub piece: Option<P>,
}

impl<F: DeserializeOwned, P: DeserializeOwned> Wrong<F, P> {
    /// Nothing if what the program complains about is not a `kind`, or ymd does not know it.
    fn of(kind: &str, complaint: Complaint) -> Option<Self> {
        let why = complaint.why.filter(|_| complaint.kind == kind);
        Some(Self {
            fault: known(why)?,
            piece: known(complaint.piece),
        })
    }
}

/// The one of ymd with the name that the program says, if there is one.
fn known<T: DeserializeOwned>(name: Option<String>) -> Option<T> {
    serde_json::from_value(Value::String(name?)).ok()
}

fn failed(why: &str) -> Failure {
    Failure::Failed(format!("{NAME} {why}"))
}

/// The error of a program that ended well and left `what`, which is not what it had to leave.
pub fn left(code: ErrorCode, what: &str) -> CommandError {
    CommandError::new(code, format!("{NAME} left {what}"))
}

/// Reads the program until it says how it ended. What it complains about goes to `complaint`.
async fn listen(
    out: ChildStdout,
    complaint: &mut Option<Complaint>,
) -> Result<Option<()>, Failure> {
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
                let failure = match kind.as_str() {
                    "disk" => {
                        Failure::Stopped(CommandError::new(ErrorCode::DiskFull, detail).into())
                    }
                    _ => Failure::Failed(detail),
                };
                *complaint = Some(Complaint { kind, why, piece });
                return Err(failure);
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
    complaint: &mut Option<Complaint>,
    cancel: impl Future<Output = ()>,
) -> Result<(), Failure> {
    let heard = |out| async move {
        tokio::select! {
            // If it ends just in time, it ended.
            biased;
            ended = listen(out, complaint) => ended,
            () = limit => Err(failed("took too long")),
        }
    };
    program::run(NAME, &mut command, heard, cancel).await
}

/// Where the program works for somebody: one thing at a time, and until ymd closes.
pub struct Desk {
    env: Arc<dyn SkinEnv>,
    /// What is said of the work that could not be done, when there is nothing better to say.
    code: ErrorCode,
    /// Held while the program works.
    working: Semaphore,
    /// The folder in `tmp/` where it leaves its work.
    work: Mutex<Option<JobId>>,
    closing: watch::Sender<bool>,
    #[cfg(feature = "test-support")]
    patient: std::sync::atomic::AtomicBool,
}

impl Desk {
    pub fn new(env: Arc<dyn SkinEnv>, code: ErrorCode) -> Self {
        Self {
            env,
            code,
            working: Semaphore::new(1),
            work: Mutex::default(),
            closing: watch::Sender::new(false),
            #[cfg(feature = "test-support")]
            patient: Default::default(),
        }
    }

    /// From now on the time of the program is never up, for the tests of something else: a busy
    /// computer can need longer.
    #[cfg(feature = "test-support")]
    pub fn never_hurry(&self) {
        self.patient
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    fn time_is_up(&self) -> Later<'_, ()> {
        #[cfg(feature = "test-support")]
        if self.patient.load(std::sync::atomic::Ordering::SeqCst) {
            return Box::pin(std::future::pending());
        }
        self.env.time_is_up()
    }

    /// The program, or why there is none.
    pub async fn program(&self) -> CmdResult<PathBuf> {
        ready(self.env.karaoke().await)
    }

    /// Waits for the program to have nothing else to do. Without the program it does not wait.
    pub async fn sit(&self) -> CmdResult<Seat<'_>> {
        let exe = self.program().await?;
        let working = self.working.acquire().await.map_err(|_| closing())?;
        Ok(Seat {
            desk: self,
            exe,
            _working: working,
        })
    }

    /// Until ymd closes.
    fn closed(&self) -> impl Future<Output = ()> {
        let mut closed = self.closing.subscribe();
        async move {
            // It only fails when the desk is gone, which is the same.
            let _ = closed.wait_for(|closed| *closed).await;
        }
    }

    pub async fn unless_closed<T>(&self, work: impl Future<Output = CmdResult<T>>) -> CmdResult<T> {
        tokio::select! {
            done = work => done,
            () = self.closed() => Err(closing()),
        }
    }

    /// Folders in `tmp/` that are in use.
    pub fn ids(&self) -> HashSet<JobId> {
        locked(&self.work).iter().copied().collect()
    }

    /// Whether the program is at work, so its files have to stay as they are.
    pub fn is_busy(&self) -> bool {
        self.working.available_permits() == 0
    }

    /// Stops everything. [`Self::idle`] ends when nothing is running.
    pub fn close(&self) {
        self.closing.send_replace(true);
    }

    pub async fn idle(&self) {
        // It only fails if nobody can work there any more, which is the same.
        let _ = self.working.acquire().await;
    }

    /// What the window is told when the program did not do its work.
    fn reason(&self, failure: Failure) -> CommandError {
        match failure {
            Failure::Stopped(Stop::Failed(e)) => e,
            Failure::Stopped(Stop::Canceled) => closing(),
            Failure::Broken(why) | Failure::Failed(why) => CommandError::new(self.code, why),
        }
    }
}

/// The program, for only one thing.
pub struct Seat<'a> {
    desk: &'a Desk,
    exe: PathBuf,
    _working: SemaphorePermit<'a>,
}

impl Seat<'_> {
    fn ask(&self, order: &str) -> Command {
        let mut command = crate::process::command(&self.exe);
        command.args([order, "--protocol", "1"]);
        command
    }

    async fn run(&self, command: Command, complaint: &mut Option<Complaint>) -> CmdResult<()> {
        let (limit, closed) = (self.desk.time_is_up(), self.desk.closed());
        let ended = run(command, limit, complaint, closed).await;
        ended.map_err(|failure| self.desk.reason(failure))
    }

    /// Leaves what `order` gives in `out`, a folder that is there and has nothing.
    pub async fn leave(&self, order: &str, out: &Path) -> CmdResult<()> {
        let mut command = self.ask(order);
        command.arg("--out").arg(out);
        self.run(command, &mut None).await
    }

    /// Makes a sheet in `out`, a folder that is there and has nothing, out of the folder of who draws
    /// a `kind`, or says what is wrong with it.
    pub async fn clean<F: DeserializeOwned, P: DeserializeOwned>(
        &self,
        kind: &str,
        folder: &Path,
        out: &Path,
    ) -> CmdResult<Result<(), Wrong<F, P>>> {
        let mut command = self.ask(kind);
        command.arg("--in").arg(folder).arg("--out").arg(out);
        let mut complaint = None;
        let ended = self.run(command, &mut complaint).await;
        match complaint.and_then(|complaint| Wrong::of(kind, complaint)) {
            Some(wrong) => Ok(Err(wrong)),
            None => ended.map(Ok),
        }
    }

    /// Does `work` in a folder of its own in `tmp/`, that goes when it ends.
    pub async fn in_a_folder<T, W>(&self, work: impl FnOnce(PathBuf) -> W) -> CmdResult<T>
    where
        W: Future<Output = CmdResult<T>>,
    {
        let desk = self.desk;
        let id = JobId::new_v4();
        let folder = crate::tmp::job_dir(&desk.env.tmp_dir(), &id);
        *locked(&desk.work) = Some(id);
        let done = match tokio::fs::create_dir_all(&folder).await {
            Ok(()) => work(folder.clone()).await,
            Err(e) => Err(not_made(desk.code, &e)),
        };
        // If it stays, the next sweep takes it.
        crate::tmp::remove_dir_retrying(&folder).await;
        *locked(&desk.work) = None;
        done
    }
}
