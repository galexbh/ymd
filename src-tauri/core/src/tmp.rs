//! The folders in `tmp/`: one per job of the queue and per run of an add-on, named by its id.
//!
//! yt-dlp takes a file that is already there for a finished one, so what it was writing when it
//! was killed (paused, or ymd quit) would pass for the download. [`prepare`] removes the three
//! kinds of half-made files it does not recognize; its own `.part` files stay, to continue them.

use crate::model::{AudioFormat, JobId};
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// `tmp/<id>`: where yt-dlp works for a job, named by its id in lowercase, hyphenated form.
pub(crate) fn job_dir(tmp_dir: &Path, id: &JobId) -> PathBuf {
    tmp_dir.join(id.to_string())
}

/// The job a folder of `tmp/` belongs to; `None` for a name [`job_dir`] would not give.
fn job_of_dir(name: &str) -> Option<JobId> {
    JobId::try_parse(name)
        .ok()
        .filter(|id| id.to_string() == name)
}

/// Deletes `tmp/<id>` of a discarded job.
pub fn discard_tmp(tmp_dir: &Path, id: &JobId) -> bool {
    std::fs::remove_dir_all(job_dir(tmp_dir, id)).is_ok()
}

/// Removes job dirs in `tmp_dir` (named by a job's UUID) that belong to no pending job; other
/// entries (e.g. cookie copies, see `auth::cookies::sweep_stale_copies`) are left alone.
/// Returns how many were removed.
///
/// `keep` runs once the dirs are listed. A job is known before it makes its dir, so one that
/// starts meanwhile is either not in the list or in what `keep` says.
pub fn sweep_orphan_tmp(tmp_dir: &Path, keep: impl FnOnce() -> HashSet<JobId>) -> usize {
    let Ok(entries) = std::fs::read_dir(tmp_dir) else {
        return 0;
    };
    let dirs: Vec<(PathBuf, JobId)> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|entry| {
            let id = job_of_dir(&entry.file_name().to_string_lossy())?;
            Some((entry.path(), id))
        })
        .collect();
    if dirs.is_empty() {
        return 0;
    }
    let keep = keep();
    let orphans = dirs.iter().filter(|(_, id)| !keep.contains(id));
    orphans
        .filter(|(dir, _)| std::fs::remove_dir_all(dir).is_ok())
        .count()
}

/// Removes a job's tmp dir. Windows may keep handles open briefly after a kill, so retry.
/// `false` when the dir is still there (the caller remembers it for `sweep_tmp`).
pub(crate) async fn remove_dir_retrying(dir: &Path) -> bool {
    for _ in 0..20 {
        match tokio::fs::remove_dir_all(dir).await {
            Ok(()) => return true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
    log::warn!("could not remove {}; will retry later", dir.display());
    false
}

/// Items of a playlist the job of `dir` has saved, so that it does not go through them again when it
/// is resumed.
pub(crate) fn saved_items(dir: &Path) -> PathBuf {
    dir.join("saved.txt")
}

/// Notes a video in `list`, in the format of yt-dlp's download archive. One that does not say its
/// site and its id cannot be told from the others.
pub(crate) fn note_saved(list: &Path, site: Option<&str>, id: Option<&str>) -> io::Result<()> {
    let (Some(site), Some(id)) = (site, id) else {
        return Ok(());
    };
    let line = format!("{} {id}\n", site.to_lowercase());
    let mut list = File::options().create(true).append(true).open(list)?;
    // At once: other downloads can be noting theirs.
    list.write_all(line.as_bytes())
}

/// The archive for yt-dlp to skip what is in `list`, if there is one. It is a copy: yt-dlp adds
/// lines to its archive before ymd has recorded the file, and even if it can't.
pub(crate) fn skip_list(dir: &Path, list: &Path) -> io::Result<Option<PathBuf>> {
    let skip = dir.join("skip.txt");
    match std::fs::copy(list, &skip) {
        Ok(_) => Ok(Some(skip)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Leaves `dir` ready for yt-dlp to go on from where it was killed; nothing to do in a new one.
/// `audio` is the format of an audio preset and `aria2c` says who downloads this time.
pub(crate) fn prepare(
    dir: &Path,
    output_dir: &Path,
    audio: Option<AudioFormat>,
    aria2c: bool,
) -> io::Result<()> {
    drop_partial_copies(dir, output_dir)?;
    let files = files_under(dir)?;
    if !aria2c {
        drop_aria2c_parts(&files)?;
    }
    if let Some(format) = audio {
        drop_half_converted(&files, format)?;
    }
    Ok(())
}

/// Deletes from `output_dir` the files yt-dlp was still copying there from `dir`, which it does
/// when they are on different drives. The original is only deleted after the copy.
pub(crate) fn drop_partial_copies(dir: &Path, output_dir: &Path) -> io::Result<()> {
    for original in files_under(dir)? {
        let Ok(name) = original.strip_prefix(dir) else {
            continue;
        };
        let copy = output_dir.join(name);
        if while_in_use(|| is_partial_copy(&copy, &original))? {
            remove(&copy)?;
        }
    }
    Ok(())
}

/// Whether `copy` is an unfinished copy of `original`: what it holds is the same, and the rest
/// is missing or still zeros (Windows reserves the whole size first). Any other content makes
/// it a file of its own, and so does a complete copy.
fn is_partial_copy(copy: &Path, original: &Path) -> io::Result<bool> {
    const CHUNK: u64 = 256 * 1024;
    let len = match std::fs::metadata(copy) {
        Ok(m) if m.is_file() => m.len(),
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let total = std::fs::metadata(original)?.len();
    if len > total {
        return Ok(false);
    }
    let (mut copy, mut original) = (File::open(copy)?, File::open(original)?);
    let (mut copied, mut wanted) = (Vec::new(), Vec::new());
    let mut missing = len < total;
    let mut left = len;
    while left > 0 {
        let n = left.min(CHUNK);
        for (file, buf) in [(&mut copy, &mut copied), (&mut original, &mut wanted)] {
            buf.clear();
            if file.take(n).read_to_end(buf)? as u64 != n {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }
        if copied != wanted {
            if copied.iter().zip(&wanted).any(|(c, w)| c != w && *c != 0) {
                return Ok(false);
            }
            missing = true;
        }
        left -= n;
    }
    Ok(missing)
}

/// Deletes what aria2c left half-downloaded. It fills a file in several places at once and its
/// `.aria2` file says where the holes are; yt-dlp's own downloader would continue from the end.
fn drop_aria2c_parts(files: &[PathBuf]) -> io::Result<()> {
    for control in files {
        if control.extension().is_some_and(|ext| ext == "aria2") {
            remove(&control.with_extension(""))?;
            remove(control)?;
        }
    }
    Ok(())
}

/// Deletes the audio FFmpeg was extracting: it writes straight to `X.mp3`, and yt-dlp only
/// deletes the `X.webm` it comes from when it is complete.
fn drop_half_converted(files: &[PathBuf], format: AudioFormat) -> io::Result<()> {
    const COVERS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "avif"];
    let converted: &[&str] = match format {
        // The original stream in a file of its own kind, when it did not come in one.
        AudioFormat::Best => &["m4a", "aac", "mp3", "opus", "ogg", "flac", "wav"],
        AudioFormat::Mp3 => &["mp3"],
        AudioFormat::M4a => &["m4a"],
        AudioFormat::Opus => &["opus"],
        AudioFormat::Flac => &["flac"],
    };
    let is = |file: &Path, exts: &[&str]| {
        file.extension()
            .is_some_and(|ext| exts.iter().any(|e| ext.eq_ignore_ascii_case(e)))
    };
    for file in files.iter().filter(|f| is(f, converted)) {
        let has_source = files.iter().any(|other| {
            other.parent() == file.parent()
                && other.file_stem() == file.file_stem()
                && !is(other, converted)
                && !is(other, COVERS)
        });
        if has_source {
            remove(file)?;
        }
    }
    Ok(())
}

/// Every file in `dir` and its folders; none when it does not exist.
fn files_under(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        for entry in entries {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                dirs.push(entry.path());
            } else if kind.is_file() {
                files.push(entry.path());
            }
        }
    }
    Ok(files)
}

fn remove(file: &Path) -> io::Result<()> {
    match while_in_use(|| std::fs::remove_file(file)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(io::Error::new(
            e.kind(),
            format!("could not delete {}: {e}", file.display()),
        )),
        _ => Ok(()),
    }
}

/// Runs `f` again, for up to 2 s, while Windows says that another program has the file open:
/// a process that was just killed takes a moment to let go of it.
pub(crate) fn while_in_use<T>(f: impl Fn() -> io::Result<T>) -> io::Result<T> {
    const SHARING_VIOLATION: i32 = 32;
    for _ in 0..20 {
        match f() {
            Err(e) if cfg!(windows) && e.raw_os_error() == Some(SHARING_VIOLATION) => {
                std::thread::sleep(Duration::from_millis(100));
            }
            result => return result,
        }
    }
    f()
}
