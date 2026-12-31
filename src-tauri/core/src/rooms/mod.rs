//! Online rooms: several people sing by turns, each one at home (`docs/specs/salas.md`).
//!
//! - ymd connects to nothing until somebody opens a room or comes into one, and there is one at a
//!   time. Leaving it, closing ymd or its time end everything.
//! - The room is in the server of its host, in their own account ([`cloud`]). What is said in it is sealed from
//!   one ymd to the others ([`seal`]), with a key that goes in the invitation ([`invite`]) and that the
//!   server never gets.
//! - The song never goes through a room: everybody has their own copy ([`copies`]). What goes is what
//!   it is sung with ([`sheet`]), how the turns go ([`say`]) and the voice of who sings ([`beat`]).
//! - What comes from a room is of somebody else: it is only used after looking at it ([`trust`]).
//! - What the room is and who can change it is in [`room`], without clocks nor connections. The
//!   connection is [`link`], and what is waiting to go out, [`queue`]. [`live`] puts all together.
//! - Nobody of a room, nor its server, can make this ymd work more than what a room takes: there is a
//!   limit for what comes ([`pace`]), for what waits to go out and for the work of each song ([`calm`]).
//! - The logs only get how a room ended.

pub mod accept;
pub mod address;
pub mod beat;
pub mod calm;
pub mod cloud;
pub mod copies;
mod flight;
pub mod invite;
pub mod link;
pub mod live;
pub mod match_up;
pub mod pace;
pub mod parts;
pub mod queue;
pub mod room;
pub mod say;
pub mod seal;
pub mod sheet;
pub mod trust;
pub mod wire;

use crate::addon::{blocking, Later, SHUTDOWN_LIMIT};
use crate::history::History;
use crate::karaoke::Karaoke;
use crate::model::{
    CmdResult, CommandError, Job, JobId, KaraokePrep, Room, RoomMe, RoomPhase, RoomSheet,
    RoomSingRequest, SingDifficulty, SingState,
};
use invite::{Invitation, ServerName};
use link::{Entry, Link, Patience};
use live::{no_room, Live, Works};
use queue::Queue;
use room::State;
use say::Card;
use seal::RoomKey;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::oneshot;

/// The server of whoever opens a room. No `Debug`: it has its key.
pub struct Host {
    pub server: ServerName,
    /// What only its owner has: 43 letters of base64url.
    pub key: String,
}

/// Everything a room needs from the outside world; faked in tests.
pub trait RoomsEnv: Send + Sync + 'static {
    /// The server of the person. `RoomServerMissing` without one. It can wait for the keychain.
    fn host(&self) -> Later<'_, CmdResult<Host>>;
    /// Where a server is. Tests have theirs in this computer.
    fn origin(&self, server: &ServerName) -> String {
        format!("https://{}", server.as_str())
    }
    fn history(&self) -> &History;
    /// Where the folders of the songs of Karaoke are.
    fn songs_dir(&self) -> PathBuf;
    /// Puts a song in the queue of downloads, as if the person had pasted its address. How it goes
    /// comes to [`Rooms::job`].
    fn download<'a>(&'a self, url: &'a str) -> Later<'a, CmdResult<JobId>>;
    /// The room is another one.
    fn changed(&self, room: &Room);
}

pub(crate) fn wrong(why: &str) -> CommandError {
    CommandError::unknown(why)
}

pub struct Rooms {
    env: Arc<dyn RoomsEnv>,
    karaoke: Arc<Karaoke>,
    patience: Patience,
    now: Mutex<Now>,
}

#[derive(Default)]
struct Now {
    room: Option<Arc<Live>>,
    /// Somebody is opening one.
    busy: bool,
    /// They left before there was anything to leave.
    left: bool,
    /// ymd is closing.
    closed: bool,
}

/// Holds the place of the room while it opens.
struct Opening<'a>(&'a Rooms);

impl Drop for Opening<'_> {
    fn drop(&mut self) {
        self.0.lock().busy = false;
    }
}

fn card(me: &RoomMe) -> Card {
    Card {
        name: me.name.clone(),
        character: me.character.clone(),
        ymd: env!("CARGO_PKG_VERSION").to_owned(),
    }
}

impl Rooms {
    pub fn new(env: Arc<dyn RoomsEnv>, karaoke: Arc<Karaoke>) -> Arc<Self> {
        Self::with_patience(env, karaoke, Patience::default())
    }

    /// For tests: nobody waits two minutes for a connection that does not come back.
    pub fn with_patience(
        env: Arc<dyn RoomsEnv>,
        karaoke: Arc<Karaoke>,
        patience: Patience,
    ) -> Arc<Self> {
        Arc::new(Self {
            env,
            karaoke,
            patience,
            now: Mutex::default(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn live(&self) -> CmdResult<Arc<Live>> {
        let live = self.lock().room.clone();
        live.filter(|live| live.is_on()).ok_or_else(no_room)
    }

    // ───────────── Coming in and going out ─────────────

    /// The room there is, or the one that ended and nobody left yet.
    pub fn room(&self) -> Option<Room> {
        let live = self.lock().room.clone()?;
        Some(live.room())
    }

    /// Whether there is a room of whoever is here, which spends hours of their account while it is
    /// open.
    pub fn is_hosting(&self) -> bool {
        self.room()
            .is_some_and(|room| room.host && !matches!(room.phase, RoomPhase::Out { .. }))
    }

    /// The name of the server that an invitation goes to. It does not connect.
    pub fn read(&self, invitation: &str) -> CmdResult<String> {
        Ok(Invitation::parse(invitation)?.server.as_str().to_owned())
    }

    /// Opens a room in the server of the person.
    pub async fn open(self: &Arc<Self>, me: RoomMe) -> CmdResult<Room> {
        let _opening = self.takes_place()?;
        let Host { server, key } = self.env.host().await?;
        let invitation = Invitation::fresh(server)?;
        self.enters(&me, invitation, Some(key)).await
    }

    /// Calls at the door of a room. The host answers in it.
    pub async fn join(self: &Arc<Self>, invitation: &str, me: RoomMe) -> CmdResult<Room> {
        let invitation = Invitation::parse(invitation)?;
        let _opening = self.takes_place()?;
        self.enters(&me, invitation, None).await
    }

    fn takes_place(&self) -> CmdResult<Opening<'_>> {
        let mut now = self.lock();
        if now.closed || now.busy || now.room.as_ref().is_some_and(|live| live.is_on()) {
            return Err(wrong("there is a room already"));
        }
        (now.busy, now.left, now.room) = (true, false, None);
        Ok(Opening(self))
    }

    /// Connects, and waits until somebody is in, or at the door.
    async fn enters(
        self: &Arc<Self>,
        me: &RoomMe,
        invitation: Invitation,
        key: Option<String>,
    ) -> CmdResult<Room> {
        let Invitation {
            server,
            room,
            door,
            secret,
        } = &invitation;
        let card = trust::card(&card(me));
        let origin = self.env.origin(server);
        let address = format!("{origin}/v1/rooms/{}", room.text());
        let link = key.is_some().then(|| invitation.link());
        let state = State::new(server.as_str().to_owned(), link, &card);
        let state = state.that_waits(self.patience.lost);
        let sealed = RoomKey::new(room, secret);
        let (entry, own) = match key {
            Some(key) => (Entry::Host(key), Some(invitation.clone())),
            None => (Entry::Guest(door.clone(), card), None),
        };
        let queue = Arc::new(Queue::default());
        let (link, news) = Link::open(address, entry, sealed, Arc::clone(&queue), self.patience)?;
        let (env, karaoke) = (Arc::clone(&self.env), Arc::clone(&self.karaoke));
        let (live, finished) = Live::new(env, karaoke, queue, state, own, link);
        let (entered, enters) = oneshot::channel();
        let works = Works {
            news,
            finished,
            entered,
        };
        {
            let mut now = self.lock();
            if now.left || now.closed {
                return Err(wrong("they left before coming in"));
            }
            now.room = Some(Arc::clone(&live));
        }
        tokio::spawn(Arc::clone(&live).run(works));
        tokio::spawn(Arc::clone(&live).keep_looking());
        tokio::spawn(Arc::clone(&live).keep_unpacking());
        let entered = enters.await;
        let entered = entered.unwrap_or_else(|_| Err(wrong("they left before coming in")));
        if entered.is_err() {
            self.lock().room = None;
        }
        entered.map(|()| live.room())
    }

    /// Leaves the room, which ends it for everybody if it is of whoever leaves.
    pub async fn leave(&self) {
        let live = {
            let mut now = self.lock();
            now.left = true;
            now.room.take()
        };
        if let Some(live) = live {
            live.leave().await;
        }
    }

    pub async fn shutdown(&self) {
        let live = {
            let mut now = self.lock();
            now.closed = true;
            now.room.take()
        };
        if let Some(live) = live {
            if tokio::time::timeout(SHUTDOWN_LIMIT, live.leave())
                .await
                .is_err()
            {
                log::warn!("rooms: closing without waiting any longer");
            }
        }
    }

    // ───────────── The host ─────────────

    /// Lets in whoever calls, or not.
    pub fn answer(&self, call: u32, comes_in: bool) -> CmdResult<()> {
        self.live()?.asks(|state| state.answer(call, comes_in))
    }

    /// Puts somebody out, and from then on there is another invitation.
    pub fn put_out(&self, id: u16) -> CmdResult<()> {
        self.live()?.put_out(id)
    }

    /// Changes the invitation, and puts nobody out: with the one before nobody calls any more.
    pub fn renew(&self) -> CmdResult<()> {
        self.live()?.renew()
    }

    /// Chooses what is sung, or nothing.
    pub async fn song(&self, item_id: Option<i64>) -> CmdResult<()> {
        let live = self.live()?;
        let env = Arc::clone(&self.env);
        let offer = match item_id {
            Some(item_id) => {
                let offer = move || copies::offer(env.history(), &env.songs_dir(), item_id);
                Some(blocking(offer).await?)
            }
            None => None,
        };
        live.choose(item_id, offer)
    }

    pub fn turns(&self, who: &[u8], difficulty: SingDifficulty) -> CmdResult<()> {
        self.live()?.asks(|state| state.plan(who, difficulty))
    }

    pub fn start(&self) -> CmdResult<()> {
        self.live()?.asks(State::start)
    }

    pub fn stop(&self) -> CmdResult<()> {
        self.live()?.asks(State::stop)
    }

    pub fn skip(&self, turn: u32) -> CmdResult<()> {
        self.live()?.asks(|state| state.skip(turn))
    }

    // ───────────── Anybody ─────────────

    /// Gives up the turn of whoever is here.
    pub fn pass(&self) -> CmdResult<()> {
        self.live()?.asks(State::pass)
    }

    pub fn listen(&self, listens: bool) -> CmdResult<()> {
        self.live()?.asks(|state| Ok(state.listen(listens)))
    }

    /// Another name or another character.
    pub fn me(&self, me: &RoomMe) -> CmdResult<()> {
        self.live()?.asks(|state| Ok(state.rename(&card(me))))
    }

    pub fn mute(&self, muted: bool) -> CmdResult<()> {
        self.live()?.mute(muted);
        Ok(())
    }

    pub async fn sing(&self, request: RoomSingRequest) -> CmdResult<SingState> {
        self.live()?.sing(request).await
    }

    pub fn get_song(&self) -> CmdResult<()> {
        self.live()?.get_song()
    }

    /// What the song of the room is sung with, to be shown.
    pub async fn sheet(&self) -> CmdResult<RoomSheet> {
        let live = self.live()?;
        blocking(move || live.sheet()).await
    }

    // ───────────── What happens in the rest of ymd ─────────────

    /// There are other songs in Karaoke, or other entries in the catalog.
    pub fn songs_changed(&self) {
        if let Ok(live) = self.live() {
            live.songs_changed();
        }
    }

    /// How a download goes. It can be any.
    pub fn job(&self, job: &Job) {
        if let Ok(live) = self.live() {
            live.works(|| live::Work::Download(Box::new(job.clone())));
        }
    }

    /// How a song that is being prepared goes. It can be any.
    pub fn prep(&self, prep: &KaraokePrep) {
        if let Ok(live) = self.live() {
            live.works(|| live::Work::Prep(prep.clone()));
        }
    }
}
