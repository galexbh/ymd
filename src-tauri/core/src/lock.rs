//! Who is using the folder of ymd.
//!
//! Each ymd that is open, with a window or without one, holds the same file of that folder. Whoever
//! is going to delete everything ([`crate::app::remove_all`]) waits until nobody does, and from then
//! on nobody can open ymd. The system lets go of the file when a process ends, however it ends.

use std::fs::{File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const FILE: &str = "open.lock";

/// How often whoever wants the folder alone asks again.
const AGAIN: Duration = Duration::from_millis(100);

/// Holds the folder along with every other ymd, until it is dropped.
#[derive(Debug)]
pub struct Open {
    _file: Option<File>,
}

/// Holds the folder alone, until it is dropped.
#[derive(Debug)]
pub struct Alone {
    file: File,
    path: PathBuf,
}

/// For a ymd that is going to write in `data_dir`, which is created if it isn't there. Nothing when
/// ymd is being removed: this one must not go on. May block (disk).
pub fn enter(data_dir: &Path) -> io::Result<Option<Open>> {
    // Whoever removes everything deletes the file before letting go of it, so the one that was opened
    // can be that one. From then on nobody can delete the one that is there.
    let first = open_or_create(data_dir)?;
    if !shared(&first)? {
        return Ok(None);
    }
    let file = open_or_create(data_dir)?;
    Ok(shared(&file)?.then_some(Open { _file: Some(file) }))
}

/// [`enter`] for the programs that only answer a question (the cookie bridge, the password helper):
/// it creates nothing. Without the file there is nobody removing anything.
pub fn enter_if_there(data_dir: &Path) -> io::Result<Option<Open>> {
    let file = match File::open(data_dir.join(FILE)) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Some(Open { _file: None })),
        Err(e) => return Err(e),
    };
    Ok(shared(&file)?.then_some(Open { _file: Some(file) }))
}

/// Takes the folder when nobody else has it, waiting for it up to `patience`. Nothing when somebody
/// still does. May block.
pub fn alone(data_dir: &Path, patience: Duration) -> io::Result<Option<Alone>> {
    let path = data_dir.join(FILE);
    let until = Instant::now() + patience;
    loop {
        let file = open_or_create(data_dir)?;
        while let Err(e) = file.try_lock() {
            match e {
                TryLockError::Error(e) => return Err(e),
                TryLockError::WouldBlock if Instant::now() >= until => return Ok(None),
                TryLockError::WouldBlock => std::thread::sleep(AGAIN),
            }
        }
        if is_held(&path)? {
            return Ok(Some(Alone { file, path }));
        }
        // Somebody else removed everything meanwhile, and that file with it.
    }
}

/// Whether somebody holds alone the file that is at `path`. Who has just taken one asks it to know if
/// that is the one that is there: nobody can share it, not even the same process.
fn is_held(path: &Path) -> io::Result<bool> {
    match File::open(path) {
        Ok(file) => Ok(!shared(&file)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

impl Alone {
    /// Deletes the file and then lets go of it. In that order nobody can take it meanwhile.
    pub fn leave(self) -> io::Result<()> {
        let deleted = match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
        drop(self.file);
        deleted
    }
}

fn open_or_create(data_dir: &Path) -> io::Result<File> {
    std::fs::create_dir_all(data_dir)?;
    let mut options = File::options();
    // It is always empty, so what it has does not matter.
    options.read(true).write(true).create(true).truncate(false);
    options.open(data_dir.join(FILE))
}

/// Whether `file` could be held along with the others.
fn shared(file: &File) -> io::Result<bool> {
    match file.try_lock_shared() {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_WAIT: Duration = Duration::ZERO;

    #[test]
    fn it_cannot_start_meanwhile() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("com.ymd.app");
        let remover = alone(&data, NO_WAIT).unwrap().unwrap();
        assert!(enter(&data).unwrap().is_none());
        assert!(enter_if_there(&data).unwrap().is_none());
        assert!(alone(&data, NO_WAIT).unwrap().is_none());
        remover.leave().unwrap();
        assert!(!data.join(FILE).exists());
        // It is a new ymd from then on.
        assert!(enter(&data).unwrap().is_some());
    }

    /// Two that remove everything, and a ymd that is opened between them.
    #[test]
    fn who_was_waiting_does_not_keep_a_file_that_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("com.ymd.app");
        let remover = alone(&data, NO_WAIT).unwrap().unwrap();
        let waiting = std::thread::spawn({
            let data = data.clone();
            move || alone(&data, Duration::from_secs(60)).unwrap().is_some()
        });
        std::thread::sleep(AGAIN * 2);
        remover.leave().unwrap();
        // If the other one was faster, this one cannot be opened.
        if let Some(window) = enter(&data).unwrap() {
            std::thread::sleep(AGAIN * 3);
            assert!(!waiting.is_finished());
            drop(window);
        }
        assert!(waiting.join().unwrap());
    }

    #[test]
    fn several_can_be_open() {
        let dir = tempfile::tempdir().unwrap();
        let window = enter(dir.path()).unwrap().unwrap();
        let helper = enter_if_there(dir.path()).unwrap().unwrap();
        assert!(alone(dir.path(), NO_WAIT).unwrap().is_none());
        drop(window);
        assert!(alone(dir.path(), NO_WAIT).unwrap().is_none());
        drop(helper);
        assert!(alone(dir.path(), NO_WAIT).unwrap().is_some());
    }

    #[test]
    fn a_helper_creates_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("com.ymd.app");
        assert!(enter_if_there(&data).unwrap().is_some());
        assert!(!data.exists());
    }

    #[test]
    fn it_waits_for_who_is_closing() {
        let dir = tempfile::tempdir().unwrap();
        let window = enter(dir.path()).unwrap().unwrap();
        let (said, heard) = std::sync::mpsc::channel();
        let data = dir.path().to_path_buf();
        let remover = std::thread::spawn(move || {
            said.send(()).unwrap();
            alone(&data, Duration::from_secs(30)).unwrap().is_some()
        });
        heard.recv().unwrap();
        drop(window);
        assert!(remover.join().unwrap());
    }

    /// Opening ymd does not take longer because of this (R2 in `docs/specs/desinstalar.md`).
    #[test]
    fn it_takes_no_time() {
        let dir = tempfile::tempdir().unwrap();
        drop(enter(dir.path()).unwrap());
        let mut times: Vec<Duration> = (0..100)
            .map(|_| {
                let start = Instant::now();
                assert!(enter(dir.path()).unwrap().is_some());
                start.elapsed()
            })
            .collect();
        times.sort_unstable();
        // The one in the middle: the others say what else the machine was doing.
        assert!(times[50] < Duration::from_millis(1), "{times:?}");
    }
}
