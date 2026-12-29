//! Speech to text on this computer: runs `ymd-transcribe` and reads what it hears. Its
//! `PROTOCOL.md` describes the conversation.
//!
//! - When the graphics card fails, or the program dies or hangs while using it, it is tried once
//!   more on the processor.
//! - The times it says are put in order by [`cues::spoken`].

use super::cues::{self, Cue};
use crate::addon::program::{self, Failure, Limits, Lines, Silence, PROTOCOL};
use crate::addon::Stop;
use crate::deps::transcriber::Engine;
use crate::model::{CommandError, ErrorCode};
use serde::Deserialize;
use std::future::Future;
use std::path::Path;
use tokio::io::AsyncRead;

const NAME: &str = "the transcriber";

pub struct Request<'a> {
    pub engine: &'a Engine,
    /// Samples as [`crate::addon::media::samples`] leaves them.
    pub audio: &'a Path,
    /// The language that is spoken, if it is known.
    pub language: Option<&'a str>,
    /// How long the file is, in milliseconds.
    pub total: u64,
    pub limits: Limits,
}

/// Start, end and text of each word.
pub type Words = Vec<(u64, u64, String)>;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Event {
    Ready {
        protocol: u32,
        device: String,
    },
    Segment {
        words: Words,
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

fn failed(why: &str) -> Failure {
    Failure::Failed(format!("{NAME} {why}"))
}

/// Turns the speech of `req.audio` into captions; none when nobody speaks. `progress` gets how
/// much is done, from 0 to 1. `cancel` makes a future that ends when they are no longer wanted.
pub async fn transcribe<F>(
    req: &Request<'_>,
    progress: impl FnMut(f64),
    cancel: impl Fn() -> F,
) -> Result<Vec<Cue>, Stop>
where
    F: Future<Output = ()>,
{
    let (words, total) = (hear(req, progress, cancel).await?, req.total);
    Ok(crate::addon::blocking(move || Ok(cues::spoken(words, total))).await?)
}

/// The same, word by word as it says them.
pub async fn hear<F>(
    req: &Request<'_>,
    mut progress: impl FnMut(f64),
    cancel: impl Fn() -> F,
) -> Result<Words, Stop>
where
    F: Future<Output = ()>,
{
    let mut device = None;
    let mut heard = attempt(req, "auto", &mut device, &mut progress, cancel()).await;
    if matches!(&heard, Err(Failure::Broken(_)) if device.as_deref() != Some("cpu")) {
        log::warn!("transcript: it broke with the graphics card; trying on the processor");
        heard = attempt(req, "cpu", &mut None, &mut progress, cancel()).await;
    }
    match heard {
        Ok(words) => Ok(words),
        Err(Failure::Broken(why) | Failure::Failed(why)) => {
            Err(CommandError::new(ErrorCode::TranscribeFailed, why).into())
        }
        Err(Failure::Stopped(stop)) => Err(stop),
    }
}

/// Runs the program once. `device` gets where, once it says so.
async fn attempt(
    req: &Request<'_>,
    backend: &str,
    device: &mut Option<String>,
    progress: &mut impl FnMut(f64),
    cancel: impl Future<Output = ()>,
) -> Result<Words, Failure> {
    let mut command = crate::process::command(&req.engine.exe);
    command
        .args(["--protocol", "1", "--backend", backend, "--audio"])
        .arg(req.audio)
        .arg("--model")
        .arg(&req.engine.model);
    if let Some(language) = req.language {
        command.args(["--language", language]);
    }
    progress(0.0);
    program::run(
        NAME,
        &mut command,
        |out| listen(out, req, device, progress),
        cancel,
    )
    .await
}

/// Reads the program until it says how it ended.
async fn listen(
    out: impl AsyncRead + Unpin,
    req: &Request<'_>,
    device: &mut Option<String>,
    progress: &mut impl FnMut(f64),
) -> Result<Option<Words>, Failure> {
    let mut lines = Lines::new(out, req.limits.ready);
    let mut words = Vec::new();
    let mut done = 0;
    loop {
        let event = match lines.next().await {
            Ok(event) => event,
            Err(Silence::Over) => return Ok(None),
            Err(Silence::TooLong) => {
                return Err(Failure::Broken(if device.is_none() {
                    "the model took too long to load".into()
                } else {
                    format!("{NAME} stopped answering")
                }))
            }
            Err(Silence::Senseless(why)) => return Err(failed(&why)),
        };
        match event {
            Event::Ready { protocol, .. } if protocol != PROTOCOL => {
                return Err(failed(&format!("speaks protocol {protocol}")));
            }
            Event::Ready { .. } if device.is_some() => return Err(failed("started twice")),
            Event::Ready { device: on, .. } => {
                log::info!(
                    "transcript: running on the {}",
                    if on == "cpu" { "cpu" } else { "gpu" }
                );
                *device = Some(on);
                lines.wait_again(req.limits.quiet);
            }
            Event::Segment { .. } | Event::Progress { .. } | Event::Done if device.is_none() => {
                return Err(failed("did not say that it started"));
            }
            Event::Segment { words: more } => words.extend(more),
            Event::Progress { done_ms } if done_ms > done => {
                done = done_ms;
                lines.wait_again(req.limits.quiet);
                progress((done as f64 / req.total.max(1) as f64).min(1.0));
            }
            Event::Done => return Ok(Some(words)),
            Event::Error { kind, detail } => {
                let detail = program::detail(&detail);
                return Err(match kind.as_str() {
                    "gpu" => Failure::Broken(detail),
                    "language" => {
                        let error = CommandError::new(ErrorCode::LanguageUnsupported, detail);
                        Failure::Stopped(error.into())
                    }
                    _ => Failure::Failed(program::detail(&format!("{kind}: {detail}"))),
                });
            }
            Event::Progress { .. } | Event::Other => {}
        }
    }
}
