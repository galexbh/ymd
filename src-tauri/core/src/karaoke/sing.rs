//! The song that is being sung: runs `ymd-karaoke sing`, which plays it and listens to who sings, and
//! tells how it goes. Its `PROTOCOL.md` describes the conversation.
//!
//! - It pauses by itself when nobody says that the song is still in view, and ends when nobody has
//!   for a while. Pausing closes the microphone.
//! - What the program says is not trusted: it has a limit, and so has the time it takes to answer.
//! - Of a voice, ymd only gets its note and how loud it is.

use super::talk::{self, failed, DELAYS};
use crate::addon::program::{Failure, Limits, PROTOCOL};
use crate::addon::{Gone, Stop};
use crate::model::{SingOrder, SingPause};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::{ChildStdin, ChildStdout};
use tokio::sync::mpsc;
use tokio::time::{Instant, MissedTickBehavior};

/// How far from where it was sent the song can be when it says that it is there, in milliseconds.
const NEAR: u64 = 1000;

/// How often the window hears where the song is, at most.
const OFTEN: Duration = Duration::from_millis(50);

/// To open the song and to answer an order: a sound card that sleeps takes its time.
pub const LIMITS: Limits = Limits {
    ready: Duration::from_secs(30),
    quiet: Duration::from_secs(10),
};

pub struct Request {
    pub exe: PathBuf,
    /// The folder of the song.
    pub song: PathBuf,
    /// How long it is.
    pub total: u64,
    /// Where it goes on from, if it was closed in the middle.
    pub from: u64,
    /// From 0 to 1.
    pub music: f64,
    pub voice: f64,
    /// Nothing for the one that the system uses.
    pub microphone: Option<String>,
    /// How late a voice comes, in milliseconds.
    pub delay: i32,
    pub limits: Limits,
    /// More arguments, such as a file in the place of the microphone.
    #[cfg(feature = "test-support")]
    pub pretend: Vec<std::ffi::OsString>,
}

/// How the song goes now.
pub enum News {
    Playing {
        ms: u64,
        microphone: bool,
    },
    /// It goes on, and is there.
    At(u64),
    Paused(u64, SingPause),
    /// It was sent there. Then it plays, or is in pause.
    Jumped(u64),
    Voice {
        ms: u64,
        note: Option<f64>,
        level: f64,
    },
}

pub enum End {
    /// The song got to its end.
    Over,
    /// Nobody said for a while that it was still in view.
    Alone,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Said {
    Ready {
        protocol: u32,
    },
    Playing {
        ms: u64,
        #[serde(default)]
        microphone: bool,
    },
    Position {
        ms: u64,
    },
    Voice {
        /// With a delay it can be out of the song.
        ms: i64,
        #[serde(default)]
        note: Option<f64>,
        level: f64,
    },
    Paused {
        ms: u64,
        #[serde(default)]
        why: String,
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

/// What the program understands.
#[derive(Serialize)]
#[serde(tag = "do", rename_all = "snake_case")]
enum Order {
    Play { microphone: bool },
    Pause,
    Seek { ms: u64 },
    Volume { music: f64, voice: f64 },
    Delay { ms: i32 },
    Alive,
}

impl Order {
    fn of(order: SingOrder, total: u64) -> Option<Self> {
        Some(match order {
            SingOrder::Play { microphone } => Self::Play { microphone },
            SingOrder::Pause => Self::Pause,
            SingOrder::Seek { ms } => Self::Seek { ms: ms.min(total) },
            SingOrder::Volume { music, voice } => Self::Volume {
                music: volume(music),
                voice: volume(voice),
            },
            SingOrder::Delay { ms } => Self::Delay { ms },
            SingOrder::Alive => Self::Alive,
            // Closing its place is what ends it.
            SingOrder::Stop => return None,
        })
    }

    /// Whether the program says something when it is done. What it is already doing has no answer.
    fn has_answer(&self, playing: bool) -> bool {
        match self {
            Self::Play { .. } => !playing,
            Self::Pause => playing,
            Self::Seek { .. } => true,
            Self::Volume { .. } | Self::Delay { .. } | Self::Alive => false,
        }
    }
}

fn volume(much: f64) -> f64 {
    if much.is_finite() {
        much.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Plays the song until it is over, and says how it ended.
pub async fn run(
    req: &Request,
    orders: mpsc::Receiver<SingOrder>,
    tell: impl FnMut(News),
    gone: Gone,
) -> Result<End, Failure> {
    let mut command = crate::process::command(&req.exe);
    let [music, voice] = [req.music, req.voice].map(|much| volume(much).to_string());
    command.args(["sing", "--protocol", "1", "--song"]);
    command.arg(&req.song);
    command.args(["--music", &music, "--voice", &voice]);
    if let Some(id) = &req.microphone {
        command.args(["--microphone", id]);
    }
    let delay = req.delay.clamp(*DELAYS.start(), *DELAYS.end());
    command.args(["--delay", &delay.to_string()]);
    #[cfg(feature = "test-support")]
    command.args(&req.pretend);
    let talk = |input, out| listen(req, input, out, orders, tell);
    talk::with(command, talk, gone).await
}

/// How long the program has been without saying what it should.
#[derive(Default)]
struct Waiting {
    /// Anything at all.
    quiet: Duration,
    /// The answer to an order.
    asked: Option<Duration>,
    ready: bool,
    playing: bool,
    microphone: bool,
    /// Where it is.
    place: u64,
    /// Where it was sent, until it is there. Several orders in a row can have one answer, and what
    /// it was already saying is no answer.
    sent: Option<u64>,
    /// It goes back to where it was closed, so that is no jump.
    back: bool,
}

impl Waiting {
    /// It plays or is in pause at a place. Gives where it jumped to, if it is there now.
    fn at(&mut self, ms: u64, playing: bool, total: u64) -> Option<u64> {
        // Asked to play at its end, it starts again.
        let again = playing && self.place >= total && ms <= NEAR;
        (self.playing, self.place) = (playing, ms);
        let Some(to) = self.sent else {
            self.asked = None;
            return again.then_some(0);
        };
        if ms.abs_diff(to) > NEAR {
            return None;
        }
        (self.sent, self.asked) = (None, None);
        (!std::mem::take(&mut self.back)).then_some(to)
    }

    /// One more moment. It is counted and not measured: while the computer sleeps the clock goes on,
    /// and the program doesn't.
    fn more(&mut self, step: Duration, limits: Limits) -> Result<(), Failure> {
        self.quiet += step;
        self.asked = self.asked.map(|asked| asked + step);
        if !self.ready && self.quiet >= limits.ready {
            return Err(failed("took too long to open the song"));
        }
        let quiet = self.ready && self.playing && self.quiet >= limits.quiet;
        if quiet || self.asked.is_some_and(|asked| asked >= limits.quiet) {
            return Err(failed("stopped answering"));
        }
        Ok(())
    }
}

/// Gives the program its orders and hears what it says, until it is over.
async fn listen(
    req: &Request,
    input: ChildStdin,
    out: ChildStdout,
    mut orders: mpsc::Receiver<SingOrder>,
    mut tell: impl FnMut(News),
) -> Result<End, Failure> {
    let mut said = std::pin::pin!(talk::said::<Said>(out));
    let mut input = Some(input);
    let step = req.limits.quiet / 20;
    let mut tick = tokio::time::interval(step);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut waiting = Waiting::default();
    let mut told: Option<Instant> = None;
    // With a delay, a voice can be a little out of the song.
    let beyond = i64::try_from(req.total)
        .unwrap_or(i64::MAX)
        .saturating_add(1000);
    loop {
        let line = tokio::select! {
            line = said.next() => line,
            order = orders.recv(), if waiting.ready && input.is_some() => {
                let Some(order) = order else {
                    return Err(Failure::Stopped(Stop::Canceled));
                };
                if let Some(order) = Order::of(order, req.total) {
                    if let Order::Seek { ms } = order {
                        (waiting.sent, waiting.back) = (Some(ms), false);
                    }
                    send(&mut input, &order, &mut waiting, req.limits).await?;
                }
                continue;
            }
            _ = tick.tick() => {
                waiting.more(step, req.limits)?;
                continue;
            }
        };
        waiting.quiet = Duration::ZERO;
        match talk::heard(line)? {
            Said::Ready { protocol } if protocol != PROTOCOL => {
                return Err(failed(&format!("speaks protocol {protocol}")));
            }
            Said::Ready { .. } if waiting.ready => return Err(failed("started twice")),
            Said::Ready { .. } => {
                waiting.ready = true;
                if req.from > 0 {
                    // It is not in its place until it says so, and going back to it is no jump.
                    let ms = req.from.min(req.total);
                    (waiting.sent, waiting.back) = (Some(ms), true);
                    send(&mut input, &Order::Seek { ms }, &mut waiting, req.limits).await?;
                } else {
                    tell(News::Paused(0, SingPause::Asked));
                }
            }
            Said::Error { kind, .. } if waiting.ready && kind == "silence" => {
                return Ok(End::Alone)
            }
            Said::Error { kind, detail } => return Err(talk::error(&kind, &detail)),
            Said::Playing { .. }
            | Said::Position { .. }
            | Said::Voice { .. }
            | Said::Paused { .. }
            | Said::Done
                if !waiting.ready =>
            {
                return Err(failed("did not say that it started"));
            }
            Said::Playing { ms, microphone } => {
                let ms = ms.min(req.total);
                waiting.microphone = microphone;
                told = Some(Instant::now());
                if let Some(ms) = waiting.at(ms, true, req.total) {
                    tell(News::Jumped(ms));
                }
                tell(News::Playing { ms, microphone });
            }
            Said::Paused { ms, why } => {
                let ms = ms.min(req.total);
                if let Some(ms) = waiting.at(ms, false, req.total) {
                    tell(News::Jumped(ms));
                }
                let why = match why.as_str() {
                    "output" => SingPause::Output,
                    "microphone" => SingPause::Microphone,
                    "permission" => SingPause::Permission,
                    "silence" => SingPause::Silence,
                    _ => SingPause::Asked,
                };
                tell(News::Paused(ms, why));
            }
            // With an order under way it is still the place it is leaving.
            Said::Position { ms } if waiting.playing && waiting.asked.is_none() => {
                waiting.place = ms.min(req.total);
                if told.is_none_or(|told| told.elapsed() >= OFTEN) {
                    told = Some(Instant::now());
                    tell(News::At(waiting.place));
                }
            }
            Said::Voice { ms, note, level }
                if !talk::is_voice(note, level) || !(-1000..=beyond).contains(&ms) =>
            {
                return Err(failed("hears what nobody can sing"));
            }
            Said::Voice { ms, note, level }
                if waiting.playing && waiting.microphone && waiting.asked.is_none() =>
            {
                let ms = u64::try_from(ms).ok().filter(|ms| *ms <= req.total);
                if let Some(ms) = ms {
                    tell(News::Voice { ms, note, level });
                }
            }
            Said::Done => {
                // Sent to its end, it has nothing else to say.
                if let Some(ms) = waiting.sent {
                    tell(News::Jumped(ms));
                }
                return Ok(End::Over);
            }
            Said::Position { .. } | Said::Voice { .. } | Said::Other => {}
        }
    }
}

/// Gives the program an order, unless it is gone.
async fn send(
    input: &mut Option<ChildStdin>,
    order: &Order,
    waiting: &mut Waiting,
    limits: Limits,
) -> Result<(), Failure> {
    if order.has_answer(waiting.playing) {
        waiting.asked = Some(Duration::ZERO);
    }
    let sent = match input.as_mut() {
        Some(input) => talk::send(input, order, limits.quiet).await?,
        None => false,
    };
    if !sent {
        // What it said before is still to be read.
        *input = None;
    }
    Ok(())
}
