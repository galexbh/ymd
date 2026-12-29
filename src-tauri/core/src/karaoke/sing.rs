//! The song that is being sung: runs `ymd-karaoke sing`, which plays it, and tells how it goes. Its
//! `PROTOCOL.md` describes the conversation.
//!
//! - One song at a time. Opening another one closes the one there was.
//! - Leaving its place is what closes it: that drops the only sender of the channel its work
//!   watches (`Gone`), and the program ends when nobody can give it orders any more.
//! - It pauses by itself when nobody says that the song is still in view, and ends when nobody has
//!   for a while. So `alive` only goes through here: ymd never says it on its own, or the song would
//!   go on without a window. And it does not go through while the window is hidden, as the page in it
//!   may not know that it is.
//! - What the program says is not trusted: it has a limit, and so has the time it takes to answer.
//! - How the song goes is told with its place held, so that it comes out in order and nothing is
//!   said of a song that was closed. Who hears it must not ask for anything.

use crate::addon::program::{self, Failure, Limits, Lines, Silence, PROTOCOL};
use crate::addon::{runs, Gone, Stop};
use crate::model::{
    CmdResult, CommandError, ErrorCode, JobId, SingOrder, SingPause, SingPhase, SingState,
};
use futures_util::{stream, StreamExt};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::{ChildStdin, ChildStdout};
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, MissedTickBehavior};

const NAME: &str = "the karaoke program";

/// Orders that wait for the program to read them.
const ORDERS: usize = 64;
/// How often the window hears where the song is, at most.
const OFTEN: Duration = Duration::from_millis(50);

/// To open the song and to answer an order: a sound card that sleeps takes its time.
pub const LIMITS: Limits = Limits {
    ready: Duration::from_secs(30),
    quiet: Duration::from_secs(10),
};

struct Song {
    state: SingState,
    folder: JobId,
    orders: mpsc::Sender<SingOrder>,
    _alive: watch::Sender<()>,
}

#[derive(Default)]
struct Place {
    song: Option<Song>,
    closed: bool,
    /// Nobody can see the window.
    hidden: bool,
}

/// Where the song that is being sung is, if there is one.
pub struct Stage {
    place: Mutex<Place>,
    announce: Box<dyn Fn(&SingState) + Send + Sync>,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl Stage {
    pub fn new(announce: impl Fn(&SingState) + Send + Sync + 'static) -> Self {
        Self {
            place: Mutex::default(),
            announce: Box::new(announce),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Place> {
        self.place.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn end(&self, song: Option<Song>, how: impl FnOnce(&mut SingState)) {
        if let Some(mut song) = song {
            (song.state.phase, song.state.at) = (SingPhase::Ended, now());
            song.state.why = None;
            how(&mut song.state);
            (self.announce)(&song.state);
        }
    }

    /// Makes room for a song. Nothing when ymd is closing.
    pub fn open(
        &self,
        item_id: i64,
        folder: JobId,
    ) -> Option<(SingState, Gone, mpsc::Receiver<SingOrder>)> {
        let mut place = self.lock();
        if place.closed {
            return None;
        }
        self.end(place.song.take(), |_| {});
        let state = SingState {
            run_id: JobId::new_v4(),
            item_id,
            phase: SingPhase::Loading,
            ms: 0,
            at: now(),
            why: None,
            error: None,
        };
        let (alive, gone) = watch::channel(());
        let (orders, received) = mpsc::channel(ORDERS);
        place.song = Some(Song {
            state: state.clone(),
            folder,
            orders,
            _alive: alive,
        });
        (self.announce)(&state);
        Some((state, Gone::new(gone), received))
    }

    /// Closes the song, if it is one of those. It is known by its folder and by how it goes.
    pub fn close(&self, which: impl Fn(&JobId, &SingState) -> bool) {
        let mut place = self.lock();
        let song = place.song.take_if(|song| which(&song.folder, &song.state));
        self.end(song, |_| {});
    }

    /// Whether somebody can see the window. When they no longer can, the song pauses.
    pub fn in_view(&self, seen: bool) {
        let mut place = self.lock();
        let hides = !seen && !place.hidden;
        place.hidden = !seen;
        let song = place.song.as_ref().filter(|_| hides);
        let paused = song.map(|song| song.orders.try_send(SingOrder::Pause));
        if let Some(Err(mpsc::error::TrySendError::Full(_))) = paused {
            // It does not listen: better no song than one that goes on.
            let song = place.song.take();
            self.end(song, |_| {});
        }
    }

    /// From here on there are no more songs.
    pub fn shut(&self) {
        self.lock().closed = true;
        self.close(|_, _| true);
    }

    /// The folder of the song.
    pub fn now(&self) -> Option<JobId> {
        self.lock().song.as_ref().map(|song| song.folder)
    }

    /// Gives an order to the song, and says whether it gets it. One for a song that is over does
    /// nothing, and neither does one to go on while nobody can see the window.
    pub fn order(&self, run_id: &JobId, order: SingOrder) -> CmdResult<bool> {
        if matches!(order, SingOrder::Stop) {
            self.close(|_, state| state.run_id == *run_id);
            return Ok(true);
        }
        let place = self.lock();
        if place.hidden && matches!(order, SingOrder::Play | SingOrder::Alive) {
            return Ok(false);
        }
        let song = place.song.as_ref();
        let Some(song) = song.filter(|song| song.state.run_id == *run_id) else {
            return Ok(false);
        };
        match song.orders.try_send(order) {
            Ok(()) => Ok(true),
            Err(mpsc::error::TrySendError::Closed(_)) => Ok(false),
            Err(mpsc::error::TrySendError::Full(_)) => {
                let why = format!("{NAME} does not answer");
                Err(CommandError::new(ErrorCode::KaraokeFailed, why))
            }
        }
    }

    fn tell(&self, run_id: &JobId, news: News) {
        let mut place = self.lock();
        let song = place.song.as_mut();
        if let Some(song) = song.filter(|song| song.state.run_id == *run_id) {
            let (phase, ms, why) = match news {
                News::Playing(ms) => (SingPhase::Playing, ms, None),
                News::Paused(ms, why) => (SingPhase::Paused, ms, Some(why)),
            };
            let state = &mut song.state;
            (state.phase, state.ms, state.why, state.at) = (phase, ms, why, now());
            (self.announce)(state);
        }
    }

    /// Plays the song until it is over, and says how it ended.
    pub async fn perform(
        &self,
        run_id: &JobId,
        song: &Request,
        orders: mpsc::Receiver<SingOrder>,
        gone: Gone,
    ) {
        let ended = play(song, orders, |news| self.tell(run_id, news), gone).await;
        self.finish(run_id, song.total, ended);
    }

    pub fn finish(&self, run_id: &JobId, total: u64, ended: Result<End, Failure>) {
        let mut place = self.lock();
        let song = place.song.take_if(|song| song.state.run_id == *run_id);
        let outcome = match &ended {
            Ok(_) => "done",
            Err(Failure::Stopped(Stop::Canceled)) => "closed",
            Err(_) => "error",
        };
        self.end(song, |state| match ended {
            Ok(End::Over) => state.ms = total,
            Ok(End::Alone) => state.why = Some(SingPause::Silence),
            Err(Failure::Stopped(Stop::Canceled)) => {}
            Err(Failure::Stopped(Stop::Failed(e))) => fail(state, e),
            Err(Failure::Broken(why) | Failure::Failed(why)) => {
                fail(state, CommandError::new(ErrorCode::KaraokeFailed, why));
            }
        });
        tracing::info!(outcome, "song finished");
    }
}

fn fail(state: &mut SingState, error: CommandError) {
    state.phase = SingPhase::Error;
    state.error = Some(runs::reason(error, ErrorCode::KaraokeFailed));
}

pub struct Request {
    pub exe: PathBuf,
    /// The folder of the song.
    pub song: PathBuf,
    /// How long it is.
    pub total: u64,
    /// From 0 to 1.
    pub music: f64,
    pub voice: f64,
    pub limits: Limits,
}

/// How the song goes now.
enum News {
    Playing(u64),
    Paused(u64, SingPause),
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
    },
    Position {
        ms: u64,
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
    Alive,
}

impl Order {
    fn of(order: SingOrder, total: u64) -> Option<Self> {
        Some(match order {
            SingOrder::Play => Self::Play { microphone: false },
            SingOrder::Pause => Self::Pause,
            SingOrder::Seek { ms } => Self::Seek { ms: ms.min(total) },
            SingOrder::Volume { music, voice } => Self::Volume {
                music: volume(music),
                voice: volume(voice),
            },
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
            Self::Volume { .. } | Self::Alive => false,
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

fn failed(why: &str) -> Failure {
    Failure::Failed(format!("{NAME} {why}"))
}

fn error(kind: &str, detail: &str) -> Failure {
    let detail = program::detail(&format!("{kind}: {detail}"));
    match kind {
        "song" => Failure::Stopped(CommandError::new(ErrorCode::SongDamaged, detail).into()),
        _ => Failure::Failed(detail),
    }
}

/// Runs the program with normal priority: what it plays cannot wait for anything else.
async fn play(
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
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| failed(&format!("could not start: {e}")))?;
    let (Some(input), Some(out)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(failed("cannot be talked to"));
    };
    let ended = tokio::select! {
        ended = talk(req, input, out, orders, tell) => ended,
        () = gone.wait() => Err(Failure::Stopped(Stop::Canceled)),
    };
    // Without anybody to give it orders, it ends by itself. One that went wrong may not, and whoever
    // sings is waiting to know.
    let limit = crate::process::PIPE_GRACE;
    let closed = matches!(&ended, Ok(_) | Err(Failure::Stopped(_)))
        && tokio::time::timeout(limit, child.wait()).await.is_ok();
    if !closed {
        crate::process::kill_tree(&mut child).await;
    }
    ended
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
}

impl Waiting {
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
async fn talk(
    req: &Request,
    input: ChildStdin,
    out: ChildStdout,
    mut orders: mpsc::Receiver<SingOrder>,
    mut tell: impl FnMut(News),
) -> Result<End, Failure> {
    // In pause it says nothing, for as long as it lasts: `Waiting` knows when it should.
    let lines = Lines::new(out, Duration::MAX);
    // A line that is half read stays in here while something else happens.
    let said = stream::unfold(lines, |mut lines| async {
        Some((lines.next::<Said>().await, lines))
    });
    let mut said = std::pin::pin!(said);
    let mut input = Some(input);
    let step = req.limits.quiet / 20;
    let mut tick = tokio::time::interval(step);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut waiting = Waiting::default();
    let mut told: Option<Instant> = None;
    loop {
        let line = tokio::select! {
            line = said.next() => line,
            order = orders.recv(), if waiting.ready && input.is_some() => {
                let Some(order) = order else {
                    return Err(Failure::Stopped(Stop::Canceled));
                };
                if let Some(order) = Order::of(order, req.total) {
                    if order.has_answer(waiting.playing) {
                        waiting.asked = Some(Duration::ZERO);
                    }
                    let sent = match input.as_mut() {
                        Some(input) => send(input, &order, req.limits.quiet).await?,
                        None => false,
                    };
                    if !sent {
                        // It is gone. What it said before is still to be read.
                        input = None;
                    }
                }
                continue;
            }
            _ = tick.tick() => {
                waiting.more(step, req.limits)?;
                continue;
            }
        };
        let said = match line {
            Some(Ok(said)) => said,
            Some(Err(Silence::Senseless(why))) => return Err(failed(&why)),
            Some(Err(Silence::Over | Silence::TooLong)) | None => {
                return Err(failed("ended without a word"))
            }
        };
        waiting.quiet = Duration::ZERO;
        match said {
            Said::Ready { protocol } if protocol != PROTOCOL => {
                return Err(failed(&format!("speaks protocol {protocol}")));
            }
            Said::Ready { .. } if waiting.ready => return Err(failed("started twice")),
            Said::Ready { .. } => {
                waiting.ready = true;
                tell(News::Paused(0, SingPause::Asked));
            }
            Said::Error { kind, .. } if waiting.ready && kind == "silence" => {
                return Ok(End::Alone)
            }
            Said::Error { kind, detail } => return Err(error(&kind, &detail)),
            Said::Playing { .. } | Said::Position { .. } | Said::Paused { .. } | Said::Done
                if !waiting.ready =>
            {
                return Err(failed("did not say that it started"));
            }
            Said::Playing { ms } => {
                (waiting.playing, waiting.asked) = (true, None);
                told = Some(Instant::now());
                tell(News::Playing(ms.min(req.total)));
            }
            Said::Paused { ms, why } => {
                (waiting.playing, waiting.asked) = (false, None);
                let why = match why.as_str() {
                    "output" => SingPause::Output,
                    "silence" => SingPause::Silence,
                    _ => SingPause::Asked,
                };
                tell(News::Paused(ms.min(req.total), why));
            }
            // With an order under way it is still the place it is leaving.
            Said::Position { ms } if waiting.playing && waiting.asked.is_none() => {
                if told.is_none_or(|told| told.elapsed() >= OFTEN) {
                    told = Some(Instant::now());
                    tell(News::Playing(ms.min(req.total)));
                }
            }
            Said::Done => return Ok(End::Over),
            Said::Position { .. } | Said::Other => {}
        }
    }
}

/// Whether the program could take the order.
async fn send(input: &mut ChildStdin, order: &Order, limit: Duration) -> Result<bool, Failure> {
    let mut line = serde_json::to_vec(order).map_err(|e| failed(&e.to_string()))?;
    line.push(b'\n');
    let write = async {
        input.write_all(&line).await?;
        input.flush().await
    };
    match tokio::time::timeout(limit, write).await {
        Ok(written) => Ok(written.is_ok()),
        Err(_) => Err(failed("does not read what it is asked")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Better no song than one that goes on with nobody in front.
    #[test]
    fn one_that_cannot_be_told_to_pause_is_closed() {
        let told: Arc<Mutex<Vec<SingPhase>>> = Arc::default();
        let hears = Arc::clone(&told);
        let stage = Stage::new(move |state| hears.lock().unwrap().push(state.phase));
        let (song, _gone, orders) = stage.open(1, JobId::new_v4()).unwrap();
        for _ in 0..ORDERS {
            stage.order(&song.run_id, SingOrder::Pause).unwrap();
        }
        let full = stage.order(&song.run_id, SingOrder::Pause).unwrap_err();
        assert_eq!(full.code, ErrorCode::KaraokeFailed);
        assert!(stage.now().is_some());
        stage.in_view(false);
        assert!(stage.now().is_none());
        assert_eq!(
            *told.lock().unwrap(),
            [SingPhase::Loading, SingPhase::Ended]
        );
        drop(orders);
    }
}
