//! The files of the person: a sound or a video that they already have becomes an entry of the
//! catalog. ymd only notes where it is: it does not move, copy, rename or delete it.

use super::{blocking, App, Event};
use crate::addon::media::{self, About};
use crate::addon::Stop;
use crate::deps::Tools;
use crate::history::{Noted, Own};
use crate::karaoke::lyrics::plain;
use crate::model::{CmdResult, CommandError, ErrorCode, FilesAdded, JobError, RefusedFile};
use std::fs::Metadata;
use std::future::Future;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How many files are added at once. The window says it (`too_many_files`).
pub const MOST: usize = 50;
/// Characters of a title.
const TITLE_CHARS: usize = 256;

/// What was dropped on the window waits here until its page asks for it, or says that it can't be
/// now. What is dropped next takes its place.
#[derive(Default)]
pub struct Dropped(Mutex<Vec<PathBuf>>);

impl Dropped {
    fn replace(&self, files: Vec<PathBuf>) -> Vec<PathBuf> {
        let mut waiting = self.0.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::replace(&mut *waiting, files)
    }
}

impl App {
    /// Something is dragged over the window, or nothing any more. Its page only knows whether there
    /// are files: a link of the browser is none, and on Linux it comes among the paths as it is.
    pub fn files_over(&self, paths: &[PathBuf]) {
        let some = paths.iter().any(|path| path.is_absolute());
        self.core.shell.emit(Event::FilesOver(some));
    }

    /// Something was dropped on the window. Its page asks for the files without knowing which ones.
    pub fn files_dropped(&self, paths: &[PathBuf]) {
        let files = paths.iter().filter(|path| path.is_absolute());
        let files: Vec<_> = files.cloned().collect();
        let some = !files.is_empty();
        self.dropped.replace(files);
        self.core.shell.emit(Event::FilesOver(false));
        if some {
            self.core.shell.emit(Event::FilesDropped);
        }
    }

    /// Adds what was dropped the last time to the catalog, and to `album`, once.
    pub async fn add_dropped(&self, album: Option<i64>) -> CmdResult<FilesAdded> {
        let files = self.dropped.replace(Vec::new());
        self.add_files(files, album).await
    }

    pub fn forget_dropped(&self) {
        self.dropped.replace(Vec::new());
    }

    /// «Agregar archivos»: adds the ones that `ask` brings, or `None` if it brings nothing. Without
    /// FFmpeg nobody can tell what they are, so it does not ask.
    pub async fn add_picked(
        &self,
        ask: impl Future<Output = CmdResult<Option<Vec<PathBuf>>>>,
        album: Option<i64>,
    ) -> CmdResult<Option<FilesAdded>> {
        if self.core.tools().await.ffmpeg_dir.is_none() {
            return Err(media::missing());
        }
        match ask.await? {
            Some(files) => self.add_files(files, album).await.map(Some),
            None => Ok(None),
        }
    }

    /// Adds `files` to the catalog, and to `album`. What is wrong with one says nothing of the
    /// others, and an album that is gone says nothing of any.
    pub async fn add_files(
        &self,
        files: Vec<PathBuf>,
        album: Option<i64>,
    ) -> CmdResult<FilesAdded> {
        self.add_files_in(files, album, media::LIMIT).await
    }

    /// [`App::add_files`], waiting `each` for a file.
    pub async fn add_files_in(
        &self,
        files: Vec<PathBuf>,
        album: Option<i64>,
        each: Duration,
    ) -> CmdResult<FilesAdded> {
        let tools = self.core.tools().await;
        if tools.ffmpeg_dir.is_none() {
            return Err(media::missing());
        }
        let (mut own, mut refused) = (Vec::new(), Vec::new());
        let mut answers = true;
        // One at a time: they are usually in the same disk.
        for (n, file) in files.into_iter().enumerate() {
            let name = file.file_name().unwrap_or(file.as_os_str());
            let name = plain(&name.to_string_lossy());
            let read = if n >= MOST {
                let why = format!("{MOST} files are added at once");
                Err(CommandError::new(ErrorCode::TooManyFiles, why))
            } else if !answers {
                // It would wait as long for each one.
                Err(media::no_answer("the one before did not answer"))
            } else {
                read(file, each, &tools).await
            };
            match read {
                Ok(file) => own.push(file),
                Err(CommandError { code, detail }) => {
                    answers &= code != ErrorCode::DiskUnreachable;
                    let error = JobError { code, detail };
                    refused.push(RefusedFile { name, error });
                }
            }
        }
        let history = self.core.history.clone();
        let (noted, album) = blocking(move || history.add_own(&own, album)).await?;
        let (mut items, mut already) = (Vec::new(), Vec::new());
        for noted in noted {
            match noted {
                Noted::New(item) => items.push(item),
                Noted::Already(item) => already.push(item),
            }
        }
        // One that was there can be a song, and those say which albums they are in.
        if album.is_some() && !already.is_empty() {
            self.core.shell.emit(Event::KaraokeSongs);
        }
        // Nothing of which files they are.
        let codes: Vec<_> = refused.iter().map(|file| file.error.code).collect();
        log::info!(
            "own files: {} added, {} already there, refused: {codes:?}",
            items.len(),
            already.len()
        );
        Ok(FilesAdded {
            items,
            already,
            refused,
            album,
        })
    }
}

/// What a file is, asking first what costs less.
async fn read(file: PathBuf, limit: Duration, tools: &Tools) -> CmdResult<Own> {
    let began = Instant::now();
    let Some(filepath) = file.to_str().map(String::from) else {
        return Err(CommandError::unknown("its path is not text"));
    };
    let looked = tokio::task::spawn_blocking(move || size_of(&file).map(|size| (file, size)));
    // A network drive that is off can take longer: it is left asking by itself.
    let looked = tokio::time::timeout(limit, looked).await;
    let looked = looked.map_err(|_| media::no_answer("the disk did not answer"))?;
    let (file, size) = looked.map_err(CommandError::unknown)??;
    let left = limit.saturating_sub(began.elapsed());
    // Nobody can stop it, and it is not long.
    let about = media::look(&file, left, tools, std::future::pending()).await;
    let about = about.map_err(|stop| match stop {
        Stop::Failed(e) => e,
        Stop::Canceled => CommandError::unknown("nobody waits for it any more"),
    })?;
    let kind = about.kind();
    let kind = kind.ok_or_else(|| not_media("there is nothing to see nor to hear in it"))?;
    if about.duration.is_none() {
        // Every add-on needs it.
        let why = "it does not say how long it is";
        return Err(CommandError::new(ErrorCode::FileDamaged, why));
    }
    Ok(Own {
        filepath,
        title: title_of(&about, &file),
        kind,
        size,
    })
}

/// The size of a file that can be of a sound or a video and can be read. May block (disk).
fn size_of(file: &Path) -> CmdResult<u64> {
    if !is_plain(file) {
        return Err(not_media("it is not the path of a file"));
    }
    if !is_named_as_media(file) {
        return Err(not_media("its name is not of a sound nor of a video"));
    }
    let unreadable = |e: std::io::Error| {
        let code = match e.kind() {
            ErrorKind::NotFound => ErrorCode::FileChanged,
            ErrorKind::PermissionDenied => ErrorCode::PermissionDenied,
            _ => ErrorCode::Unknown,
        };
        CommandError::new(code, e.to_string())
    };
    let about = std::fs::metadata(file).map_err(unreadable)?;
    if !about.is_file() {
        return Err(not_media("it is not a file"));
    }
    if is_only_in_the_cloud(attributes(&about)) {
        let why = "what it has is not in this computer";
        return Err(CommandError::new(ErrorCode::FileInCloud, why));
    }
    // FFmpeg says the same of one that it may not read and of one that is damaged.
    std::fs::File::open(file).map_err(unreadable)?;
    Ok(about.len())
}

fn not_media(why: &str) -> CommandError {
    CommandError::new(ErrorCode::NotMedia, why)
}

/// Whether it is written as the path of a file in a disk. A device or a pipe also has a path, and
/// only asking what it is can already open it.
fn is_plain(file: &Path) -> bool {
    let shares = |share: &std::ffi::OsStr| {
        let pipes = ["pipe", "mailslot", "ipc$"];
        !pipes.iter().any(|pipe| share.eq_ignore_ascii_case(pipe))
    };
    let in_a_disk = match file.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(_) | Prefix::VerbatimDisk(_) => true,
            Prefix::UNC(_, share) | Prefix::VerbatimUNC(_, share) => shares(share),
            Prefix::DeviceNS(_) | Prefix::Verbatim(_) => false,
        },
        _ => true,
    };
    // Windows takes what comes after a colon as another content of the same file: `a.exe:b.mp3`
    // is in `a.exe`.
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let is_other = cfg!(windows) && (name.contains(':') || is_a_device(&name));
    file.is_absolute() && in_a_disk && !is_other
}

/// The names that Windows keeps for its devices, in any folder. Until Windows 11, also with an ending.
fn is_a_device(name: &str) -> bool {
    let name = name.split('.').next().unwrap_or(name).trim_end();
    let name = name.to_ascii_uppercase();
    let port = ["COM", "LPT"]
        .iter()
        .find_map(|port| name.strip_prefix(port));
    let is_port = |number: &str| number.chars().count() == 1 && number.contains(char::is_numeric);
    port.is_some_and(is_port)
        || ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&name.as_str())
}

/// What opens a file is chosen by its name, so one of a program never gets in.
fn is_named_as_media(file: &Path) -> bool {
    let extension = file.extension().unwrap_or_default();
    let mut known = media::EXTENSIONS.iter();
    known.any(|known| extension.eq_ignore_ascii_case(known))
}

/// What Windows says of a file whose content is not all in this computer: reading it brings the rest.
/// `FILE_ATTRIBUTE_RECALL_ON_OPEN` does not count, because it only comes when a folder is listed.
/// Asking a file, its number is that of one with extended attributes.
const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

fn is_only_in_the_cloud(attributes: u32) -> bool {
    attributes & RECALL_ON_DATA_ACCESS != 0
}

#[cfg(windows)]
fn attributes(about: &Metadata) -> u32 {
    std::os::windows::fs::MetadataExt::file_attributes(about)
}

/// The others do not say it.
#[cfg(not(windows))]
fn attributes(_: &Metadata) -> u32 {
    0
}

/// «Artist - Title», only the title, or the name of the file.
fn title_of(about: &About, file: &Path) -> String {
    let said = |tag: &Option<String>| {
        let tag = plain(tag.as_deref()?);
        (!tag.is_empty()).then_some(tag)
    };
    let title = said(&about.title).map(|title| match said(&about.artist) {
        Some(artist) => format!("{artist} - {title}"),
        None => title,
    });
    let title = title.unwrap_or_else(|| {
        let name = file.file_stem().unwrap_or_default();
        plain(&name.to_string_lossy())
    });
    title.chars().take(TITLE_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn the_title_comes_from_the_tags_or_the_name() {
        let file = Path::new("/music/ensayo-07.final.mp3");
        let of = |title: Option<&str>, artist: Option<&str>| {
            let [title, artist] = [title, artist].map(|tag| tag.map(String::from));
            let about = About {
                title,
                artist,
                ..About::default()
            };
            title_of(&about, file)
        };
        assert_eq!(
            of(Some("Ensayo"), Some("Los Faroles")),
            "Los Faroles - Ensayo"
        );
        assert_eq!(of(Some("Ensayo"), None), "Ensayo");
        assert_eq!(of(None, Some("Los Faroles")), "ensayo-07.final");
        assert_eq!(of(None, None), "ensayo-07.final");
        // Somebody wrote it: it takes one line, and hides nothing.
        assert_eq!(
            of(Some("Una\n\u{202e}canción\0"), Some(" \t")),
            "Una canción"
        );
        assert_eq!(of(Some(&"á".repeat(999)), None), "á".repeat(256));
    }

    #[test]
    fn only_sound_and_video_get_in() {
        let gets_in = |name: &str| is_named_as_media(&Path::new("/a").join(name));
        for name in ["a.mp3", "a.MP3", "a.b.webm", "a.Opus", "-i.wav", "%03d.mkv"] {
            assert!(gets_in(name), "{name}");
        }
        let programs = [
            "a.exe",
            "a.bat",
            "a.mp3.exe",
            "a.lnk",
            "a.url",
            "a.html",
            "a.swf",
            "a.m3u8",
            "a.pls",
            "a.jpg",
            "a.srt",
            "mp3",
            ".mp3",
            "a.mp3 ",
            "a.",
        ];
        for name in programs {
            assert!(!gets_in(name), "{name}");
        }
    }

    #[test]
    fn a_device_is_not_a_file() {
        let relative = ["a.mp3", "./a.mp3", "NUL", ""];
        #[cfg(windows)]
        let others = [
            r"\\.\NUL",
            r"\\.\pipe\a.mp3",
            r"\\.\C:\a.mp3",
            r"\\?\GLOBALROOT\Device\Null\a.mp3",
            r"\\localhost\pipe\a.mp3",
            r"\\?\UNC\localhost\PIPE\a.mp3",
            r"\\localhost\mailslot\a.mp3",
            r"C:\a\b.exe:c.mp3",
            r"C:\a\NUL.mp3",
            r"C:\a\com1.mp3",
            r"C:\a\Lpt¹ .b.mp3",
            r"C:a.mp3",
            r"\a.mp3",
        ];
        #[cfg(not(windows))]
        let others: [&str; 0] = [];
        for path in relative.into_iter().chain(others) {
            assert!(!is_plain(Path::new(path)), "{path}");
        }
        #[cfg(windows)]
        let files = [
            r"C:\a b\ñ.mp3",
            r"C:\NUL\compás.mp3",
            r"C:\a\com10.mp3",
            r"\\?\C:\a.mp3",
            r"\\nas\música\a.mp3",
            r"\\?\UNC\nas\pipes\a.mp3",
        ];
        #[cfg(not(windows))]
        let files = ["/a b/ñ.mp3", "/a/b:c.mp3"];
        for path in files {
            assert!(is_plain(Path::new(path)), "{path}");
        }
        // Those that are written as any other, the disk tells apart.
        let code = |path: &Path| size_of(path).unwrap_err().code;
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("a.mp3");
        std::fs::create_dir(&folder).unwrap();
        assert_eq!(code(&folder), ErrorCode::NotMedia);
        assert_eq!(code(&folder.join("b.mp3")), ErrorCode::FileChanged);
    }

    #[test]
    fn a_file_in_the_cloud_is_not_read() {
        // As OneDrive leaves one: archive, sparse, reparse point, unpinned and offline.
        const REST: u32 = 0x20 | 0x200 | 0x400 | 0x0010_0000 | 0x1000;
        assert!(is_only_in_the_cloud(REST | RECALL_ON_DATA_ACCESS));
        // One that was downloaded, or that is always kept here.
        assert!(!is_only_in_the_cloud(0x20 | 0x400));
        assert!(!is_only_in_the_cloud(0x20 | 0x400 | 0x0008_0000));
        // One with extended attributes.
        assert!(!is_only_in_the_cloud(0x20 | 0x0004_0000));
        let file = tempfile::NamedTempFile::new().unwrap();
        assert!(!is_only_in_the_cloud(attributes(
            &file.as_file().metadata().unwrap()
        )));
    }
}
