//! The stages of others: those that were downloaded from the gallery, and the one that somebody is
//! drawing. In the code they are venues, because a stage is already where a song is sung
//! ([`super::stage`]).
//!
//! - A stage is a sheet and where its pieces are in it ([`data`]), and never code. It changes nothing
//!   of how a song is sung.
//! - The ones that come with Karaoke ([`included`]) are inside `ymd-karaoke`, and so are the two
//!   characters that act in them.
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
mod included;
pub mod list;
mod send;
pub mod shelf;
pub mod trial;

use super::skins::{fetch, signed};
use super::{closing, ready};
use crate::addon::program::Failure;
use crate::addon::{blocking, Later, Stop, SHUTDOWN_LIMIT};
use crate::deps::karaoke::Karaoke as Program;
use crate::model::{
    CmdResult, CommandError, ErrorCode, GalleryState, GalleryVenue, IncludedArt, JobId,
    KaraokeVenue, VenueTrial,
};
use included::Included;
use list::{Entry, List};
use reqwest::Client;
use std::collections::HashSet;
use std::future::Future;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::{watch, Semaphore};
use trial::{Drawn, Wrong};

/// How long the program may take with a stage.
pub const LIMIT: Duration = Duration::from_secs(10);
/// How many small sheets come at the same time.
const SMALL_ONES: u16 = 4;

/// Everything the stages need from the outside world; faked in tests.
pub trait VenueEnv: Send + Sync + 'static {
    /// The program that reads what somebody drew.
    fn karaoke(&self) -> Later<'_, Program>;
    /// Whether ymd speaks English now.
    fn english(&self) -> bool;
    fn tmp_dir(&self) -> PathBuf;
    /// Where those that were downloaded are.
    fn venues_dir(&self) -> PathBuf;
    /// Where the gallery is.
    fn gallery(&self) -> &str {
        fetch::GALLERY
    }
    /// Who signs its list. Without a key there is no gallery.
    fn gallery_key(&self) -> Option<&str> {
        fetch::GALLERY_KEY
    }
    /// Opens a page in the browser. May block, as the next two.
    fn open_page(&self, page: &str) -> CmdResult<()>;
    fn open_folder(&self, folder: &Path) -> CmdResult<()>;
    /// Shows a file in the folder it is in.
    fn show_file(&self, file: &Path) -> CmdResult<()>;
    /// Ends when the program has had its time ([`LIMIT`]), since this begins to be waited for.
    fn time_is_up(&self) -> Later<'_, ()> {
        // Made beforehand, it would also count what the system takes to start the program.
        Box::pin(async { tokio::time::sleep(LIMIT).await })
    }
}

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
    env: Arc<dyn VenueEnv>,
    /// Held while what was downloaded changes, and while the gallery is asked for its list.
    changing: Semaphore,
    /// A stage of it is downloaded without asking for it again.
    known: Mutex<Option<Arc<Known>>>,
    /// Held by each small sheet that is coming.
    small_ones: Semaphore,
    trial: Mutex<Trial>,
    /// Those that come with Karaoke, once they were asked for.
    included: Mutex<Option<Arc<Included>>>,
    /// Held while the program works.
    working: Semaphore,
    /// The folder in `tmp/` where the program leaves its work.
    work: Mutex<Option<JobId>>,
    closing: watch::Sender<bool>,
    #[cfg(feature = "test-support")]
    patient: std::sync::atomic::AtomicBool,
}

fn failed(why: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::VenueFailed, why)
}

fn not_there() -> CommandError {
    failed("it is not there, or it is not the one that was downloaded")
}

/// What the window is told when the program did not do its work.
fn reason(failure: Failure) -> CommandError {
    match failure {
        Failure::Stopped(Stop::Failed(e)) => e,
        Failure::Stopped(Stop::Canceled) => closing(),
        Failure::Broken(why) | Failure::Failed(why) => failed(why),
    }
}

/// Why a folder could not be made in the place that somebody chose.
fn not_made(e: &std::io::Error) -> CommandError {
    let code = match e.kind() {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => ErrorCode::FolderNotWritable,
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => ErrorCode::DiskFull,
        _ => ErrorCode::VenueFailed,
    };
    CommandError::new(code, format!("the folder cannot be made: {e}"))
}

async fn make(folder: &Path) -> CmdResult<()> {
    let made = tokio::fs::create_dir_all(folder).await;
    made.map_err(|e| not_made(&e))
}

fn locked<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Venues {
    pub fn new(env: Arc<dyn VenueEnv>) -> Arc<Self> {
        Arc::new(Self {
            env,
            changing: Semaphore::new(1),
            known: Mutex::default(),
            small_ones: Semaphore::new(SMALL_ONES.into()),
            trial: Mutex::default(),
            included: Mutex::default(),
            working: Semaphore::new(1),
            work: Mutex::default(),
            closing: watch::Sender::new(false),
            #[cfg(feature = "test-support")]
            patient: Default::default(),
        })
    }

    /// From now on the time of the program is never up, for the tests of something else: a busy
    /// computer can need longer.
    #[cfg(feature = "test-support")]
    pub fn never_hurry(&self) {
        self.patient
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    fn time_is_up(&self) -> Later<'_, ()> {
        #[cfg(feature = "test-support")]
        if self.patient.load(std::sync::atomic::Ordering::SeqCst) {
            return Box::pin(std::future::pending());
        }
        self.env.time_is_up()
    }

    /// Those where a song can be sung besides the ones of ymd: the downloaded ones, by their name,
    /// and the one that is being tried.
    pub async fn all(&self) -> CmdResult<Vec<KaraokeVenue>> {
        let shelf = self.env.venues_dir();
        let downloaded = blocking(move || {
            let mut all = shelf::all(&shelf);
            let seen = shelf::seen(&shelf).unwrap_or_else(|e| {
                // They can be used all the same.
                log::warn!(
                    "karaoke: nobody knows which stages were withdrawn: {:?}",
                    e.code
                );
                shelf::Seen::default()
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
        blocking(move || shelf::sheet(&shelf, &id).ok_or_else(not_there)).await
    }

    /// One of the drawings that come with Karaoke. The program leaves all of them the first time.
    pub async fn included(&self, art: IncludedArt) -> CmdResult<Vec<u8>> {
        let exe = ready(self.env.karaoke().await)?;
        let kept = || locked(&self.included).clone();
        let all = match kept() {
            Some(all) => all,
            None => {
                let _working = self.working.acquire().await;
                // Whoever was waited for could be asking for the same.
                match kept() {
                    Some(all) => all,
                    None => self.take_out(&exe).await?,
                }
            }
        };
        all.get(art).ok_or_else(not_there)
    }

    /// Asks the program for what comes with it. `working` has to be held.
    async fn take_out(&self, exe: &Path) -> CmdResult<Arc<Included>> {
        let work = self.place_to_work();
        let left = async {
            make(&work).await?;
            let left = included::leave(exe, &work, self.time_is_up(), self.closed());
            left.await.map_err(reason)?;
            let work = work.clone();
            blocking(move || included::read(&work).map_err(reason)).await
        };
        let left = left.await;
        self.leave_work(&work).await;
        let all = Arc::new(left?);
        *locked(&self.included) = Some(Arc::clone(&all));
        Ok(all)
    }

    /// Where a downloaded one is. What cannot be an id is never part of a path.
    fn place_of(&self, id: &str) -> CmdResult<(PathBuf, String)> {
        if !data::is_id(id) {
            return Err(failed("it is not one of the gallery"));
        }
        Ok((self.env.venues_dir(), id.to_owned()))
    }

    /// Those that the gallery offers. It asks for its list.
    pub async fn gallery(&self) -> CmdResult<Vec<GalleryVenue>> {
        let _changing = self.changing.acquire().await;
        let known = self.ask().await?;
        let shelf = self.env.venues_dir();
        blocking(move || {
            let shown = known.list.entries.iter().map(|Entry { venue, sheet, .. }| {
                let state = match shelf::find(&shelf, &venue.id) {
                    None => GalleryState::New,
                    Some(here) if here.version < venue.version => GalleryState::Newer,
                    Some(_) => GalleryState::Here,
                };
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
        let file = self.unless_closed(gallery::list(&http, gallery)).await?;
        let shelf = self.env.venues_dir();
        let list = blocking(move || {
            let list = list::read(&file, &key)?;
            let seen = shelf::seen(&shelf)?;
            if list.number < seen.number {
                let (number, last) = (list.number, seen.number);
                let why = format!("sent the list {number}, and the {last} was seen already");
                return Err(signed::untrusted(&why));
            }
            let now = shelf::Seen {
                number: list.number,
                withdrawn: list.withdrawn.iter().cloned().collect(),
            };
            if now != seen {
                std::fs::create_dir_all(&shelf).map_err(|e| not_made(&e))?;
                shelf::remember(&shelf, &now)?;
            }
            shelf::forget_small(&shelf, &list);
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
        let (place, wanted) = (shelf.clone(), entry.clone());
        let here = blocking(move || Ok(shelf::small(&place, &wanted)));
        if let Some(small) = here.await? {
            return Ok(small);
        }
        let small = {
            let _coming = self.small_ones.acquire().await;
            let small = gallery::small(&http, self.env.gallery(), &entry);
            self.unless_closed(small).await?
        };
        blocking(move || {
            if let Err(e) = shelf::keep_small(&shelf, &entry, &small) {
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
        let (place, wanted) = (shelf.clone(), entry.clone());
        let here = blocking(move || {
            std::fs::create_dir_all(&place).map_err(|e| not_made(&e))?;
            Ok(shelf::has(&place, &wanted))
        });
        if here.await? {
            return Ok(entry.venue);
        }
        let coming = shelf::coming(&shelf, &id);
        let came = gallery::sheet(&http, self.env.gallery(), &entry, &coming);
        let came = self.unless_closed(came).await;
        blocking(move || {
            let put = came.and_then(|()| shelf::put(&shelf, &entry));
            put.inspect_err(|_| shelf::discard(&shelf, &id))?;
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
        blocking(move || shelf::remove(&shelf, &id)).await
    }

    /// Makes a folder inside `place` with what there is to paint and how to do it, and opens it.
    pub async fn template(&self, place: PathBuf) -> CmdResult<PathBuf> {
        let exe = ready(self.env.karaoke().await)?;
        let _working = self.working.acquire().await;
        let english = self.env.english();
        let made = blocking(move || folder::create(&place, english).map_err(|e| not_made(&e)));
        let made = made.await?;
        let left = trial::template(&exe, &made, self.time_is_up(), self.closed()).await;
        let folder = made.clone();
        blocking(move || {
            let explained = left
                .map_err(reason)
                .and_then(|()| folder::explain(&folder, english).map_err(|e| not_made(&e)));
            explained.inspect_err(|_| folder::take_back(&folder))
        })
        .await?;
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
        let exe = ready(self.env.karaoke().await)?;
        let _working = self.working.acquire().await;
        {
            let mut trial = locked(&self.trial);
            if trial.folder.as_ref() != Some(&folder) {
                (trial.folder, trial.drawn) = (Some(folder.clone()), None);
            }
        }
        let read = self.read(&exe, &folder).await?;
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

    /// What the program makes of a folder. `working` has to be held.
    async fn read(&self, exe: &Path, folder: &Path) -> CmdResult<Result<Drawn, Wrong>> {
        let work = self.place_to_work();
        let read = async {
            make(&work).await?;
            let cleaned = trial::clean(exe, folder, &work, self.time_is_up(), self.closed()).await;
            if let Err(wrong) = cleaned.map_err(reason)? {
                return Ok(Err(wrong));
            }
            let work = work.clone();
            blocking(move || trial::made(&work).map_err(reason)).await
        };
        let read = read.await;
        self.leave_work(&work).await;
        read
    }

    /// A folder of its own for the program, that is not made yet. `working` has to be held until
    /// [`Self::leave_work`].
    fn place_to_work(&self) -> PathBuf {
        let id = JobId::new_v4();
        *locked(&self.work) = Some(id);
        crate::tmp::job_dir(&self.env.tmp_dir(), &id)
    }

    async fn leave_work(&self, work: &Path) {
        // If it stays, the next sweep takes it.
        crate::tmp::remove_dir_retrying(work).await;
        *locked(&self.work) = None;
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
            env.show_file(&folder.join(trial::SHEET))
        })
        .await
    }

    /// Opens the form to report one of the gallery.
    pub async fn report(&self, id: &str) -> CmdResult<()> {
        let page = send::report(id)?;
        let env = Arc::clone(&self.env);
        blocking(move || env.open_page(&page)).await
    }

    /// Until ymd closes.
    fn closed(&self) -> impl Future<Output = ()> {
        let mut closed = self.closing.subscribe();
        async move {
            // It only fails when the stages are gone, which is the same.
            let _ = closed.wait_for(|closed| *closed).await;
        }
    }

    async fn unless_closed<T>(&self, work: impl Future<Output = CmdResult<T>>) -> CmdResult<T> {
        tokio::select! {
            done = work => done,
            () = self.closed() => Err(closing()),
        }
    }

    /// Folders in `tmp/` that are in use.
    pub fn ids(&self) -> HashSet<JobId> {
        locked(&self.work).iter().copied().collect()
    }

    /// Whether the program of Karaoke is at work, so its files have to stay as they are.
    pub fn needs_karaoke(&self) -> bool {
        self.working.available_permits() == 0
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
        shelf::sweep(&self.env.venues_dir())
    }

    /// Stops everything and waits, not for long, until nothing is running.
    pub async fn shutdown(&self) {
        self.closing.send_replace(true);
        let idle = async {
            tokio::join!(
                self.changing.acquire(),
                self.small_ones.acquire_many(SMALL_ONES.into()),
                self.working.acquire()
            )
        };
        if tokio::time::timeout(SHUTDOWN_LIMIT, idle).await.is_err() {
            log::warn!("stages: closing without waiting any longer");
        }
    }
}
