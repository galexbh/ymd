//! Tries a microphone before singing: how loud somebody is heard (`ymd-karaoke listen`), or how late
//! their voice comes (`delay`), which plays some tones and looks for them in the microphone.
//!
//! It lives in the same place as the song ([`super::stage`]), so there is never more than one
//! microphone open.

use super::talk::{self, failed, DELAYS};
use crate::addon::program::{Failure, Limits, PROTOCOL};
use crate::addon::{Gone, Stop};
use crate::model::{SingOrder, SoundCheckKind};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::{ChildStdin, ChildStdout};
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

pub struct Request {
    pub exe: PathBuf,
    pub kind: SoundCheckKind,
    pub microphone: Option<String>,
    /// Whether the noise that never stops is taken out of what it hears. Only for
    /// [`SoundCheckKind::Level`]: a delay is measured with the sound as it comes.
    pub clean: bool,
    pub limits: Limits,
    /// More arguments, such as a file in the place of the microphone.
    #[cfg(feature = "test-support")]
    pub pretend: Vec<std::ffi::OsString>,
}

/// What is heard while it goes on.
pub enum News {
    /// The microphone is open.
    Open,
    Voice {
        note: Option<f64>,
        level: f64,
    },
    /// How much of the measurement is done, from 0 to 1.
    Progress(f64),
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Said {
    Ready {
        protocol: u32,
    },
    Voice {
        #[serde(default)]
        note: Option<f64>,
        level: f64,
    },
    Progress {
        done: u32,
        total: u32,
    },
    Delay {
        ms: i32,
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

#[derive(Serialize)]
#[serde(tag = "do", rename_all = "snake_case")]
enum Order {
    Alive,
}

/// Tries the microphone until it is `gone` or the measurement is over, and gives what was measured.
pub async fn run(
    req: &Request,
    orders: mpsc::Receiver<SingOrder>,
    tell: impl FnMut(News),
    gone: Gone,
) -> Result<Option<i32>, Failure> {
    let mut command = crate::process::command(&req.exe);
    let what = match req.kind {
        SoundCheckKind::Level => "listen",
        SoundCheckKind::Delay => "delay",
    };
    command.args([what, "--protocol", "1"]);
    if let Some(id) = &req.microphone {
        command.args(["--microphone", id]);
    }
    if req.kind == SoundCheckKind::Level {
        command.args(["--clean", talk::on_or_off(req.clean)]);
    }
    #[cfg(feature = "test-support")]
    command.args(&req.pretend);
    let talk = |input, out| listen(req, input, out, orders, tell);
    talk::with(command, talk, gone).await
}

async fn listen(
    req: &Request,
    mut input: ChildStdin,
    out: ChildStdout,
    mut orders: mpsc::Receiver<SingOrder>,
    mut tell: impl FnMut(News),
) -> Result<Option<i32>, Failure> {
    let mut said = std::pin::pin!(talk::said::<Said>(out));
    // Counted and not measured: while the computer sleeps the clock goes on, and the program doesn't.
    let step = req.limits.quiet / 20;
    let mut tick = tokio::time::interval(step);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let (mut ready, mut quiet) = (false, Duration::ZERO);
    let mut measured = None;
    loop {
        let line = tokio::select! {
            line = said.next() => line,
            order = orders.recv() => {
                match order {
                    // If it is gone, what it said before is still to be read.
                    Some(_) => talk::send(&mut input, &Order::Alive, req.limits.quiet).await?,
                    None => return Err(Failure::Stopped(Stop::Canceled)),
                };
                continue;
            }
            _ = tick.tick() => {
                quiet += step;
                if !ready && quiet >= req.limits.ready {
                    return Err(failed("took too long to open the microphone"));
                }
                if ready && quiet >= req.limits.quiet {
                    return Err(failed("stopped answering"));
                }
                continue;
            }
        };
        quiet = Duration::ZERO;
        match talk::heard(line)? {
            Said::Ready { protocol } if protocol != PROTOCOL => {
                return Err(failed(&format!("speaks protocol {protocol}")));
            }
            Said::Ready { .. } if ready => return Err(failed("started twice")),
            Said::Ready { .. } => {
                ready = true;
                tell(News::Open);
            }
            // Nobody was there.
            Said::Error { kind, .. } if ready && kind == "silence" => return Ok(None),
            Said::Error { kind, detail } => return Err(talk::error(&kind, &detail)),
            Said::Voice { .. } | Said::Progress { .. } | Said::Delay { .. } | Said::Done
                if !ready =>
            {
                return Err(failed("did not say that it started"));
            }
            Said::Voice { note, level } if !talk::is_voice(note, level) => {
                return Err(failed("hears what nobody can sing"));
            }
            Said::Voice { note, level } => tell(News::Voice { note, level }),
            Said::Progress { done, total } => {
                tell(News::Progress(
                    f64::from(done.min(total)) / f64::from(total.max(1)),
                ));
            }
            Said::Delay { ms } if !DELAYS.contains(&ms) => {
                return Err(failed("measured a delay that cannot be"));
            }
            Said::Delay { ms } => measured = Some(ms),
            Said::Done if req.kind == SoundCheckKind::Delay && measured.is_none() => {
                return Err(failed("measured nothing"));
            }
            Said::Done => return Ok(measured),
            Said::Other => {}
        }
    }
}
