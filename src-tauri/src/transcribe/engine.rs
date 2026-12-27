//! Speech to text on this computer: runs `ymd-transcribe` and reads what it hears. Its
//! `PROTOCOL.md` describes the conversation, one JSON object per line.
//!
//! - It only worked when it says `done` and ends with code 0. When the graphics card fails, or
//!   the program dies or hangs while using it, it is tried once more on the processor.
//! - What it says is not trusted: a line has a limit, and so has everything together. The times
//!   are put in order by [`cues::spoken`].
//! - It is closed when it says nothing for too long, and when nobody wants the text any more.
//! - It runs with low priority: whatever else the person is doing goes first.

use super::cues::{self, Cue};
use super::Stop;
use crate::deps::transcriber::Engine;
use crate::model::{CommandError, ErrorCode};
use serde::Deserialize;
use std::future::Future;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};
use tokio::time::Instant;

const PROTOCOL: u32 = 1;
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
    /// To get further, which it does every minute of audio.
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

pub struct Request<'a> {
    pub engine: &'a Engine,
    /// Samples as [`super::media::samples`] leaves them.
    pub audio: &'a Path,
    /// The language that is spoken, if it is known.
    pub language: Option<&'a str>,
    /// How long the file is, in milliseconds.
    pub total: u64,
    pub limits: Limits,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Event {
    Ready {
        protocol: u32,
        device: String,
    },
    Segment {
        /// Start, end and text of each one.
        words: Vec<(u64, u64, String)>,
    },
    Progress {
        done_ms: u64,
    },
    Done,
    Error {
        kind: String,
        #[serde(default)]
        detail: String,
    },
    /// Something a later version adds.
    #[serde(other)]
    Other,
}

/// Why there is no text.
enum Failure {
    /// It broke. If it was the graphics card, the processor may do it.
    Broken(String),
    Final(Stop),
}

fn failed(why: impl Into<String>) -> Failure {
    Failure::Final(CommandError::new(ErrorCode::TranscribeFailed, why).into())
}

/// Turns the speech of `req.audio` into captions; none when nobody speaks. `progress` gets how
/// much is done, from 0 to 1. `cancel` makes a future that ends when they are no longer wanted.
pub async fn transcribe<F>(
    req: &Request<'_>,
    mut progress: impl FnMut(f64),
    cancel: impl Fn() -> F,
) -> Result<Vec<Cue>, Stop>
where
    F: Future<Output = ()>,
{
    let mut heard = attempt(req, "auto", &mut progress, cancel()).await;
    if let Err(Failure::Broken(_)) = &heard {
        log::warn!("transcript: it broke with the graphics card; trying on the processor");
        heard = attempt(req, "cpu", &mut progress, cancel()).await;
    }
    match heard {
        Ok(words) => {
            let total = req.total;
            Ok(super::blocking(move || Ok(cues::spoken(words, total))).await?)
        }
        Err(Failure::Broken(why)) => {
            Err(CommandError::new(ErrorCode::TranscribeFailed, why).into())
        }
        Err(Failure::Final(stop)) => Err(stop),
    }
}

/// Runs the program once and waits until it is gone.
async fn attempt(
    req: &Request<'_>,
    backend: &str,
    progress: &mut impl FnMut(f64),
    cancel: impl Future<Output = ()>,
) -> Result<Vec<(u64, u64, String)>, Failure> {
    let mut command = crate::process::command(&req.engine.exe);
    command
        .args(["--protocol", "1", "--backend", backend, "--audio"])
        .arg(req.audio)
        .arg("--model")
        .arg(&req.engine.model);
    if let Some(language) = req.language {
        command.args(["--language", language]);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = crate::process::spawn_low(&mut command)
        .map_err(|e| failed(format!("the transcriber could not start: {e}")))?;
    let Some(out) = child.stdout.take() else {
        return Err(failed("the transcriber has no output"));
    };
    progress(0.0);
    let mut device = None;
    let heard = tokio::select! {
        heard = listen(out, req, &mut device, progress) => heard,
        () = cancel => Err(Failure::Final(Stop::Canceled)),
    };
    let why = match heard {
        Ok(words) => match tokio::time::timeout(crate::process::PIPE_GRACE, child.wait()).await {
            Ok(Ok(status)) => match words {
                Some(words) if status.success() => return Ok(words),
                Some(_) => Failure::Broken(format!("the transcriber ended with {status}")),
                None => Failure::Broken(format!("the transcriber died with {status}")),
            },
            Ok(Err(e)) => failed(e.to_string()),
            Err(_) => Failure::Broken("the transcriber ended and did not close".into()),
        },
        Err(why) => why,
    };
    crate::process::kill_tree(&mut child).await;
    Err(match why {
        // It was not the graphics card.
        Failure::Broken(why) if device.as_deref() == Some("cpu") => failed(why),
        why => why,
    })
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

/// Reads the program until it says how it ended; nothing when it stops talking before. `device`
/// gets where it runs, once it says so.
async fn listen(
    out: impl AsyncRead + Unpin,
    req: &Request<'_>,
    device: &mut Option<String>,
    progress: &mut impl FnMut(f64),
) -> Result<Option<Vec<(u64, u64, String)>>, Failure> {
    let mut out = BufReader::new(out);
    let mut patience = Patience::new(req.limits.ready);
    let mut line = Vec::new();
    let mut words = Vec::new();
    let mut read = 0;
    let mut done = 0;
    loop {
        line.clear();
        let mut limited = (&mut out).take(LINE_MAX as u64);
        let next = limited.read_until(b'\n', &mut line);
        match patience.wait(next).await {
            Some(Ok(_)) => {}
            Some(Err(e)) => return Err(failed(e.to_string())),
            None => {
                return Err(Failure::Broken(if device.is_none() {
                    "the model took too long to load".into()
                } else {
                    "the transcriber stopped answering".into()
                }))
            }
        }
        if line.len() >= LINE_MAX {
            return Err(failed("the transcriber sent a line that is too long"));
        }
        if !line.ends_with(b"\n") {
            // A driver that crashes takes the program with it.
            return Ok(None);
        }
        read += line.len();
        if read > TOTAL_MAX {
            return Err(failed("the transcriber sent too much text"));
        }
        let event: Event = serde_json::from_slice(&line)
            .map_err(|e| failed(format!("the transcriber sent something else: {e}")))?;
        match event {
            Event::Ready { protocol, .. } if protocol != PROTOCOL => {
                return Err(failed(format!(
                    "the transcriber speaks protocol {protocol}"
                )));
            }
            Event::Ready { .. } if device.is_some() => {
                return Err(failed("the transcriber started twice"));
            }
            Event::Ready { device: on, .. } => {
                log::info!(
                    "transcript: running on the {}",
                    if on == "cpu" { "cpu" } else { "gpu" }
                );
                *device = Some(on);
                patience = Patience::new(req.limits.quiet);
            }
            Event::Segment { .. } | Event::Progress { .. } | Event::Done if device.is_none() => {
                return Err(failed("the transcriber did not say that it started"));
            }
            Event::Segment { words: more } => words.extend(more),
            Event::Progress { done_ms } if done_ms > done => {
                done = done_ms;
                patience = Patience::new(req.limits.quiet);
                progress((done as f64 / req.total.max(1) as f64).min(1.0));
            }
            Event::Done => return Ok(Some(words)),
            Event::Error { kind, detail } => {
                let detail: String = detail.chars().take(DETAIL_CHARS).collect();
                return Err(match kind.as_str() {
                    "gpu" => Failure::Broken(detail),
                    "language" => {
                        let error = CommandError::new(ErrorCode::LanguageUnsupported, detail);
                        Failure::Final(error.into())
                    }
                    _ => failed(format!("{kind}: {detail}")),
                });
            }
            Event::Progress { .. } | Event::Other => {}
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
