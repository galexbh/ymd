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

use super::skins::folder::SHEET;
use super::skins::program::{Desk, Seat};
use super::skins::shelf::Seen;
use super::skins::{self, locked, signed, SkinEnv};
use crate::addon::{blocking, SHUTDOWN_LIMIT};
use crate::model::{
    CharacterTrial, CmdResult, CommandError, ErrorCode, GalleryCharacter, JobId, KaraokeCharacter,
};
use folder::KIT;
use list::{Entry, List};
use shelf::Shelf;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::sync::Semaphore;
use trial::{Drawn, Wrong};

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
    env: Arc<dyn SkinEnv>,
    /// Held while what was downloaded changes, and while the gallery is asked.
    changing: Semaphore,
    /// The last list that was read: a character of it is downloaded without asking for it again.
    list: Mutex<Option<Arc<List>>>,
    trial: Mutex<Trial>,
    desk: Desk,
}

fn failed(why: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::CharacterFailed, why)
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

impl Characters {
    pub fn new(env: Arc<dyn SkinEnv>) -> Arc<Self> {
        let desk = Desk::new(Arc::clone(&env), ErrorCode::CharacterFailed);
        Arc::new(Self {
            env,
            changing: Semaphore::new(1),
            list: Mutex::default(),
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
        Shelf::new(self.env.characters_dir())
    }

    /// Those that can sing besides the ones of ymd: the downloaded ones, by their name, and the one
    /// that is being tried.
    pub async fn all(&self) -> CmdResult<Vec<KaraokeCharacter>> {
        let shelf = self.shelf();
        let downloaded = blocking(move || {
            let mut all = shelf.all();
            let seen = shelf.seen().unwrap_or_else(|e| {
                // They can sing all the same.
                log::warn!("karaoke: nobody knows who was withdrawn: {:?}", e.code);
                Seen::default()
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
    pub async fn gallery(&self) -> CmdResult<Vec<GalleryCharacter>> {
        let _changing = self.changing.acquire().await;
        let list = self.ask().await?;
        let shelf = self.shelf();
        blocking(move || {
            let shown = list.entries.iter().map(|entry| {
                let Entry {
                    character,
                    bytes,
                    small,
                    ..
                } = entry;
                let state = shelf.state(&character.id, character.version);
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
            .desk
            .unless_closed(gallery::list(self.env.gallery()))
            .await?;
        let shelf = self.shelf();
        let list = blocking(move || {
            let list = list::read(&file, &key)?;
            shelf.saw(&Seen {
                number: list.number,
                withdrawn: list.withdrawn.iter().cloned().collect(),
            })?;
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
        let (place, wanted) = (self.shelf(), entry.clone());
        let here = blocking(move || {
            place.make()?;
            Ok(place.has(&wanted))
        });
        if here.await? {
            return Ok(entry.character);
        }
        let coming = shelf.coming(&id);
        let came = gallery::sheet(self.env.gallery(), &entry, &coming);
        let came = self.desk.unless_closed(came).await;
        blocking(move || {
            let put = came.and_then(|()| shelf.put(&entry));
            put.inspect_err(|_| shelf.discard(&id))?;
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

    /// Reads a folder, and says what is wrong with it if it is no character. From then on it is the
    /// one that is being tried.
    pub async fn try_out(&self, folder: PathBuf) -> CmdResult<CharacterTrial> {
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
                Ok(CharacterTrial {
                    folder: shown,
                    character: trial.character(),
                    fault: None,
                    piece: None,
                })
            }
        }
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
        self.shelf().sweep()
    }

    /// Stops everything and waits, not for long, until nothing is running.
    pub async fn shutdown(&self) {
        self.desk.close();
        let idle = async { tokio::join!(self.changing.acquire(), self.desk.idle()) };
        if tokio::time::timeout(SHUTDOWN_LIMIT, idle).await.is_err() {
            log::warn!("characters: closing without waiting any longer");
        }
    }
}
