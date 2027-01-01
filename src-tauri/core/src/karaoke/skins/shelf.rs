//! What was downloaded of a kind: `<id>.png`, the sheet, and `<id>.json`, what the signed list said of
//! it.
//!
//! - A sheet is only given if it is still the one of the list. Any other is as if it were not there.
//! - While one is updated its data have both versions, and the sheet says which one is there. So
//!   whatever happens in between, the one before is still whole.
//! - `gallery.json` has the number of the last list that was seen, and what was withdrawn in it. Each
//!   kind has its own, with a number of its own.
//!
//! Everything here may block (disk).

use super::{is_id, not_made, read, signed, text};
use crate::karaoke::library;
use crate::model::{CmdResult, CommandError, ErrorCode, GalleryState};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

pub const SEEN: &str = "gallery.json";
/// How what is being written ends, until it is whole.
pub const HALF: &str = "new";

/// What a shelf can keep: a character or a stage.
pub trait Skin: Sized {
    /// Its name, and where its pieces are.
    type Data: Serialize + DeserializeOwned;
    /// One of the signed list.
    type Entry;
    /// What it is, for the errors and the logs.
    const KIND: &'static str;
    /// The error of what cannot be done with one.
    const FAILED: ErrorCode;
    /// Bytes of the largest sheet.
    const SHEET_MAX: u64;
    /// Bytes of the largest text: `gallery.json` has as many names as a list can.
    const TEXT_MAX: u64;

    fn of(id: &str, kept: Kept<Self::Data>) -> Self;
    fn listed(entry: &Self::Entry) -> Listed<'_>;
    /// What stays of one of the list next to its sheet.
    fn kept(entry: &Self::Entry) -> Kept<Self::Data>;
    fn name(data: &Self::Data) -> &str;
    /// The same, unless they cannot be.
    fn checked(data: Self::Data) -> Option<Self::Data>;
    fn is_sheet(sheet: &[u8], data: &Self::Data) -> bool;
    /// As [`Shelf::sweep`], of what only this kind has.
    fn sweep_more(_: &Shelf<Self>) -> usize {
        0
    }
}

/// Which sheet one of the list is.
pub struct Listed<'a> {
    pub id: &'a str,
    pub version: u32,
    pub sha256: &'a str,
}

/// What the list said of a sheet.
#[derive(Serialize, Deserialize)]
pub struct Kept<D> {
    pub version: u32,
    pub author: String,
    pub license: String,
    pub bytes: u64,
    pub sha256: String,
    pub data: D,
}

/// What is remembered of the lists there were.
#[derive(Default, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub number: u64,
    pub withdrawn: BTreeSet<String>,
}

/// A folder with those that were downloaded.
pub struct Shelf<S> {
    dir: PathBuf,
    of: PhantomData<S>,
}

/// What has the name of `file` while it is being written.
fn half(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(format!(".{HALF}"));
    name.into()
}

/// Names of the files there are in `dir`, with what each one ends in.
pub fn files(dir: &Path) -> Vec<(String, String)> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let names = entries.map(|entry| PathBuf::from(entry.file_name()));
    let part = |part: Option<&OsStr>| part.and_then(OsStr::to_str).map(str::to_owned);
    names
        .filter_map(|name| Some((part(name.file_stem())?, part(name.extension())?)))
        .collect()
}

pub fn delete(file: &Path) -> io::Result<()> {
    match crate::tmp::while_in_use(|| std::fs::remove_file(file)) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// How many of `files` could be deleted.
pub fn delete_all(files: impl Iterator<Item = PathBuf>) -> usize {
    files
        .filter(|file| std::fs::remove_file(file).is_ok())
        .count()
}

impl<S> Shelf<S> {
    pub fn new(dir: PathBuf) -> Self {
        let of = PhantomData;
        Self { dir, of }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn sheet_of(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.png"))
    }

    fn data_of(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    /// Where a sheet is downloaded, for [`Shelf::put`].
    pub fn coming(&self, id: &str) -> PathBuf {
        half(&self.sheet_of(id))
    }

    /// What a download that was cut left there.
    pub fn discard(&self, id: &str) {
        if let Err(e) = delete(&self.coming(id)) {
            log::warn!("karaoke: half a sheet cannot be deleted: {}", e.kind());
        }
    }
}

impl<S: Skin> Shelf<S> {
    pub fn error(what: &str, e: &io::Error) -> CommandError {
        let code = match e.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => ErrorCode::DiskFull,
            _ => S::FAILED,
        };
        CommandError::new(code, format!("{what}: {e}"))
    }

    /// Leaves `bytes` in `file`, whole or not at all.
    pub fn write(file: &Path, bytes: &[u8]) -> CmdResult<()> {
        let draft = half(file);
        let write = || {
            let mut file = File::create(&draft)?;
            file.write_all(bytes)?;
            // Or a power cut could leave its name without what it has.
            file.sync_all()
        };
        write().map_err(|e| Self::error(&format!("a file of a {}", S::KIND), &e))?;
        library::put(&draft, file)
    }

    fn read_text<T: DeserializeOwned>(file: &Path) -> io::Result<T> {
        Ok(serde_json::from_slice(&read(file, S::TEXT_MAX)?)?)
    }

    fn write_text(file: &Path, what: &impl Serialize) -> CmdResult<()> {
        let text = serde_json::to_vec(what).map_err(CommandError::unknown)?;
        Self::write(file, &text)
    }

    /// Makes the folder, if it is not there yet.
    pub fn make(&self) -> CmdResult<()> {
        std::fs::create_dir_all(&self.dir).map_err(|e| not_made(S::FAILED, &e))
    }

    /// What was said of the sheet that is there, and the sheet as it was read then. Nothing if any of
    /// them is not as it was left.
    fn open(&self, id: &str) -> Option<(Kept<S::Data>, Vec<u8>)> {
        let kept: Vec<Kept<S::Data>> = match Self::read_text(&self.data_of(id)) {
            Ok(kept) => kept,
            Err(e) if e.kind() == ErrorKind::NotFound => return None,
            Err(e) => {
                let (kind, why) = (S::KIND, e.kind());
                log::warn!("karaoke: the data of a {kind} cannot be read: {why}");
                return None;
            }
        };
        let sheet = read(&self.sheet_of(id), S::SHEET_MAX).ok()?;
        let sum = hex::encode(Sha256::digest(&sheet));
        let its = kept.into_iter().find(|one| one.sha256 == sum);
        // Somebody could have written in its file something that cannot be.
        let its = its.and_then(|one| {
            Some(Kept {
                author: text::line(&one.author)?,
                license: text::line(&one.license)?,
                data: S::checked(one.data)?,
                ..one
            })
        });
        let its = its.filter(|one| S::is_sheet(&sheet, &one.data));
        if its.is_none() {
            log::warn!("karaoke: a {} is not the one that was downloaded", S::KIND);
        }
        Some((its?, sheet))
    }

    /// One of those that were downloaded.
    pub fn find(&self, id: &str) -> Option<S> {
        self.open(id).map(|(kept, _)| S::of(id, kept))
    }

    /// Its sheet.
    pub fn sheet(&self, id: &str) -> Option<Vec<u8>> {
        self.open(id).map(|(_, sheet)| sheet)
    }

    /// Whether that same version of it is there.
    pub fn has(&self, entry: &S::Entry) -> bool {
        let wanted = S::listed(entry);
        self.open(wanted.id)
            .is_some_and(|(kept, _)| kept.version == wanted.version && kept.sha256 == wanted.sha256)
    }

    /// What can be done with one that the gallery has in that `version`.
    pub fn state(&self, id: &str, version: u32) -> GalleryState {
        match self.open(id) {
            None => GalleryState::New,
            Some((here, _)) if here.version < version => GalleryState::Newer,
            Some(_) => GalleryState::Here,
        }
    }

    /// All that were downloaded, by their name.
    pub fn all(&self) -> Vec<S> {
        let ids = files(&self.dir).into_iter();
        let ids = ids.filter(|(id, end)| end == "json" && is_id(id));
        let mut all: Vec<_> = ids
            .filter_map(|(id, _)| self.open(&id).map(|(kept, _)| (id, kept)))
            .collect();
        all.sort_by_cached_key(|(id, kept)| (S::name(&kept.data).to_lowercase(), id.clone()));
        all.into_iter().map(|(id, kept)| S::of(&id, kept)).collect()
    }

    /// Puts the sheet that came for `entry` ([`Shelf::coming`]) in its place, over the one before.
    pub fn put(&self, entry: &S::Entry) -> CmdResult<()> {
        let Listed { id, .. } = S::listed(entry);
        let before = self.open(id).map(|(kept, _)| kept);
        let both: Vec<_> = [S::kept(entry)].into_iter().chain(before).collect();
        Self::write_text(&self.data_of(id), &both)?;
        library::put(&self.coming(id), &self.sheet_of(id))
    }

    pub fn remove(&self, id: &str) -> CmdResult<()> {
        // Without its sheet it is not there any more, whatever happens to the rest.
        delete(&self.sheet_of(id))
            .and_then(|()| delete(&self.data_of(id)))
            .map_err(|e| Self::error(&format!("a {} cannot be deleted", S::KIND), &e))
    }

    /// Deletes what was left half done, and returns how many files went. Nothing may be coming.
    pub fn sweep(&self) -> usize {
        let files = files(&self.dir);
        let alone =
            |id: &str, other: &str| !files.iter().any(|(name, end)| name == id && end == other);
        let half_done = files.iter().filter(|(name, end)| match end.as_str() {
            HALF => true,
            "png" => is_id(name) && alone(name, "json"),
            "json" => is_id(name) && alone(name, "png"),
            _ => false,
        });
        let half_done = half_done.map(|(name, end)| self.dir.join(format!("{name}.{end}")));
        delete_all(half_done) + S::sweep_more(self)
    }

    /// What is remembered of the last list. If it cannot be read, it is an error and not a gallery
    /// that was never seen: an old list would pass for a new one.
    pub fn seen(&self) -> CmdResult<Seen> {
        match Self::read_text(&self.dir.join(SEEN)) {
            Ok(seen) => Ok(seen),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Seen::default()),
            // Whoever can write there can also delete it. What matters is that ymd goes on.
            Err(e)
                if e.kind() == ErrorKind::InvalidData || e.kind() == ErrorKind::UnexpectedEof =>
            {
                let kind = S::KIND;
                log::warn!("karaoke: what was seen of the {kind}s is damaged: it begins again");
                Ok(Seen::default())
            }
            Err(e) => Err(Self::error(
                &format!("what was seen of the {}s", S::KIND),
                &e,
            )),
        }
    }

    pub fn remember(&self, seen: &Seen) -> CmdResult<()> {
        Self::write_text(&self.dir.join(SEEN), seen)
    }

    /// Takes a list for the last one. One that is older than the one before is refused.
    pub fn saw(&self, now: &Seen) -> CmdResult<()> {
        let last = self.seen()?;
        if now.number < last.number {
            let (number, last) = (now.number, last.number);
            let why = format!("sent the list {number}, and the {last} was seen already");
            return Err(signed::untrusted(&why));
        }
        if *now == last {
            return Ok(());
        }
        self.make()?;
        self.remember(now)
    }
}
