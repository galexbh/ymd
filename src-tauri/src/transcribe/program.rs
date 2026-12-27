//! Runs a program that says what it does in one JSON object per line, as the transcriber and the
//! translator do.
//!
//! - What it says is not trusted: a line has a limit, and so has everything together.
//! - It is closed when it says nothing for too long, and when nobody wants its work any more.
//! - It runs with low priority: whatever else the person is doing goes first.

use super::Stop;
use serde::de::DeserializeOwned;
use std::future::Future;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};
use tokio::process::{ChildStdout, Command};
use tokio::time::Instant;

/// Version of the protocol of both.
pub const PROTOCOL: u32 = 1;
/// Longest line the protocol allows, and the most ymd reads of all of them: hours of speech take
/// a few megabytes.
const LINE_MAX: usize = 64 * 1024;
const TOTAL_MAX: usize = 64 * 1024 * 1024;

/// Characters of what it says of an error that are kept.
const DETAIL_CHARS: usize = 300;

/// How long it may go without saying what is expected.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// To load the model.
    pub ready: Duration,
    /// To get further.
    pub quiet: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            ready: Duration::from_secs(2 * 60),
            quiet: Duration::from_secs(5 * 60),
        }
    }
}

/// Why it did not do its work.
pub enum Failure {
    /// It died, or stopped answering.
    Broken(String),
    /// It could not, or what it says makes no sense.
    Failed(String),
    Stopped(Stop),
}

/// Why there is no next line.
pub enum Silence {
    /// It closed its output.
    Over,
    TooLong,
    /// It says something that is not in the protocol.
    Senseless(String),
}

/// The start of what it says of an error.
pub fn detail(text: &str) -> String {
    text.chars().take(DETAIL_CHARS).collect()
}

/// Runs `command`, whose output `listen` reads until it says how it ended: nothing when it stops
/// before saying it. It only worked when it also ends with code 0. `name` is for the errors.
pub async fn run<T, F>(
    name: &str,
    command: &mut Command,
    listen: impl FnOnce(ChildStdout) -> F,
    cancel: impl Future<Output = ()>,
) -> Result<T, Failure>
where
    F: Future<Output = Result<Option<T>, Failure>>,
{
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = crate::process::spawn_low(command)
        .map_err(|e| Failure::Failed(format!("{name} could not start: {e}")))?;
    let Some(out) = child.stdout.take() else {
        return Err(Failure::Failed(format!("{name} has no output")));
    };
    let said = tokio::select! {
        said = listen(out) => said,
        () = cancel => Err(Failure::Stopped(Stop::Canceled)),
    };
    let why = match said {
        Ok(work) => match tokio::time::timeout(crate::process::PIPE_GRACE, child.wait()).await {
            Ok(Ok(status)) => match work {
                Some(work) if status.success() => return Ok(work),
                Some(_) => Failure::Broken(format!("{name} ended with {status}")),
                None => Failure::Broken(format!("{name} died with {status}")),
            },
            Ok(Err(e)) => Failure::Failed(e.to_string()),
            Err(_) => Failure::Broken(format!("{name} ended and did not close")),
        },
        Err(why) => why,
    };
    crate::process::kill_tree(&mut child).await;
    Err(why)
}

/// What a program says, line by line.
pub struct Lines<R> {
    out: BufReader<R>,
    patience: Patience,
    line: Vec<u8>,
    read: usize,
}

impl<R: AsyncRead + Unpin> Lines<R> {
    /// It may take as long as `limit` to say what is expected.
    pub fn new(out: R, limit: Duration) -> Self {
        Self {
            out: BufReader::new(out),
            patience: Patience::new(limit),
            line: Vec::new(),
            read: 0,
        }
    }

    /// It said what was expected: the wait begins again.
    pub fn wait_again(&mut self, limit: Duration) {
        self.patience = Patience::new(limit);
    }

    pub async fn next<T: DeserializeOwned>(&mut self) -> Result<T, Silence> {
        let senseless = |why: &str| Err(Silence::Senseless(why.into()));
        self.line.clear();
        let mut limited = (&mut self.out).take(LINE_MAX as u64);
        let next = limited.read_until(b'\n', &mut self.line);
        match self.patience.wait(next).await {
            Some(Ok(_)) => {}
            Some(Err(e)) => return senseless(&e.to_string()),
            None => return Err(Silence::TooLong),
        }
        if self.line.len() >= LINE_MAX {
            return senseless("sent a line that is too long");
        }
        if !self.line.ends_with(b"\n") {
            // A driver that crashes takes the program with it.
            return Err(Silence::Over);
        }
        self.read += self.line.len();
        if self.read > TOTAL_MAX {
            return senseless("sent too much text");
        }
        serde_json::from_slice(&self.line).or_else(|e| {
            // The message of a wrong value can quote it.
            senseless(&format!(
                "sent something else, at column {} ({:?})",
                e.column(),
                e.classify()
            ))
        })
    }
}

/// How long to wait, whatever happens meanwhile.
struct Patience {
    left: Duration,
    /// The most a stretch without news counts: while the computer sleeps the clock goes on, and
    /// the program doesn't.
    step: Duration,
}

impl Patience {
    fn new(limit: Duration) -> Self {
        Self {
            left: limit,
            step: limit / 20,
        }
    }

    /// What `next` gives, or nothing when it takes too long.
    async fn wait<T>(&mut self, next: impl Future<Output = T>) -> Option<T> {
        tokio::pin!(next);
        loop {
            let (step, since) = (self.step.min(self.left), Instant::now());
            let got = tokio::time::timeout(step, &mut next).await;
            self.left -= since.elapsed().min(step);
            match got {
                Ok(got) => return Some(got),
                Err(_) if self.left.is_zero() => return None,
                Err(_) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As when the computer sleeps: the time passes and nothing runs.
    #[tokio::test]
    async fn a_nap_of_the_computer_does_not_count() {
        let mut slept = false;
        let next = std::future::poll_fn(|cx| {
            if std::mem::replace(&mut slept, true) {
                return std::task::Poll::Ready("news");
            }
            std::thread::sleep(Duration::from_millis(600));
            cx.waker().wake_by_ref();
            std::task::Poll::Pending
        });
        let mut patience = Patience::new(Duration::from_millis(400));
        assert_eq!(patience.wait(next).await, Some("news"));

        let started = Instant::now();
        assert_eq!(patience.wait(std::future::pending::<()>()).await, None);
        assert!(started.elapsed() >= Duration::from_millis(300));
    }
}
