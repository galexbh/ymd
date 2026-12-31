//! A song that somebody sings somewhere else: runs `ymd-karaoke hear`, which plays the own copy of the
//! song with their voice, each thing in its place. Its `PROTOCOL.md` describes the conversation.
//!
//! - It opens no microphone: there is no way to ask it to.
//! - It plays when there is enough voice, and waits when there is none. So nobody tells it to play.
//! - ymd says by itself that it goes on: there is nothing here that should not be heard without a
//!   window. It lasts while the turn does.
//! - The places it talks about are those of the song of who sings, and not those of the own copy.

use super::share::{Beat, Packet};
use super::sing::volume;
use super::talk::{self, failed};
use crate::addon::program::{Failure, Limits, PROTOCOL};
use crate::addon::{Gone, Stop};
use crate::model::SingPause;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::{ChildStdin, ChildStdout};
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

/// How often the program is told that ymd is still there. After two seconds without a word it stops.
const ALIVE: Duration = Duration::from_millis(500);

pub struct Request {
    pub exe: PathBuf,
    /// The folder of the own copy.
    pub song: PathBuf,
    /// How much later than that of who sings it begins, in milliseconds.
    pub later: i64,
    /// From 0 to 1.
    pub music: f64,
    pub voice: f64,
    pub limits: Limits,
    /// More arguments, such as an output that does not sound.
    #[cfg(feature = "test-support")]
    pub pretend: Vec<std::ffi::OsString>,
}

pub enum Asked {
    /// What came of who sings.
    Beat(Beat),
    /// Nothing more comes of them.
    End,
    Volume {
        music: f64,
        voice: f64,
    },
}

/// How it goes now. What is over ends [`run`].
pub enum News {
    /// The song is open, and nothing sounds yet.
    Ready,
    /// It plays, and is there.
    At(u64),
    Paused(u64, SingPause),
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Said {
    Ready {
        protocol: u32,
    },
    Playing {
        ms: u64,
    },
    Position {
        ms: u64,
    },
    Paused {
        ms: u64,
        #[serde(default)]
        why: String,
    },
    Done {
        /// There was nothing more to hear.
        #[serde(default)]
        ended: bool,
    },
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
    Sound { ms: u64, opus: Vec<Packet> },
    Volume { music: f64, voice: f64 },
    Pause,
    End,
    Alive,
}

impl Order {
    fn of(asked: Asked) -> Self {
        match asked {
            Asked::Beat(beat) if beat.over => Self::End,
            Asked::Beat(beat) if beat.paused => Self::Pause,
            Asked::Beat(Beat { ms, opus, .. }) => Self::Sound { ms, opus },
            Asked::End => Self::End,
            Asked::Volume { music, voice } => Self::Volume {
                music: volume(music),
                voice: volume(voice),
            },
        }
    }
}

/// Plays what comes until there is no more of it.
pub async fn run(
    req: &Request,
    asked: mpsc::Receiver<Asked>,
    tell: impl FnMut(News),
    gone: Gone,
) -> Result<(), Failure> {
    let mut command = crate::process::command(&req.exe);
    command.args(["hear", "--protocol", "1", "--song"]);
    command.arg(&req.song);
    let [music, voice] = [req.music, req.voice].map(|much| volume(much).to_string());
    command.args(["--music", &music, "--voice", &voice]);
    command.args(["--shift", &req.later.to_string()]);
    #[cfg(feature = "test-support")]
    command.args(&req.pretend);
    let talk = |input, out| listen(req.limits, input, out, asked, tell);
    talk::with(command, talk, gone).await
}

async fn listen(
    limits: Limits,
    input: ChildStdin,
    out: ChildStdout,
    mut asked: mpsc::Receiver<Asked>,
    mut tell: impl FnMut(News),
) -> Result<(), Failure> {
    let mut said = std::pin::pin!(talk::said::<Said>(out));
    let mut input = Some(input);
    let mut tick = tokio::time::interval(ALIVE);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    // Counted and not measured: while the computer sleeps the clock goes on, and the program doesn't.
    let (mut ready, mut playing, mut quiet) = (false, false, Duration::ZERO);
    loop {
        let order = tokio::select! {
            line = said.next() => {
                quiet = Duration::ZERO;
                match talk::heard(line)? {
                    Said::Ready { protocol } if protocol != PROTOCOL => {
                        return Err(failed(&format!("speaks protocol {protocol}")));
                    }
                    Said::Ready { .. } if ready => return Err(failed("started twice")),
                    Said::Ready { .. } => {
                        ready = true;
                        tell(News::Ready);
                    }
                    Said::Error { kind, detail } => return Err(talk::error(&kind, &detail)),
                    Said::Playing { .. }
                    | Said::Position { .. }
                    | Said::Paused { .. }
                    | Said::Done { .. }
                        if !ready =>
                    {
                        return Err(failed("did not say that it started"));
                    }
                    Said::Playing { ms } => {
                        playing = true;
                        tell(News::At(ms));
                    }
                    Said::Position { ms } if playing => tell(News::At(ms)),
                    Said::Paused { ms, why } => {
                        playing = false;
                        let why = match why.as_str() {
                            "asked" => SingPause::Asked,
                            "output" => SingPause::Output,
                            _ => SingPause::Waiting,
                        };
                        tell(News::Paused(ms, why));
                    }
                    Said::Done { ended: true } => return Ok(()),
                    // Nobody asks it to: closing its input is what ends it.
                    Said::Done { ended: false } => return Err(failed("left the song before its end")),
                    Said::Position { .. } | Said::Other => {}
                }
                continue;
            }
            order = asked.recv(), if ready && input.is_some() => match order {
                Some(asked) => Order::of(asked),
                None => return Err(Failure::Stopped(Stop::Canceled)),
            },
            _ = tick.tick() => {
                quiet += ALIVE;
                if !ready && quiet >= limits.ready {
                    return Err(failed("took too long to open the song"));
                }
                if playing && quiet >= limits.quiet {
                    return Err(failed("stopped answering"));
                }
                if !ready {
                    continue;
                }
                Order::Alive
            }
        };
        if let Some(open) = input.as_mut() {
            if !talk::send(open, &order, limits.quiet).await? {
                // What it said before is still to be read.
                input = None;
            }
        }
    }
}
