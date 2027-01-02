//! The files of the tools: what an install or a remove does in their folder. It knows nothing of
//! downloads nor of whose turn it is: that is [`super::manager`].
//!
//! - what is there is swapped atomically: existing -> `.old`, staged -> final, then `.old` is
//!   deleted (works with a locked exe on Windows);
//! - `chmod +x` on Unix, `com.apple.quarantine` stripped on macOS;
//! - the folder can be one the user already had things in, so only what is surely of ymd is touched.

use super::catalog::{DepSpec, Pin};
use super::github::{Asset, Release};
use super::manifest::{self, Manifest};
use super::translator;
use crate::model::DepId;
use anyhow::Context;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// What an install got: checked, extracted and ready to go to its place.
pub(super) struct Fetched {
    /// Nothing when it was there.
    pub program: Option<Program>,
    /// Where the folder of each language is and where it goes.
    pub languages: Vec<(PathBuf, PathBuf)>,
    /// The same of [`DepSpec::extra`].
    pub extra: Option<(PathBuf, PathBuf)>,
}

pub(super) struct Program {
    pub release: Release,
    pub asset: Asset,
    /// Whether it was compared with a checksum of the publisher, or of ymd itself.
    pub verified: bool,
    /// Where each file is and where it goes.
    pub files: Vec<(PathBuf, PathBuf)>,
}

/// Makes the folder an install of `id` works in, after removing what a previous one that was
/// interrupted left behind.
pub(super) fn make_work_dir(
    bin_dir: &Path,
    id: DepId,
    files: &[String],
) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(bin_dir).with_context(|| format!("create {}", bin_dir.display()))?;
    for file in files.iter().filter(|f| leaves_part(f)) {
        let _ = std::fs::remove_file(with_suffix(&bin_dir.join(file), ".part"));
    }
    let prefix = format!(".ymd-work-{}-", manifest::key(id));
    for e in std::fs::read_dir(bin_dir).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with(&prefix) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    let work = bin_dir.join(format!("{prefix}{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&work)?;
    Ok(work)
}

/// Puts what was fetched for `spec` in its place and writes it down.
pub(super) fn put(bin_dir: &Path, spec: &DepSpec, fetched: Fetched) -> anyhow::Result<()> {
    for (from, to) in &fetched.languages {
        put_language(from, to).with_context(|| format!("could not write {}", to.display()))?;
    }
    // Its files are replaced one by one. Cut short, there is a bit of each version, and it must not
    // pass for a good one: it is verified again when all of them are there.
    let was_verified = fetched.program.is_some()
        && manifest::path(bin_dir).exists()
        && set_verified(bin_dir, spec.id, false)?;
    let program = fetched.program.iter().flat_map(|program| &program.files);
    for (i, (from, to)) in program.chain(&fetched.extra).enumerate() {
        let replaced = swap_into_place(from, to);
        if replaced.is_err() && i == 0 && was_verified {
            // Nothing has changed, so what there was is still good.
            if let Err(e) = set_verified(bin_dir, spec.id, true) {
                log::warn!("{} has to be installed again: {e:#}", spec.exe);
            }
        }
        replaced.with_context(|| format!("could not replace {}", to.display()))?;
    }
    if fetched.program.is_none() && fetched.extra.is_none() {
        return Ok(());
    }
    let mut files = spec.files();
    let extra = spec.extra.iter().filter(|extra| has_model(bin_dir, extra));
    files.extend(extra.map(|extra| extra.name.to_string()));
    let mut before = Vec::new();
    manifest::update(bin_dir, |m| {
        let place = m.deps.entry(manifest::key(spec.id).to_string());
        let place = place.or_default();
        before = listed(Some(place));
        if let Some(program) = fetched.program {
            let source = spec.source.as_ref();
            let revision = source.map(|source| program.release.revision(source, &program.asset));
            *place = manifest::Entry {
                revision: revision.unwrap_or_default(),
                tag: program.release.tag_name,
                asset: program.asset.name,
                verified: program.verified,
                installed_at: chrono::Utc::now().to_rfc3339(),
                files: Vec::new(),
            };
        }
        place.files.clone_from(&files);
    })?;
    // Such as the model a former version used.
    for old in before.iter().filter(|old| !files.contains(old)) {
        // The new one is in its place, so this stops nothing. But it can take hundreds of MB, and
        // the manifest does not list it any more.
        if let Err(e) = remove_managed(&bin_dir.join(old)) {
            tracing::warn!(file = %old, error = %e, "a file that is no longer used stays");
        }
    }
    Ok(())
}

/// Removes `files`, whatever a former version listed for `id`, and its entry.
pub(super) fn take_away(bin_dir: &Path, id: DepId, mut files: Vec<String>) -> anyhow::Result<()> {
    files.extend(listed(Manifest::load(bin_dir).get(id)));
    for file in files {
        let p = bin_dir.join(&file);
        remove_managed(&p).with_context(|| format!("could not remove {}", p.display()))?;
        if leaves_part(&file) {
            let _ = std::fs::remove_file(with_suffix(&p, ".part"));
        }
    }
    if id == DepId::Translator {
        let models = translator::models_dir(bin_dir);
        for pair in translator::installed(&models) {
            let language = models.join(pair);
            std::fs::remove_dir_all(&language)
                .with_context(|| format!("could not remove {}", language.display()))?;
        }
        // It stays if there is something else in it.
        let _ = std::fs::remove_dir(models);
    }
    if manifest::path(bin_dir).exists() {
        manifest::update(bin_dir, |m| {
            m.deps.remove(manifest::key(id));
        })?;
    }
    Ok(())
}

/// Puts the folder of a language in its place, whole.
fn put_language(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(models) = to.parent() {
        std::fs::create_dir_all(models)?;
    }
    match std::fs::remove_dir_all(to) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    std::fs::rename(from, to)
}

/// Writes down whether what there is of `id` is `verified`, and returns what was written before.
fn set_verified(bin_dir: &Path, id: DepId, verified: bool) -> anyhow::Result<bool> {
    let mut before = false;
    manifest::update(bin_dir, |m| {
        if let Some(entry) = m.deps.get_mut(manifest::key(id)) {
            before = std::mem::replace(&mut entry.verified, verified);
        }
    })?;
    Ok(before)
}

/// The files an entry of the manifest lists, to delete them. Only names: a path would lead out of
/// the folder.
pub(super) fn listed(entry: Option<&manifest::Entry>) -> Vec<String> {
    let files = entry.into_iter().flat_map(|entry| &entry.files);
    let plain = |f: &&String| {
        Path::new(f)
            .file_name()
            .is_some_and(|name| name == f.as_str())
    };
    files.filter(plain).cloned().collect()
}

/// Make a staged file runnable: `chmod 755` on Unix, drop quarantine on macOS.
pub(super) fn prepare_executable(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("xattr")
            .args(["-d", "com.apple.quarantine"])
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    let _ = path;
    Ok(())
}

/// Move `final_` out of the way (to `.old`), so a running/locked exe can still be replaced
/// on Windows. Uses a unique name if a stale `.old` cannot be removed.
fn move_aside(final_: &Path) -> std::io::Result<PathBuf> {
    let old = with_suffix(final_, ".old");
    let old = if old.exists() && std::fs::remove_file(&old).is_err() {
        with_suffix(final_, &format!(".{}.old", uuid::Uuid::new_v4().simple()))
    } else {
        old
    };
    std::fs::rename(final_, &old)?;
    Ok(old)
}

/// `existing -> .old`, `staged -> final`, delete `.old` (best effort: a locked exe on
/// Windows stays until the next start). Restores the old file if the final rename fails; when
/// not even that works, the error says where it is and the next start puts it back
/// ([`restore_replaced`]).
pub(super) fn swap_into_place(staged: &Path, final_: &Path) -> std::io::Result<()> {
    let old = if final_.exists() {
        Some(move_aside(final_)?)
    } else {
        None
    };
    if let Err(e) = std::fs::rename(staged, final_) {
        return Err(match &old {
            Some(old) => restore(old, final_, e),
            None => e,
        });
    }
    if let Some(old) = old {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

/// Puts `old` back after `cause` stopped its replacement. Returns the error to report.
pub(super) fn restore(old: &Path, final_: &Path, cause: std::io::Error) -> std::io::Error {
    match std::fs::rename(old, final_) {
        Ok(()) => cause,
        Err(e) => std::io::Error::new(
            cause.kind(),
            format!(
                "{cause}; the previous copy could not be put back ({e}) and is kept as {}",
                old.display()
            ),
        ),
    }
}

/// Delete a managed file; if it is locked (running exe on Windows), rename it aside instead.
fn remove_managed(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => match move_aside(path) {
            Ok(old) => {
                let _ = std::fs::remove_file(old);
                Ok(())
            }
            Err(_) => Err(e),
        },
    }
}

/// A file an install of ours can leave next to a managed executable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Leftover {
    /// `<exe>.old` or `<exe>.<uuid>.old`: the binary a swap replaced (see [`move_aside`]).
    Replaced,
    /// `<exe>.part`: an interrupted download.
    Partial,
}

/// Whether `<file>.part` can be ours. Former versions downloaded the programs next to where they
/// go. A model never was, so that one is a download of somebody else.
fn leaves_part(file: &str) -> bool {
    !file.ends_with(".gguf") && !file.ends_with(".onnx")
}

/// Which leftover of `exes` the file `name` is, if any. The bin dir can be any folder the user
/// picked (Downloads, `C:\tools`…), so a stranger's `backup.old` or `video.mp4.part` is not ours.
pub(super) fn leftover_of(name: &str, exes: &[String]) -> Option<Leftover> {
    exes.iter().find_map(|exe| {
        let rest = name.strip_prefix(exe.as_str())?.strip_prefix('.')?;
        if rest == "part" {
            return leaves_part(exe).then_some(Leftover::Partial);
        }
        let ours = rest == "old"
            || rest
                .strip_suffix(".old")
                .is_some_and(|id| id.len() == 32 && uuid::Uuid::try_parse(id).is_ok());
        ours.then_some(Leftover::Replaced)
    })
}

/// Puts back the tools a failed swap left only as `.old`: the manifest still lists them (a
/// removed tool is not listed) but their file is gone. With several copies, the newest one.
fn restore_replaced(bin_dir: &Path) {
    let manifest = Manifest::load(bin_dir);
    for name in manifest.deps.values().flat_map(|entry| &entry.files) {
        let exe = bin_dir.join(name);
        if exe.exists() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(bin_dir) else {
            return;
        };
        let newest = entries
            .flatten()
            .filter(|e| {
                leftover_of(&e.file_name().to_string_lossy(), std::slice::from_ref(name))
                    == Some(Leftover::Replaced)
            })
            .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
        let Some(old) = newest else { continue };
        match std::fs::rename(old.path(), &exe) {
            Ok(()) => {
                log::warn!("{name} was missing after a failed update; previous copy restored")
            }
            Err(e) => log::warn!("{name} is missing and its previous copy can't be restored: {e}"),
        }
    }
}

/// Best-effort removal of what previous swaps left next to `exes` and of the downloads and
/// `.ymd-work-*` dirs an interrupted install left behind. Every other file in the folder belongs
/// to the user and stays. Nothing can be installing or removing while it runs.
pub(super) fn clean(bin_dir: &Path, exes: &[String]) {
    restore_replaced(bin_dir);
    let Ok(entries) = std::fs::read_dir(bin_dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            if name.starts_with(".ymd-work-") {
                let _ = std::fs::remove_dir_all(e.path());
            }
            continue;
        }
        if leftover_of(&name, exes).is_some() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// The size of `file`, if it is there.
pub(super) fn size_of(file: &Path) -> Option<u64> {
    let meta = std::fs::metadata(file).ok()?;
    meta.is_file().then_some(meta.len())
}

/// Whether the model of a tool is where it should be. Its checksum was looked at when it was
/// put there; reading it again takes seconds.
pub(super) fn has_model(bin_dir: &Path, model: &Pin) -> bool {
    size_of(&bin_dir.join(&*model.name)) == Some(model.bytes)
}

pub(super) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s: OsString = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}
