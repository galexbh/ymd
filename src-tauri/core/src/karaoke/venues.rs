//! The stages of others: those that were downloaded from the gallery, and the one that somebody is
//! drawing. In the code they are venues, because a stage is already where a song is sung
//! ([`super::stage`]).
//!
//! - A stage is a sheet and where its pieces are in it ([`data`]), and never code. It changes nothing
//!   of how a song is sung.
//! - The gallery ([`gallery`]) is asked only when somebody opens it or wants a stage of it. Its list
//!   ([`list`]) is signed and is not the one of the characters. What is downloaded stays in a folder
//!   ([`shelf`]) where it is compared with the list each time it is opened.
//! - Whoever draws one has a folder ([`folder`]). `ymd-karaoke` reads it ([`trial`]) and makes a new
//!   sheet, which is only in memory and in this computer until they send it themselves ([`send`]).
//! - The window never says where a folder is: the core remembers the one that is being tried.
//! - The logs get no names and no paths.

pub mod data;
mod folder;
pub mod gallery;
pub mod list;
mod send;
pub mod shelf;
pub mod trial;

use super::skins::folder::SHEET;
use super::skins::program::{Desk, Seat};
use super::skins::shelf::Seen;
use super::skins::{fetch, locked, signed, SkinEnv};
use crate::addon::{blocking, SHUTDOWN_LIMIT};
use crate::model::{
    CmdResult, CommandError, ErrorCode, GalleryVenue, JobId, KaraokeVenue, VenueTrial,
};
use folder::KIT;
use list::{Entry, List};
use reqwest::Client;
use shelf::Shelf;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::sync::Semaphore;
use trial::{Drawn, Wrong};

/// How many small sheets come at the same time.
const SMALL_ONES: u16 = 4;

/// The stage that somebody is drawing, while ymd is open.
#[derive(Default)]
struct Trial {
    folder: Option<PathBuf>,
    /// The last one that came out of the folder.
    drawn: Option<Drawn>,
    /// How many times one did.
    times: u32,
}

impl Trial {
    fn venue(&self) -> Option<KaraokeVenue> {
        self.drawn.as_ref().map(|drawn| KaraokeVenue {
            id: data::MINE.into(),
            version: self.times,
            author: drawn.author.clone(),
            license: drawn.license.clone(),
            withdrawn: false,
            data: drawn.data.clone(),
        })
    }
}

/// The last list that was read, and the connection it came through: the sheets of a list come by the
/// same one, and the next list begins another, which finds out how this computer goes out then.
struct Known {
    list: List,
    http: Client,
}

pub struct Venues {
    env: Arc<dyn SkinEnv>,
    /// Held while what was downloaded changes, and while the gallery is asked for its list.
    changing: Semaphore,
    /// A stage of it is downloaded without asking for it again.
    known: Mutex<Option<Arc<Known>>>,
    /// Held by each small sheet that is coming.
    small_ones: Semaphore,
    trial: Mutex<Trial>,
    desk: Desk,
}

fn failed(why: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::VenueFailed, why)
}

fn not_there() -> CommandError {
    failed("it is not there, or it is not the one that was downloaded")
}

/// What the program makes of a folder.
async fn read(seat: &Seat<'_>, folder: &Path) -> CmdResult<Result<Drawn, Wrong>> {
    seat.in_a_folder(|work| async move {
        if let Err(wrong) = seat.clean(trial::KIND, folder, &work).await? {
            return Ok(Err(wrong));
        }
        blocking(move || trial::made(&work)).await
    })
    .await
}

impl Venues {
    pub fn new(env: Arc<dyn SkinEnv>) -> Arc<Self> {
        let desk = Desk::new(Arc::clone(&env), ErrorCode::VenueFailed);
        Arc::new(Self {
            env,
            changing: Semaphore::new(1),
            known: Mutex::default(),
            small_ones: Semaphore::new(SMALL_ONES.into()),
            trial: Mutex::default(),
            desk,
        })
    }

    /// See [`Desk::never_hurry`].
    #[cfg(feature = "test-support")]
    pub fn never_hurry(&self) {
        self.desk.never_hurry();
    }

    fn shelf(&self) -> Shelf {
        Shelf::new(self.env.venues_dir())
    }

    /// Those where a song can be sung besides the ones of ymd: the downloaded ones, by their name,
    /// and the one that is being tried.
    pub async fn all(&self) -> CmdResult<Vec<KaraokeVenue>> {
        let shelf = self.shelf();
        let downloaded = blocking(move || {
            let mut all = shelf.all();
            let seen = shelf.seen().unwrap_or_else(|e| {
                // They can be used all the same.
                log::warn!(
                    "karaoke: nobody knows which stages were withdrawn: {:?}",
                    e.code
                );
                Seen::default()
            });
            for one in &mut all {
                one.withdrawn = seen.withdrawn.contains(&one.id);
            }
            Ok(all)
        });
        let mut all = downloaded.await?;
        all.extend(locked(&self.trial).venue());
        Ok(all)
    }

    /// The PNG of one of them.
    pub async fn sheet(&self, id: &str) -> CmdResult<Vec<u8>> {
        if id == data::MINE {
            let trial = locked(&self.trial);
            let drawn = trial.drawn.as_ref().ok_or_else(not_there)?;
            return Ok(drawn.sheet.clone());
        }
        let (shelf, id) = self.place_of(id)?;
        blocking(move || shelf.sheet(&id).ok_or_else(not_there)).await
    }

    /// Where a downloaded one is. What cannot be an id is never part of a path.
    fn place_of(&self, id: &str) -> CmdResult<(Shelf, String)> {
        if !data::is_id(id) {
            return Err(failed("it is not one of the gallery"));
        }
        Ok((self.shelf(), id.to_owned()))
    }

    /// Those that the gallery offers. It asks for its list.
    pub async fn gallery(&self) -> CmdResult<Vec<GalleryVenue>> {
        let _changing = self.changing.acquire().await;
        let known = self.ask().await?;
        let shelf = self.shelf();
        blocking(move || {
            let shown = known.list.entries.iter().map(|Entry { venue, sheet, .. }| {
                let state = shelf.state(&venue.id, venue.version);
                GalleryVenue {
                    venue: venue.clone(),
                    bytes: sheet.bytes,
                    state,
                }
            });
            Ok(shown.collect())
        })
        .await
    }

    /// Asks for the list, and remembers it if it is not older than the last one. `changing` has to
    /// be held.
    async fn ask(&self) -> CmdResult<Arc<Known>> {
        let key = self.env.gallery_key();
        let key = key
            .ok_or_else(|| signed::untrusted("has no key yet"))?
            .to_owned();
        let gallery = self.env.gallery();
        let http = fetch::client(gallery)?;
        let file = self
            .desk
            .unless_closed(gallery::list(&http, gallery))
            .await?;
        let shelf = self.shelf();
        let list = blocking(move || {
            let list = list::read(&file, &key)?;
            shelf.saw(&Seen {
                number: list.number,
                withdrawn: list.withdrawn.iter().cloned().collect(),
            })?;
            shelf.forget_small(&list);
            Ok(list)
        });
        let known = Arc::new(Known {
            list: list.await?,
            http,
        });
        *locked(&self.known) = Some(Arc::clone(&known));
        Ok(known)
    }

    /// The one with this `id` in the last list, and how to download it.
    fn known(&self, id: &str) -> Option<(Client, Entry)> {
        let known = locked(&self.known);
        let known = known.as_ref()?;
        let entry = known.list.entries.iter().find(|one| one.venue.id == id)?;
        Some((known.http.clone(), entry.clone()))
    }

    /// The same, with a new list if the last one does not have it. `changing` has to be held.
    async fn offered(&self, id: &str) -> CmdResult<(Client, Entry)> {
        if let Some(known) = self.known(id) {
            return Ok(known);
        }
        self.ask().await?;
        self.known(id)
            .ok_or_else(|| failed("the gallery does not have it"))
    }

    /// The small sheet of one of the gallery. It is downloaded the first time.
    pub async fn small(&self, id: &str) -> CmdResult<Vec<u8>> {
        let (shelf, id) = self.place_of(id)?;
        let (http, entry) = match self.known(&id) {
            Some(known) => known,
            None => {
                let _changing = self.changing.acquire().await;
                self.offered(&id).await?
            }
        };
        let (place, wanted) = (self.shelf(), entry.clone());
        let here = blocking(move || Ok(place.small(&wanted)));
        if let Some(small) = here.await? {
            return Ok(small);
        }
        let small = {
            let _coming = self.small_ones.acquire().await;
            let small = gallery::small(&http, self.env.gallery(), &entry);
            self.desk.unless_closed(small).await?
        };
        blocking(move || {
            if let Err(e) = shelf.keep_small(&entry, &small) {
                // It can be seen all the same, and the next time it comes again.
                log::warn!("karaoke: a small sheet cannot be kept: {:?}", e.code);
            }
            Ok(small)
        })
        .await
    }

    /// Downloads one of the gallery, or the version of it that there is now. The one before is there
    /// until the new one is whole.
    pub async fn get(&self, id: &str) -> CmdResult<KaraokeVenue> {
        let (shelf, id) = self.place_of(id)?;
        let _changing = self.changing.acquire().await;
        let (http, entry) = self.offered(&id).await?;
        let (place, wanted) = (self.shelf(), entry.clone());
        let here = blocking(move || {
            place.make()?;
            Ok(place.has(&wanted))
        });
        if here.await? {
            return Ok(entry.venue);
        }
        let coming = shelf.coming(&id);
        let came = gallery::sheet(&http, self.env.gallery(), &entry, &coming);
        let came = self.desk.unless_closed(came).await;
        blocking(move || {
            let put = came.and_then(|()| shelf.put(&entry));
            put.inspect_err(|_| shelf.discard(&id))?;
            Ok(entry.venue)
        })
        .await
    }

    /// Takes one out of this computer. What somebody draws stays in its folder.
    pub async fn remove(&self, id: &str) -> CmdResult<()> {
        if id == data::MINE {
            let mut trial = locked(&self.trial);
            (trial.folder, trial.drawn) = (None, None);
            return Ok(());
        }
        let (shelf, id) = self.place_of(id)?;
        let _changing = self.changing.acquire().await;
        blocking(move || shelf.remove(&id)).await
    }

    /// Makes a folder inside `place` with what there is to paint and how to do it, and opens it.
    pub async fn template(&self, place: PathBuf) -> CmdResult<PathBuf> {
        let seat = self.desk.sit().await?;
        let made = KIT.make(&seat, place, self.env.english()).await?;
        {
            let mut trial = locked(&self.trial);
            // Unless somebody is trying another one, it is the next that will be read.
            if trial.drawn.is_none() {
                trial.folder = Some(made.clone());
            }
        }
        let (env, folder) = (Arc::clone(&self.env), made.clone());
        if let Err(e) = blocking(move || env.open_folder(&folder)).await {
            // It is there all the same, and the window says where.
            log::warn!("karaoke: a folder cannot be opened: {:?}", e.code);
        }
        Ok(made)
    }

    /// The folder that is being tried, or the last one that was made to draw in it.
    pub fn folder(&self) -> Option<PathBuf> {
        locked(&self.trial).folder.clone()
    }

    /// Reads a folder, and says what is wrong with it if it is no stage. From then on it is the one
    /// that is being tried.
    pub async fn try_out(&self, folder: PathBuf) -> CmdResult<VenueTrial> {
        let seat = self.desk.sit().await?;
        {
            let mut trial = locked(&self.trial);
            if trial.folder.as_ref() != Some(&folder) {
                (trial.folder, trial.drawn) = (Some(folder.clone()), None);
            }
        }
        let read = read(&seat, &folder).await?;
        let shown = folder.to_string_lossy().into_owned();
        let mut trial = locked(&self.trial);
        // Somebody took it out meanwhile.
        if trial.folder.as_ref() != Some(&folder) {
            return Err(failed("it is no longer being tried"));
        }
        match read {
            Err(wrong) => {
                trial.drawn = None;
                Ok(trial::faulty(shown, wrong))
            }
            Ok(drawn) => {
                trial.drawn = Some(drawn);
                trial.times = trial.times.saturating_add(1);
                Ok(VenueTrial {
                    folder: shown,
                    venue: trial.venue(),
                    fault: None,
                    piece: None,
                })
            }
        }
    }

    /// Reads the folder that is being tried once more, opens the form with its name and its author
    /// and shows its sheet, for whoever drew it to add it there.
    pub async fn send(&self) -> CmdResult<()> {
        let folder = self
            .folder()
            .ok_or_else(|| failed("there is none to send"))?;
        let trial = self.try_out(folder.clone()).await?;
        let venue = trial.venue.ok_or_else(|| {
            let (fault, piece) = (trial.fault, trial.piece);
            failed(format!("it cannot be sent: {fault:?}, in {piece:?}"))
        })?;
        let env = Arc::clone(&self.env);
        blocking(move || {
            env.open_page(&send::proposal(&venue)?)?;
            env.show_file(&folder.join(SHEET))
        })
        .await
    }

    /// Opens the form to report one of the gallery.
    pub async fn report(&self, id: &str) -> CmdResult<()> {
        let page = send::report(id)?;
        let env = Arc::clone(&self.env);
        blocking(move || env.open_page(&page)).await
    }

    /// Folders in `tmp/` that are in use.
    pub fn ids(&self) -> HashSet<JobId> {
        self.desk.ids()
    }

    /// Whether the program of Karaoke is at work, so its files have to stay as they are.
    pub fn needs_karaoke(&self) -> bool {
        self.desk.is_busy()
    }

    /// Deletes what was left half done, unless something is coming, and returns how many files went.
    /// May block (disk).
    pub fn sweep(&self) -> usize {
        let Ok(_changing) = self.changing.try_acquire() else {
            return 0;
        };
        let Ok(_small_ones) = self.small_ones.try_acquire_many(SMALL_ONES.into()) else {
            return 0;
        };
        self.shelf().sweep()
    }

    /// Stops everything and waits, not for long, until nothing is running.
    pub async fn shutdown(&self) {
        self.desk.close();
        let idle = async {
            tokio::join!(
                self.changing.acquire(),
                self.small_ones.acquire_many(SMALL_ONES.into()),
                self.desk.idle()
            )
        };
        if tokio::time::timeout(SHUTDOWN_LIMIT, idle).await.is_err() {
            log::warn!("stages: closing without waiting any longer");
        }
    }
}
