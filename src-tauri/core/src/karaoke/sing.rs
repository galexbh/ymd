//! The song that is being sung: runs `ymd-karaoke sing`, which plays it and listens to who sings, and
//! tells how it goes. Its `PROTOCOL.md` describes the conversation.
//!
//! - It pauses by itself when nobody says that the song is still in view, and ends when nobody has
//!   for a while. Pausing closes the microphone.
//! - What the program says is not trusted: it has a limit, and so has the time it takes to answer.
//! - Of a voice, ymd only gets its note and how loud it is, unless it is for others: then it gets the
//!   voice too, compressed, and only while who sings wants to be heard.

use super::share::Packet;
use super::talk::{self, failed, DELAYS};
use crate::addon::program::{Failure, Limits, PROTOCOL};
use crate::addon::{Gone, Stop};
use crate::model::{SingOrder, SingPause, SongKey};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::{ChildStdin, ChildStdout};
use tokio::sync::{mpsc, watch};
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
    /// Whether the noise that never stops is taken out of what the microphone hears.
    pub clean: bool,
    /// The one it sounds in, which can change while it plays. Nothing for a song that is sung for
    /// others: it sounds in its own one, as everybody has it.
    pub key: Option<watch::Receiver<SongKey>>,
    /// It is sung for others, and whether they hear the voice. Without this it never leaves the
    /// program.
    pub share: Option<watch::Receiver<bool>>,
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
    /// A tenth of a second for others. It can begin a little before the song does.
    Sound {
        ms: i64,
        opus: Vec<Packet>,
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
    Sound {
        ms: i64,
        opus: Vec<Packet>,
    },
    Paused {
        ms: u64,
        #[serde(default)]
        why: String,
    },
    Done {
        /// The song got to its end.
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

/// What the program understands.
#[derive(Serialize)]
#[serde(tag = "do", rename_all = "snake_case")]
enum Order {
    Play { microphone: bool },
    Pause,
    Seek { ms: u64 },
    Volume { music: f64, voice: f64 },
    Delay { ms: i32 },
    Key { semitones: i8 },
    Share { on: bool },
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
}

pub(super) fn volume(much: f64) -> f64 {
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
    command.args(["--clean", talk::on_or_off(req.clean)]);
    let mut key = req.key.clone();
    if let Some(key) = &mut key {
        let key = *key.borrow_and_update();
        if key != SongKey::ORIGINAL {
            command.args(["--key", &key.semitones().to_string()]);
        }
    }
    let mut share = req.share.clone();
    if let Some(share) = &mut share {
        let heard = *share.borrow_and_update();
        command.args(["--share", talk::on_or_off(heard)]);
    }
    #[cfg(feature = "test-support")]
    command.args(&req.pretend);
    let asks = Asks { orders, key, share };
    let talk = |input, out| listen(req, input, out, asks, tell);
    talk::with(command, talk, gone).await
}

/// What it is asked for while it is open.
struct Asks {
    orders: mpsc::Receiver<SingOrder>,
    key: Option<watch::Receiver<SongKey>>,
    share: Option<watch::Receiver<bool>>,
}

/// How long the program has been without saying what it should.
#[derive(Default)]
struct Waiting {
    /// Anything at all.
    quiet: Duration,
    /// The answer to an order.
    asked: Option<Duration>,
    /// Whether that is to play or to be in pause, if it is one of those. It is the last one that was
    /// asked for: the program may still have to answer the one before.
    wanted: Option<bool>,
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
    /// The program is given an order. What it is already doing has no answer.
    fn asks(&mut self, order: &Order) {
        match *order {
            Order::Play { .. } if self.playing && self.wanted.is_none() => return,
            Order::Pause if !self.playing && self.wanted.is_none() => return,
            Order::Play { .. } => self.wanted = Some(true),
            Order::Pause => self.wanted = Some(false),
            Order::Seek { ms } => (self.sent, self.back) = (Some(ms), false),
            // While it plays, another key makes it say again that it does, in the same place. In pause
            // it says nothing, nor when it had that one: nobody can wait for it.
            Order::Key { .. } => return,
            Order::Volume { .. } | Order::Delay { .. } | Order::Share { .. } | Order::Alive => {
                return
            }
        }
        self.asked = Some(Duration::ZERO);
    }

    /// It plays at a place. Gives where it jumped to, if it is there now.
    fn plays(&mut self, ms: u64, total: u64) -> Option<u64> {
        // Asked to play at its end, it starts again.
        let again = self.sent.is_none() && self.place >= total && ms <= NEAR;
        self.playing = true;
        if self.wanted == Some(true) {
            self.wanted = None;
        }
        self.at(ms).or(again.then_some(0))
    }

    /// It is in pause at a place: `asked`, or because it could not go on. Gives where it jumped to,
    /// if it is there now.
    fn pauses(&mut self, ms: u64, asked: bool) -> Option<u64> {
        self.playing = false;
        // One that was asked for came before what it was told to play.
        if self.wanted == Some(false) || !asked {
            self.wanted = None;
        }
        self.at(ms)
    }

    fn at(&mut self, ms: u64) -> Option<u64> {
        self.place = ms;
        let there = self.sent.take_if(|to| ms.abs_diff(*to) <= NEAR);
        if self.sent.is_none() && self.wanted.is_none() {
            self.asked = None;
        }
        there.filter(|_| !std::mem::take(&mut self.back))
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

/// What something is now, once it changes: of several changes in a row, only the last one. Never if
/// nobody can change it.
async fn changed<T: Copy>(what: &mut Option<watch::Receiver<T>>) -> T {
    if let Some(what) = what {
        if what.changed().await.is_ok() {
            return *what.borrow_and_update();
        }
    }
    std::future::pending().await
}

/// Gives the program its orders and hears what it says, until it is over.
async fn listen(
    req: &Request,
    input: ChildStdin,
    out: ChildStdout,
    asks: Asks,
    mut tell: impl FnMut(News),
) -> Result<End, Failure> {
    let Asks {
        mut orders,
        mut key,
        mut share,
    } = asks;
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
            key = changed(&mut key), if waiting.ready && input.is_some() => {
                let semitones = key.semitones();
                send(&mut input, &Order::Key { semitones }, &mut waiting, req.limits).await?;
                continue;
            }
            on = changed(&mut share), if waiting.ready && input.is_some() => {
                send(&mut input, &Order::Share { on }, &mut waiting, req.limits).await?;
                continue;
            }
            line = said.next() => line,
            order = orders.recv(), if waiting.ready && input.is_some() => {
                let Some(order) = order else {
                    return Err(Failure::Stopped(Stop::Canceled));
                };
                if let Some(order) = Order::of(order, req.total) {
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
                    send(&mut input, &Order::Seek { ms }, &mut waiting, req.limits).await?;
                    waiting.back = true;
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
            | Said::Sound { .. }
            | Said::Paused { .. }
            | Said::Done { .. }
                if !waiting.ready =>
            {
                return Err(failed("did not say that it started"));
            }
            Said::Playing { ms, microphone } => {
                let ms = ms.min(req.total);
                waiting.microphone = microphone;
                told = Some(Instant::now());
                if let Some(ms) = waiting.plays(ms, req.total) {
                    tell(News::Jumped(ms));
                }
                tell(News::Playing { ms, microphone });
            }
            Said::Paused { ms, why } => {
                let ms = ms.min(req.total);
                if let Some(ms) = waiting.pauses(ms, why == "asked") {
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
            Said::Sound { .. } if share.is_none() => {
                return Err(failed("says a voice that nobody asked for"));
            }
            Said::Sound { ms, .. } if !(-1000..=beyond).contains(&ms) => {
                return Err(failed("hears a voice out of the song"));
            }
            Said::Sound { ms, opus } if waiting.playing && waiting.asked.is_none() => {
                tell(News::Sound { ms, opus });
            }
            // Nobody asks it to: closing its input is what ends it.
            Said::Done { ended: false } => return Err(failed("left the song before its end")),
            Said::Done { ended: true } => {
                // Sent to its end, it has nothing else to say.
                if let Some(ms) = waiting.sent {
                    tell(News::Jumped(ms));
                }
                return Ok(End::Over);
            }
            Said::Position { .. } | Said::Voice { .. } | Said::Sound { .. } | Said::Other => {}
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
    waiting.asks(order);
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

#[cfg(test)]
mod tests {
    use super::*;

    const PLAY: Order = Order::Play { microphone: true };
    const SEEK: Order = Order::Seek { ms: 5000 };
    const KEY: Order = Order::Key { semitones: -2 };

    enum Step {
        Asks(Order),
        Plays(u64),
        Pauses(u64),
        /// It is in pause because it could not go on.
        Fails(u64),
    }

    /// An order that is not answered ends the song, and one that has no answer must not.
    #[test]
    fn what_was_asked_is_waited_for_until_it_is_answered() {
        use Order::Pause;
        use Step::{Asks, Fails, Pauses, Plays};
        let cases = [
            (
                "one by one",
                vec![
                    (Asks(PLAY), true),
                    (Plays(0), false),
                    (Asks(PLAY), false),
                    (Asks(Pause), true),
                    (Pauses(0), false),
                    (Asks(Pause), false),
                    (Asks(Order::Alive), false),
                ],
            ),
            (
                "to play, right after a pause",
                vec![
                    (Asks(PLAY), true),
                    (Plays(0), false),
                    (Asks(Pause), true),
                    (Asks(PLAY), true),
                    (Pauses(0), true),
                    (Plays(0), false),
                ],
            ),
            (
                "to play, right after a jump",
                vec![
                    (Asks(SEEK), true),
                    (Asks(PLAY), true),
                    (Pauses(5000), true),
                    (Plays(5000), false),
                ],
            ),
            (
                "to pause before it sounds",
                vec![
                    (Asks(PLAY), true),
                    (Asks(Pause), true),
                    (Plays(0), true),
                    (Pauses(0), false),
                ],
            ),
            (
                "three in a row",
                vec![
                    (Asks(PLAY), true),
                    (Plays(0), false),
                    (Asks(Pause), true),
                    (Asks(PLAY), true),
                    (Asks(Pause), true),
                    (Pauses(0), false),
                    (Plays(0), false),
                    (Pauses(0), false),
                ],
            ),
            (
                "a microphone that does not open, and a jump",
                vec![
                    (Asks(PLAY), true),
                    (Fails(0), false),
                    (Asks(SEEK), true),
                    (Pauses(5000), false),
                ],
            ),
            (
                "another key, which it can say nothing of",
                vec![
                    (Asks(KEY), false),
                    (Asks(PLAY), true),
                    (Plays(0), false),
                    (Asks(KEY), false),
                    (Plays(4000), false),
                    (Asks(Pause), true),
                    (Plays(4100), true),
                    (Pauses(4100), false),
                    (Asks(KEY), false),
                ],
            ),
            (
                "another key before it gets to where it was sent",
                vec![
                    (Asks(PLAY), true),
                    (Plays(0), false),
                    (Asks(KEY), false),
                    (Asks(SEEK), true),
                    (Plays(1200), true),
                    (Plays(5000), false),
                ],
            ),
            (
                "it was in pause already when it was asked to",
                vec![
                    (Asks(PLAY), true),
                    (Plays(0), false),
                    (Asks(Pause), true),
                    (Asks(PLAY), true),
                    (Fails(0), false),
                    (Plays(0), false),
                ],
            ),
        ];
        for (what, steps) in cases {
            let mut waiting = Waiting::default();
            for (n, (step, waits)) in steps.into_iter().enumerate() {
                let jumped = match step {
                    Asks(order) => {
                        waiting.asks(&order);
                        None
                    }
                    Plays(ms) => waiting.plays(ms, 100_000),
                    Pauses(ms) => waiting.pauses(ms, true),
                    Fails(ms) => waiting.pauses(ms, false),
                };
                assert_eq!(waiting.asked.is_some(), waits, "{what}: {n}");
                assert!(jumped.is_none_or(|ms| ms == 5000), "{what}: {n}");
            }
        }
    }
}
