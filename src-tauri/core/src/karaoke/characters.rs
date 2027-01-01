//! The characters of others: those that were downloaded from the gallery, and the one that somebody
//! is drawing.
//!
//! - A character is a sheet and its numbers ([`data`]), and never code. It changes nothing of how a
//!   song is sung.
//! - The gallery ([`gallery`]) is asked only when somebody opens it or wants a character of it. Its
//!   list ([`list`]) is signed, and what is downloaded stays in a folder ([`shelf`]) where it is
//!   compared with the list each time it is opened.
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

use super::skins::{self, fetch, signed};
use super::{closing, ready};
use crate::addon::program::Failure;
use crate::addon::{blocking, Later, Stop, SHUTDOWN_LIMIT};
use crate::deps::karaoke::Karaoke as Program;
use crate::model::{
    CharacterTrial, CmdResult, CommandError, ErrorCode, GalleryCharacter, GalleryState, JobId,
    KaraokeCharacter,
};
use list::{Entry, List};
use std::collections::HashSet;
use std::future::Future;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::{watch, Semaphore};
use trial::{Drawn, Wrong};

/// How long the program may take with a character. It usually takes less than two seconds.
pub const LIMIT: Duration = Duration::from_secs(10);

/// Everything the characters need from the outside world; faked in tests.
pub trait CharacterEnv: Send + Sync + 'static {
    /// The program that reads what somebody drew.
    fn karaoke(&self) -> Later<'_, Program>;
    /// Whether ymd speaks English now.
    fn english(&self) -> bool;
    fn tmp_dir(&self) -> PathBuf;
    /// Where those that were downloaded are.
    fn characters_dir(&self) -> PathBuf;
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

/// The character that somebody is drawing, while ymd is open.
#[derive(Default)]
struct Trial {
    folder: Option<PathBuf>,
    /// The last one that came out of the folder.
    drawn: Option<Drawn>,
    /// How many times one did.
    times: u32,
}

impl Trial {
    fn character(&self) -> Option<KaraokeCharacter> {
        self.drawn.as_ref().map(|drawn| KaraokeCharacter {
            id: data::MINE.into(),
            version: self.times,
            author: drawn.author.clone(),
            license: drawn.license.clone(),
            withdrawn: false,
            data: drawn.data.clone(),
        })
    }
}

pub struct Characters {
    env: Arc<dyn CharacterEnv>,
    /// Held while what was downloaded changes, and while the gallery is asked.
    changing: Semaphore,
    /// The last list that was read: a character of it is downloaded without asking for it again.
    list: Mutex<Option<Arc<List>>>,
    trial: Mutex<Trial>,
    /// Held while the program works.
    working: Semaphore,
    /// The folder in `tmp/` where the program leaves its work.
    work: Mutex<Option<JobId>>,
    closing: watch::Sender<bool>,
    #[cfg(feature = "test-support")]
    patient: std::sync::atomic::AtomicBool,
}

fn failed(why: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::CharacterFailed, why)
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
        _ => ErrorCode::CharacterFailed,
    };
    CommandError::new(code, format!("the folder cannot be made: {e}"))
}

fn locked<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Characters {
    pub fn new(env: Arc<dyn CharacterEnv>) -> Arc<Self> {
        Arc::new(Self {
            env,
            changing: Semaphore::new(1),
            list: Mutex::default(),
            trial: Mutex::default(),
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

    /// Those that can sing besides the ones of ymd: the downloaded ones, by their name, and the one
    /// that is being tried.
    pub async fn all(&self) -> CmdResult<Vec<KaraokeCharacter>> {
        let shelf = self.env.characters_dir();
        let downloaded = blocking(move || {
            let mut all = shelf::all(&shelf);
            let seen = shelf::seen(&shelf).unwrap_or_else(|e| {
                // They can sing all the same.
                log::warn!("karaoke: nobody knows who was withdrawn: {:?}", e.code);
                shelf::Seen::default()
            });
            for one in &mut all {
                one.withdrawn = seen.withdrawn.contains(&one.id);
            }
            Ok(all)
        });
        let mut all = downloaded.await?;
        all.extend(locked(&self.trial).character());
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

    /// Where a downloaded one is. What cannot be an id is never part of a path.
    fn place_of(&self, id: &str) -> CmdResult<(PathBuf, String)> {
        if !data::is_id(id) {
            return Err(failed("it is not one of the gallery"));
        }
        Ok((self.env.characters_dir(), id.to_owned()))
    }

    /// Those that the gallery offers. It asks for its list.
    pub async fn gallery(&self) -> CmdResult<Vec<GalleryCharacter>> {
        let _changing = self.changing.acquire().await;
        let list = self.ask().await?;
        let shelf = self.env.characters_dir();
        blocking(move || {
            let shown = list.entries.iter().map(|entry| {
                let Entry {
                    character,
                    bytes,
                    small,
                    ..
                } = entry;
                let state = match shelf::find(&shelf, &character.id) {
                    None => GalleryState::New,
                    Some(here) if here.version < character.version => GalleryState::Newer,
                    Some(_) => GalleryState::Here,
                };
                GalleryCharacter {
                    character: character.clone(),
                    small: format!("data:image/png;base64,{small}"),
                    bytes: *bytes,
                    state,
                }
            });
            Ok(shown.collect())
        })
        .await
    }

    /// Asks for the list, and remembers it if it is not older than the last one. `changing` has to
    /// be held.
    async fn ask(&self) -> CmdResult<Arc<List>> {
        let key = self.env.gallery_key();
        let key = key
            .ok_or_else(|| signed::untrusted("has no key yet"))?
            .to_owned();
        let file = self
            .unless_closed(gallery::list(self.env.gallery()))
            .await?;
        let shelf = self.env.characters_dir();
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
            Ok(Arc::new(list))
        });
        let list = list.await?;
        *locked(&self.list) = Some(Arc::clone(&list));
        Ok(list)
    }

    /// Downloads one of the gallery, or the version of it that there is now. The one before is there
    /// until the new one is whole.
    pub async fn get(&self, id: &str) -> CmdResult<KaraokeCharacter> {
        let (shelf, id) = self.place_of(id)?;
        let _changing = self.changing.acquire().await;
        let offered = |list: Arc<List>| {
            let mut entries = list.entries.iter();
            entries.find(|one| one.character.id == id).cloned()
        };
        let known = locked(&self.list).clone();
        let entry = match known.and_then(offered) {
            Some(entry) => entry,
            // Somebody who sings in another computer can have one that came after that list.
            None => {
                let offered = offered(self.ask().await?);
                offered.ok_or_else(|| failed("the gallery does not have it"))?
            }
        };
        let (place, wanted) = (shelf.clone(), entry.clone());
        let here = blocking(move || {
            std::fs::create_dir_all(&place).map_err(|e| not_made(&e))?;
            Ok(shelf::has(&place, &wanted))
        });
        if here.await? {
            return Ok(entry.character);
        }
        let coming = shelf::coming(&shelf, &id);
        let came = gallery::sheet(self.env.gallery(), &entry, &coming);
        let came = self.unless_closed(came).await;
        blocking(move || {
            let put = came.and_then(|()| shelf::put(&shelf, &entry));
            put.inspect_err(|_| shelf::discard(&shelf, &id))?;
            Ok(entry.character)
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

    /// Reads a folder, and says what is wrong with it if it is no character. From then on it is the
    /// one that is being tried.
    pub async fn try_out(&self, folder: PathBuf) -> CmdResult<CharacterTrial> {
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
                Ok(CharacterTrial {
                    folder: shown,
                    character: trial.character(),
                    fault: None,
                    piece: None,
                })
            }
        }
    }

    /// What the program makes of a folder. `working` has to be held.
    async fn read(&self, exe: &Path, folder: &Path) -> CmdResult<Result<Drawn, Wrong>> {
        let id = JobId::new_v4();
        let work = crate::tmp::job_dir(&self.env.tmp_dir(), &id);
        *locked(&self.work) = Some(id);
        let read = async {
            tokio::fs::create_dir_all(&work)
                .await
                .map_err(|e| not_made(&e))?;
            let cleaned = trial::clean(exe, folder, &work, self.time_is_up(), self.closed()).await;
            if let Err(wrong) = cleaned.map_err(reason)? {
                return Ok(Err(wrong));
            }
            let work = work.clone();
            blocking(move || trial::made(&work).map_err(reason)).await
        };
        let read = read.await;
        // If it stays, the next sweep takes it.
        crate::tmp::remove_dir_retrying(&work).await;
        *locked(&self.work) = None;
        read
    }

    /// Reads the folder that is being tried once more, opens the form with its data and shows its
    /// sheet, for whoever drew it to add it there.
    pub async fn send(&self) -> CmdResult<()> {
        let folder = self
            .folder()
            .ok_or_else(|| failed("there is none to send"))?;
        let trial = self.try_out(folder.clone()).await?;
        let character = trial.character.ok_or_else(|| {
            let (fault, piece) = (trial.fault, trial.piece);
            failed(format!("it cannot be sent: {fault:?}, in {piece:?}"))
        })?;
        let env = Arc::clone(&self.env);
        blocking(move || {
            let written = skins::read(&folder.join(trial::DATA), trial::DATA_MAX);
            let written = written.map_err(|e| failed(format!("{}: {e}", trial::DATA)))?;
            env.open_page(&send::proposal(&character, &written)?)?;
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
            // It only fails when the characters are gone, which is the same.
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
        shelf::sweep(&self.env.characters_dir())
    }

    /// Stops everything and waits, not for long, until nothing is running.
    pub async fn shutdown(&self) {
        self.closing.send_replace(true);
        let idle = async { tokio::join!(self.changing.acquire(), self.working.acquire()) };
        if tokio::time::timeout(SHUTDOWN_LIMIT, idle).await.is_err() {
            log::warn!("characters: closing without waiting any longer");
        }
    }
}
