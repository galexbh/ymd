//! A room that is on: it has the clock, the connection and the stage, and does what the room says that
//! there is to do ([`super::room`]).
//!
//! - Everything that happens goes through [`Live::change`], one thing at a time and in order. The
//!   window is told at the end of each one, if the room is another one.
//! - Its place is held meanwhile, and that of the stage of Karaoke is taken inside of it. So what
//!   comes out of the stage never asks for this one: it goes to the queue, or waits in a channel.
//! - The window is told at once of what the person does, and of what the others say, some times in a
//!   second: they can say a lot more than what anybody sees.
//! - It is over once: who left, the time or the server. Then nothing of it is left working.

mod song;
mod turn;

pub use song::Work;

use super::calm::Calm;
use super::copies::Own;
use super::invite::Invitation;
use super::link::{Link, News, Refused};
use super::parts::Parts;
use super::queue::Queue;
use super::room::{Do, State};
use super::wire::FromServer;
use super::RoomsEnv;
use crate::karaoke::Karaoke;
use crate::model::{CmdResult, CommandError, JobId, Room, RoomOut, RoomPhase};
use song::Getting;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{sleep, sleep_until, Instant};
use turn::Finished;

/// What the server has to end a room whose time is over, before ymd does.
const GRACE: Duration = Duration::from_secs(15);
/// How often the window is told of what the others say.
const SHOWS_EVERY: Duration = Duration::from_millis(50);

pub struct Live {
    env: Arc<dyn RoomsEnv>,
    karaoke: Arc<Karaoke>,
    queue: Arc<Queue>,
    /// Whether the others hear who sings here.
    voice: watch::Sender<bool>,
    /// The own copy of the song has to be looked at.
    look: Calm<()>,
    /// All the parts of the song came.
    unpack: Calm<(u32, Parts, u64)>,
    /// How what was sung here for others ended.
    finished: mpsc::UnboundedSender<Finished>,
    over: watch::Sender<bool>,
    inner: Mutex<Inner>,
}

struct Inner {
    state: State,
    /// Only of the host.
    invitation: Option<Invitation>,
    link: Option<Link>,
    /// The window knows that there is a room.
    told: bool,
    /// The room is another one than that of the window, and when it was told of it.
    changed: bool,
    shown: Instant,
    /// The copy that is played here, and of which song of the room it is.
    own: Option<(u32, Own)>,
    /// The entry that the host chose.
    chosen: Option<i64>,
    /// The last thing that was sung here for others.
    sung: Option<turn::Run>,
    /// What is heard of who sings somewhere else.
    heard: Option<turn::Run>,
    /// When something of somebody else was opened here for the last time.
    opened: Option<Instant>,
    getting: Option<Getting>,
}

/// What the tasks of a room need, besides the room.
pub struct Works {
    pub news: mpsc::Receiver<News>,
    pub finished: mpsc::UnboundedReceiver<Finished>,
    /// To be told once that somebody is in, or at the door, or that there is no way.
    pub entered: oneshot::Sender<CmdResult<()>>,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl Live {
    pub fn new(
        env: Arc<dyn RoomsEnv>,
        karaoke: Arc<Karaoke>,
        queue: Arc<Queue>,
        state: State,
        invitation: Option<Invitation>,
        link: Link,
    ) -> (Arc<Self>, mpsc::UnboundedReceiver<Finished>) {
        let (finished, ends) = mpsc::unbounded_channel();
        let inner = Inner {
            state,
            invitation,
            link: Some(link),
            told: false,
            changed: false,
            shown: Instant::now(),
            own: None,
            chosen: None,
            sung: None,
            heard: None,
            opened: None,
            getting: None,
        };
        let live = Self {
            env,
            karaoke,
            queue,
            voice: watch::Sender::new(true),
            look: Calm::default(),
            unpack: Calm::default(),
            finished,
            over: watch::Sender::new(false),
            inner: Mutex::new(inner),
        };
        (Arc::new(live), ends)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn room(&self) -> Room {
        self.lock().state.room().clone()
    }

    /// Whether there is still something to leave.
    pub fn is_on(&self) -> bool {
        !*self.over.borrow()
    }

    /// Until the room is over.
    fn ended(&self) -> impl Future<Output = ()> + Send + 'static {
        let mut over = self.over.subscribe();
        async move {
            // It only fails when the room is gone, which is the same.
            let _ = over.wait_for(|over| *over).await;
        }
    }

    /// Something happens: does what comes of it, and tells the window.
    fn change<T>(
        self: &Arc<Self>,
        what: impl FnOnce(&mut Inner) -> CmdResult<(T, Vec<Do>)>,
    ) -> CmdResult<T> {
        let mut inner = self.lock();
        let gives = self.changes(&mut inner, what)?;
        self.shows(&mut inner);
        Ok(gives)
    }

    fn changes<T>(
        self: &Arc<Self>,
        inner: &mut Inner,
        what: impl FnOnce(&mut Inner) -> CmdResult<(T, Vec<Do>)>,
    ) -> CmdResult<T> {
        let before = inner.state.room().clone();
        inner.state.at(now());
        let (gives, to_do) = what(inner)?;
        for one in to_do {
            self.does(inner, one);
        }
        inner.forgets_song();
        inner.changed |= *inner.state.room() != before;
        Ok(gives)
    }

    /// Tells the window how the room is, if it does not know.
    fn shows(&self, inner: &mut Inner) {
        if inner.told && inner.changed {
            (inner.changed, inner.shown) = (false, Instant::now());
            self.env.changed(inner.state.room());
        }
    }

    /// When the window has to be told of what the others said, if it was not yet.
    fn shows_at(&self) -> Option<Instant> {
        let inner = self.lock();
        let waits = inner.told && inner.changed;
        waits.then(|| inner.shown + SHOWS_EVERY)
    }

    /// The same as [`Live::change`], for what the others say. The window is told now if it was not
    /// told right before, and if not [`Live::run`] does it later.
    fn hears_that(self: &Arc<Self>, what: impl FnOnce(&mut Inner) -> Vec<Do>) {
        let mut inner = self.lock();
        let phase = inner.state.room().phase;
        // Nothing here fails.
        let _ = self.changes(&mut inner, |inner| Ok(((), what(inner))));
        if inner.state.room().phase != phase || inner.shown.elapsed() >= SHOWS_EVERY {
            self.shows(&mut inner);
        }
    }

    /// The same for what the person asks of the room.
    pub fn asks(
        self: &Arc<Self>,
        what: impl FnOnce(&mut State) -> CmdResult<Vec<Do>>,
    ) -> CmdResult<()> {
        self.change(|inner| Ok(((), what(&mut inner.state)?)))
    }

    /// The same for what just happens.
    fn happens(self: &Arc<Self>, what: impl FnOnce(&mut State) -> Vec<Do>) {
        // Nothing here fails.
        let _ = self.asks(|state| Ok(what(state)));
    }

    fn does(self: &Arc<Self>, inner: &mut Inner, one: Do) {
        // Before being in there is nobody to hear it, and everything is told once they are.
        let is_in = inner.state.room().phase == RoomPhase::In;
        match one {
            Do::Ask(asked) => self.queue.ask(asked),
            Do::Say(to, said) if is_in => self.queue.say(to, &said),
            Do::SayLast(to, said) if is_in => self.queue.say_after_voice(to, &said),
            Do::Tell(to, order) if is_in => self.queue.tell(to, &order),
            Do::Hand(to, song, texts) if is_in => self.queue.hand(to, song, texts),
            Do::Say(..) | Do::SayLast(..) | Do::Tell(..) | Do::Hand(..) => {}
            Do::Unpack(song, parts, ms) => self.unpack.put((song, parts, ms)),
            Do::Look => self.look.put(()),
            Do::Hear(go, beat) => self.hears(inner, go, beat),
            Do::Over(go) => self.hears_end(inner, go),
            Do::Hush => {
                self.stops_hearing(inner);
                self.queue.hush();
                self.karaoke.hush();
            }
            Do::Rest => {
                self.stops_hearing(inner);
                self.queue.hush();
                self.karaoke.rest();
            }
            Do::Close => {
                if let Some(link) = inner.link.take() {
                    tokio::spawn(link.leave());
                }
                self.over.send_replace(true);
            }
        }
    }

    // ───────────── What the person does ─────────────

    /// Leaves, and waits until the server knows, but not for long.
    pub async fn leave(self: &Arc<Self>) {
        let link = {
            let mut inner = self.lock();
            // Whoever leaves knows it.
            inner.told = false;
            inner.link.take()
        };
        self.happens(|state| state.out(RoomOut::Over, None));
        if let Some(link) = link {
            link.leave().await;
        }
    }

    /// Whether the others hear who sings here. What was about to go out does not.
    pub fn mute(self: &Arc<Self>, muted: bool) {
        self.queue.mute(muted);
        self.voice.send_replace(!muted);
        self.happens(|state| state.mute(muted));
    }

    /// Puts somebody out, and changes the invitation.
    pub fn put_out(self: &Arc<Self>, id: u16) -> CmdResult<()> {
        self.changes_door(|state, new| state.put_out(id, &new.door, new.link()))
    }

    /// Only changes the invitation.
    pub fn renew(self: &Arc<Self>) -> CmdResult<()> {
        self.changes_door(|state, new| state.renew_invitation(&new.door, new.link()))
    }

    fn changes_door(
        self: &Arc<Self>,
        what: impl FnOnce(&mut State, &Invitation) -> CmdResult<Vec<Do>>,
    ) -> CmdResult<()> {
        self.change(|inner| {
            let invitation = inner.invitation.as_ref();
            let invitation = invitation.ok_or_else(|| super::wrong("only the host can do that"))?;
            let new = invitation.with_other_door()?;
            let to_do = what(&mut inner.state, &new)?;
            inner.invitation = Some(new);
            Ok(((), to_do))
        })
    }

    // ───────────── What happens ─────────────

    /// Goes with the room until it is over.
    pub async fn run(self: Arc<Self>, works: Works) {
        let Works {
            mut news,
            mut finished,
            entered,
        } = works;
        let mut entered = Some(entered);
        let mut ended = std::pin::pin!(self.ended());
        loop {
            let left = self.time_left();
            let shows = self.shows_at();
            let gives_up = self.gives_up_in();
            tokio::select! {
                biased;
                () = &mut ended => break,
                Some(done) = finished.recv() => self.finishes(done),
                heard = news.recv() => match heard {
                    // Somebody who gets no further than the door is told so in the room.
                    Some(News::Gone(refused)) if entered.is_some() && refused != Refused::Full => {
                        self.happens(|state| state.out(RoomOut::Lost, None));
                        if let Some(entered) = entered.take() {
                            // Nobody waits any more if they left meanwhile.
                            let _ = entered.send(Err(refused.error()));
                        }
                    }
                    Some(heard) => {
                        let server = matches!(heard, News::Server(_) | News::Gone(_));
                        self.hears_of(heard);
                        if let Some(entered) = entered.take_if(|_| server) {
                            self.lock().told = true;
                            // They can leave meanwhile.
                            let _ = entered.send(Ok(()));
                        }
                    }
                    None => self.happens(|state| state.out(RoomOut::Lost, None)),
                },
                () = sleep(left) => self.happens(|state| state.out(RoomOut::Over, None)),
                () = sleep(gives_up.unwrap_or_default()), if gives_up.is_some() => {
                    self.happens(State::gives_up);
                }
                () = sleep_until(shows.unwrap_or_else(Instant::now)), if shows.is_some() => {
                    self.shows(&mut self.lock());
                }
            }
        }
        let RoomPhase::Out { why, .. } = self.room().phase else {
            return;
        };
        tracing::info!(outcome = ?why, "room over");
    }

    /// What is left of the time of who is waited for because the server lost the room.
    fn gives_up_in(&self) -> Option<Duration> {
        let until = self.lock().state.waits_until()?;
        let left = u64::try_from(until.saturating_sub(now())).unwrap_or(0);
        Some(Duration::from_millis(left))
    }

    /// What is left of the time of the room.
    fn time_left(&self) -> Duration {
        let ends = self.lock().state.room().ends_at;
        let left = u64::try_from(ends.saturating_sub(now())).unwrap_or(0);
        if ends == 0 {
            // The connection says it, or that there is none.
            return Duration::from_secs(24 * 60 * 60);
        }
        Duration::from_millis(left) + GRACE
    }

    fn hears_of(self: &Arc<Self>, news: News) {
        match news {
            News::Up => {}
            News::Server(said) => self.server(said),
            News::Knock(call, card) => self.hears_that(|inner| inner.state.knock(call, card)),
            News::Said(from, said) => self.hears_that(|inner| inner.state.said(from, said)),
            News::Ordered(from, order) => {
                self.hears_that(|inner| inner.state.ordered(from, order));
            }
            News::Beat(from, go, beat) => {
                self.hears_that(|inner| inner.state.beat(from, go, beat));
            }
            News::Quiet(quiet) => self.happens(|state| state.quiet(quiet)),
            News::Lost => self.happens(State::lost),
            News::Gone(refused) => self.happens(|state| match refused {
                Refused::Limit(until) => state.out(RoomOut::Limit, Some(until.timestamp_millis())),
                // It is over, or its door is another one.
                Refused::NotFound => state.out(RoomOut::Over, None),
                Refused::Full => state.out(RoomOut::Full, None),
                Refused::Key | Refused::NoServer | Refused::TooMuch | Refused::Unreachable(_) => {
                    state.out(RoomOut::Lost, None)
                }
            }),
        }
    }

    fn server(self: &Arc<Self>, said: FromServer) {
        self.hears_that(|inner| {
            let door = inner.invitation.as_ref().map(|invitation| &invitation.door);
            inner.state.server(said, door, now())
        });
    }

    /// Looks at the own copy each time that it could be another one.
    pub async fn keep_looking(self: Arc<Self>) {
        tokio::select! {
            () = self.ended() => {}
            () = self.look.each(|()| self.looks()) => {}
        }
    }

    /// Reads each song that comes, once all of it is here.
    pub async fn keep_unpacking(self: Arc<Self>) {
        tokio::select! {
            () = self.ended() => {}
            () = self.unpack.each(|(song, parts, ms)| self.unpacks(song, parts, ms)) => {}
        }
    }

    /// The songs of this computer are others, or the entries of the catalog are.
    pub fn songs_changed(&self) {
        self.look.put(());
    }
}

impl Inner {
    /// Of a song that is no longer that of the room, nothing is of use.
    fn forgets_song(&mut self) {
        let now = self.state.last_song();
        self.own.take_if(|(number, _)| Some(*number) != now);
        self.getting.take_if(|getting| Some(getting.number) != now);
    }

    /// The copy that is played, once it is known that it is the same song.
    fn own(&self) -> Option<Own> {
        self.own.map(|(_, own)| own)
    }
}

/// For what needs a room to be on.
pub fn no_room() -> CommandError {
    super::wrong("there is no room")
}

/// The run of something that Karaoke does.
type RunId = JobId;
