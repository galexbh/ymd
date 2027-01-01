//! Install / verify / update / remove managed binaries. Owner: A.
//!
//! Contract:
//! - downloads, verifies SHA-256 when the source publishes one, aborts on mismatch
//!   without touching the installed binary;
//! - swaps atomically: existing -> `.old`, `.part` -> final, then deletes `.old` (works with a
//!   locked exe on Windows);
//! - `chmod +x` on Unix, strips `com.apple.quarantine` on macOS;
//! - never updates yt-dlp while jobs are running (caller checks `JobManager::active_count`);
//! - an install can be canceled until its files start to be replaced;
//! - what an interrupted one left is cleaned before the folder is first used, not when the
//!   manager is made: that is on the main thread.
//!
//! Archives are downloaded and extracted inside a per-install work dir in the bin dir
//! (`.ymd-work-<dep>-<uuid>`), so the final rename never crosses filesystems. What was
//! installed (tag, revision, verified) is kept in `bin_dir/.ymd-manifest.json`.

use super::catalog::{self, ArchiveKind, Checksum, DepSpec, Host, Pin, Platform, Source};
use super::download::{self, Size};
use super::github::{self, Asset, Release};
use super::karaoke::Karaoke;
use super::manifest::{self, Manifest};
use super::separator::{self, Separator};
use super::transcriber::{Engine, Transcriber};
use super::translator::{self, Translator};
use super::version::{self, Probe, Tool};
use super::{archive, jsruntime, nodejs, verify, Tools};
use crate::model::{
    DepId, DepPhase, DepProgress, DepState, DepStatus, DepsReport, JsRuntimeInfo, UpdateChannel,
};
use crate::paths::{exe_name, without_home, AppPaths};
use anyhow::{anyhow, bail, Context};
use std::collections::HashMap;
use std::ffi::OsString;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::{watch, Notify};

pub type ProgressFn = std::sync::Arc<dyn Fn(DepProgress) + Send + Sync>;

pub const GITHUB_API: &str = "https://api.github.com";

/// Why an install ended without a failure and without its files.
#[derive(Debug, thiserror::Error)]
#[error("canceled")]
pub struct Canceled;

#[derive(Default)]
struct InstallSlot {
    turn: tokio::sync::Mutex<()>,
    /// Stops the install under way and those waiting for it.
    cancel: Notify,
}

type InstallSlots = HashMap<(PathBuf, DepId), Arc<InstallSlot>>;

/// One lock per (bin dir, dep): serializes install/remove of the same files and lets
/// `report` show `installing` while one runs. Process-wide because the app may rebuild
/// its `DepsManager` (e.g. when the bin dir setting changes) while an install is running.
static INSTALL_LOCKS: LazyLock<Mutex<InstallSlots>> = LazyLock::new(Mutex::default);

fn install_lock(bin_dir: &Path, id: DepId) -> Arc<InstallSlot> {
    let mut map = INSTALL_LOCKS.lock().unwrap_or_else(|p| p.into_inner());
    map.entry((bin_dir.to_path_buf(), id)).or_default().clone()
}

fn is_installing(bin_dir: &Path, id: DepId) -> bool {
    let map = INSTALL_LOCKS.lock().unwrap_or_else(|p| p.into_inner());
    map.get(&(bin_dir.to_path_buf(), id))
        .is_some_and(|l| l.turn.try_lock().is_err())
}

fn tool_for(id: DepId) -> Tool {
    match id {
        DepId::Ytdlp => Tool::Ytdlp,
        DepId::Ffmpeg => Tool::Ffmpeg,
        DepId::Node => Tool::Node,
        DepId::Aria2c => Tool::Aria2c,
        DepId::Atomicparsley => Tool::AtomicParsley,
        DepId::Transcriber => Tool::Transcriber,
        DepId::Translator => Tool::Translator,
        DepId::Separator => Tool::Separator,
        DepId::Karaoke => Tool::Karaoke,
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s: OsString = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// A system copy is outdated when the release uses real version tags (not a rolling tag like
/// `latest`) and its known version is older than the tag. Unknown versions are not flagged.
fn system_outdated(
    source: &crate::deps::catalog::Source,
    tag: &str,
    version: &Option<String>,
) -> bool {
    source.tag.is_none()
        && version
            .as_deref()
            .is_some_and(|v| !version::at_least(v, version::normalize_tag(tag)))
}

/// Where Homebrew puts the programs on macOS: GUI apps launched from Finder do not get it on PATH.
pub(super) const HOMEBREW: &[&str] = if cfg!(target_os = "macos") {
    &["/opt/homebrew/bin", "/usr/local/bin"]
} else {
    &[]
};

/// Path of `exe` on the system: on PATH or else in one of the `more` folders. A copy that is
/// `ours` doesn't count.
pub(super) fn on_system(
    exe: &str,
    more: &[impl AsRef<Path>],
    ours: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let more = more.iter().map(|dir| dir.as_ref().join(exe_name(exe)));
    let listed = which::which(exe).into_iter();
    listed
        .chain(more.filter(|file| file.is_file()))
        .find(|file| !ours(file))
}

/// Path of `exe` on the system. Anything inside `bin_dir` is managed, not system.
fn system_path(exe: &str, bin_dir: &Path) -> Option<PathBuf> {
    let inside_bin = |p: &Path| {
        p.parent().is_some_and(|d| {
            d == bin_dir
                || matches!((d.canonicalize(), bin_dir.canonicalize()), (Ok(a), Ok(b)) if a == b)
        })
    };
    on_system(exe, HOMEBREW, inside_bin)
}

/// The tools as they are now, except for the JS runtime. Managed copies win over system ones.
fn find_tools(paths: &AppPaths) -> Tools {
    let resolve = |exe: &str| {
        let managed = paths.bin(exe);
        if managed.is_file() {
            Some(managed)
        } else {
            system_path(exe, &paths.bin_dir)
        }
    };
    Tools {
        ytdlp: resolve("yt-dlp"),
        ffmpeg_dir: resolve("ffmpeg").and_then(|p| p.parent().map(Path::to_path_buf)),
        js_runtime: None,
        aria2c: resolve("aria2c"),
        atomicparsley: resolve("AtomicParsley"),
    }
}

/// Make a staged file runnable: `chmod 755` on Unix, drop quarantine on macOS.
fn prepare_executable(path: &Path) -> std::io::Result<()> {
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
pub(crate) fn swap_into_place(staged: &Path, final_: &Path) -> std::io::Result<()> {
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
fn restore(old: &Path, final_: &Path, cause: std::io::Error) -> std::io::Error {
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

/// The files an entry of the manifest lists, to delete them. Only names: a path would lead out of
/// the folder.
fn listed(entry: Option<&manifest::Entry>) -> Vec<String> {
    let files = entry.into_iter().flat_map(|entry| &entry.files);
    let plain = |f: &&String| {
        Path::new(f)
            .file_name()
            .is_some_and(|name| name == f.as_str())
    };
    files.filter(plain).cloned().collect()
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
enum Leftover {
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
fn leftover_of(name: &str, exes: &[String]) -> Option<Leftover> {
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

/// Names of every file ymd can install on this platform.
fn managed_file_names(channel: UpdateChannel) -> Vec<String> {
    DepId::ALL
        .into_iter()
        .flat_map(|id| {
            catalog::spec(id, Platform::current(), catalog::channel_repo(channel)).files()
        })
        .collect()
}

/// The size of `file`, if it is there.
fn size_of(file: &Path) -> Option<u64> {
    let meta = std::fs::metadata(file).ok()?;
    meta.is_file().then_some(meta.len())
}

/// Whether the model of a tool is where it should be. Its checksum was looked at when it was
/// put there; reading it again takes seconds.
fn has_model(bin_dir: &Path, model: &Pin) -> bool {
    size_of(&bin_dir.join(&*model.name)) == Some(model.bytes)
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
/// to the user and stays. While an install or a remove runs, those files are its own: it does
/// nothing.
fn clean_old_files(bin_dir: &Path, exes: &[String]) {
    // It takes the turn of every tool, so that none begins until the end.
    let slots = DepId::ALL.map(|id| install_lock(bin_dir, id));
    let turns: Result<Vec<_>, _> = slots.iter().map(|slot| slot.turn.try_lock()).collect();
    if turns.is_err() {
        return;
    }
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

/// Cleans the folder if it was not `cleaned` yet.
fn clean_once(cleaned: &OnceLock<()>, bin_dir: &Path, channel: UpdateChannel) {
    cleaned.get_or_init(|| clean_old_files(bin_dir, &managed_file_names(channel)));
}

/// How long a JS runtime detection is reused: each one starts up to five `--version`
/// processes, and every job, probe and cookie test needs the runtime.
pub const RUNTIME_CACHE_TTL: Duration = Duration::from_secs(10 * 60);

/// The last JS runtime detection and when it ran.
#[derive(Default)]
struct RuntimeCache {
    at: Option<Instant>,
    runtimes: Vec<JsRuntimeInfo>,
}

impl RuntimeCache {
    /// The cached list while younger than `ttl`.
    fn fresh(&self, now: Instant, ttl: Duration) -> Option<Vec<JsRuntimeInfo>> {
        let at = self.at?;
        (now.saturating_duration_since(at) < ttl).then(|| self.runtimes.clone())
    }

    fn store(&mut self, now: Instant, runtimes: Vec<JsRuntimeInfo>) {
        self.at = Some(now);
        self.runtimes = runtimes;
    }
}

/// Runs `f` where it may take its time: the folder can be on a slow or a network drive.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    tokio::task::spawn_blocking(f).await?
}

/// Does `work` unless it is `canceled`. What it left on a blocking thread goes on by itself, with
/// files open in the folder about to be removed: `wanted` tells it to stop, and this waits until
/// it does.
async fn unless_canceled<T>(
    work: impl Future<Output = anyhow::Result<T>>,
    canceled: impl Future<Output = ()>,
    wanted: watch::Sender<bool>,
) -> anyhow::Result<T> {
    let ended = tokio::select! {
        biased;
        () = canceled => Err(Canceled.into()),
        ended = work => ended,
    };
    wanted.send_replace(false);
    wanted.closed().await;
    ended
}

async fn verify_file(file: &Path, sha256: &str) -> anyhow::Result<()> {
    let (file, sha256) = (file.to_path_buf(), sha256.to_string());
    blocking(move || verify::verify_file(&file, &sha256)).await
}

fn emit(
    progress: &ProgressFn,
    id: DepId,
    phase: DepPhase,
    received: u64,
    total: Option<u64>,
    message: Option<String>,
) {
    progress(DepProgress {
        id,
        phase,
        received,
        total,
        message: message.map(|text| without_home(&text)),
    });
}

/// What an install is for.
#[derive(Clone, Copy)]
enum Wanted<'a> {
    /// The tool, whether it is there or not.
    Tool,
    /// What is missing of the translator and of these languages, such as `en-es`.
    Languages(&'a [String]),
    /// What is missing of the tool and, with `true`, of its [`DepSpec::extra`].
    Rest(bool),
}

/// What an install got: checked, extracted and ready to go to its place.
struct Fetched {
    /// Nothing when it was there.
    program: Option<Program>,
    /// Where the folder of each language is and where it goes.
    languages: Vec<(PathBuf, PathBuf)>,
    /// The same of [`DepSpec::extra`].
    extra: Option<(PathBuf, PathBuf)>,
}

struct Program {
    release: Release,
    asset: Asset,
    /// Whether it was compared with a checksum of the publisher, or of ymd itself.
    verified: bool,
    /// Where each file is and where it goes.
    files: Vec<(PathBuf, PathBuf)>,
}

pub struct DepsManager {
    pub paths: AppPaths,
    pub channel: UpdateChannel,
    /// Base URL of the GitHub API (overridable for tests): `https://api.github.com`.
    pub api_base: String,
    /// Base URL of the Node.js downloads (overridable for tests): `https://nodejs.org/dist`.
    pub node_dist: String,
    /// The HTTPS client, or why it could not be set up: ymd still starts, and whatever needs
    /// the network says so.
    http: Result<reqwest::Client, String>,
    /// JS runtimes found last time (see [`RUNTIME_CACHE_TTL`]). A new `DepsManager` (bin dir
    /// or channel changed) starts empty; install / remove / `invalidate_tools` clear it.
    runtimes: tokio::sync::Mutex<RuntimeCache>,
    /// Whether the folder was cleaned (see [`Self::clean_first`]).
    cleaned: Arc<OnceLock<()>>,
    /// Entry used instead of the one of the catalog (see [`Self::with_spec`]).
    replaced: Option<DepSpec>,
    /// The same for the languages of the translator (see [`Self::with_languages`]).
    languages: Option<HashMap<String, Pin>>,
}

/// Makes the folder an install of `id` works in, after removing what a previous one that was
/// interrupted left behind.
fn make_work_dir(bin_dir: &Path, id: DepId, files: &[String]) -> anyhow::Result<PathBuf> {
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

/// Whether the files of a program of ymd's own are there, and ymd put them: it doesn't run one it
/// doesn't know. Any other tool can be placed by hand.
fn is_whole(bin_dir: &Path, spec: &DepSpec, manifest: &Manifest) -> bool {
    let model = |model| has_model(bin_dir, model);
    // An antivirus may take only one of them.
    let there = |file: &String| bin_dir.join(file).is_file();
    !spec.id.is_own()
        || manifest.get(spec.id).is_some_and(|entry| entry.verified)
            && spec.model.as_ref().is_none_or(model)
            && spec.files().iter().all(there)
}

/// The copy the system has. A pinned tool has none: ymd only runs the file it knows.
fn system_copy(bin_dir: &Path, spec: &DepSpec) -> Option<PathBuf> {
    if spec.id.is_own() {
        return None;
    }
    system_path(spec.exe, bin_dir)
}

/// What the disk says of a tool.
struct Found {
    spec: DepSpec,
    state: DepState,
    path: Option<PathBuf>,
    /// What the manifest says of the managed copy.
    entry: Option<manifest::Entry>,
    size: Option<u64>,
    languages: Vec<String>,
}

/// Looks for a tool in `bin_dir` and on the system. What the manifest says of it is taken out.
fn look_for(bin_dir: &Path, spec: DepSpec, manifest: &mut Manifest) -> Found {
    let managed = bin_dir.join(exe_name(spec.exe));
    let (state, path) = if managed.is_file() && is_whole(bin_dir, &spec, manifest) {
        (DepState::Installed, Some(managed))
    } else if let Some(p) = system_copy(bin_dir, &spec) {
        (DepState::System, Some(p))
    } else {
        (DepState::Missing, None)
    };
    let models = translator::models_dir(bin_dir);
    let languages = if spec.id == DepId::Translator {
        translator::installed(&models)
    } else {
        Vec::new()
    };
    let size = spec.pin().map(|archive| {
        let on_disk = |files: Vec<PathBuf>| files.iter().filter_map(|f| size_of(f)).sum();
        match (state, &spec.model) {
            (DepState::Installed, _) => {
                let extra = spec.extra.iter().map(|extra| extra.name.to_string());
                let models = languages.iter().flat_map(|pair| {
                    let folder = models.join(pair);
                    translator::files(pair)
                        .into_iter()
                        .map(move |file| folder.join(file))
                });
                let program = spec.files().into_iter().chain(extra);
                let program = program.map(|file| bin_dir.join(file));
                on_disk(program.chain(models).collect())
            }
            // A good model that is already there stays.
            (_, Some(model)) if !has_model(bin_dir, model) => archive.bytes + model.bytes,
            _ => archive.bytes,
        }
    });
    let entry = manifest.deps.remove(manifest::key(spec.id));
    Found {
        entry: entry.filter(|_| state == DepState::Installed),
        spec,
        state,
        path,
        size,
        languages,
    }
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

/// Puts what was fetched for `spec` in its place and writes it down.
fn put(bin_dir: &Path, spec: &DepSpec, fetched: Fetched) -> anyhow::Result<()> {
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
fn take_away(bin_dir: &Path, id: DepId, mut files: Vec<String>) -> anyhow::Result<()> {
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

impl DepsManager {
    pub fn new(paths: AppPaths, channel: UpdateChannel) -> Self {
        Self::with_api_base(paths, channel, GITHUB_API.to_string())
    }

    /// Test constructor pointing the GitHub API at a mock server.
    pub fn with_api_base(paths: AppPaths, channel: UpdateChannel, api_base: String) -> Self {
        Self::with_endpoints(paths, channel, api_base, nodejs::NODE_DIST.to_string())
    }

    /// Test constructor pointing both the GitHub API and nodejs.org at mock servers.
    pub fn with_endpoints(
        paths: AppPaths,
        channel: UpdateChannel,
        api_base: String,
        node_dist: String,
    ) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(concat!("ymd/", env!("CARGO_PKG_VERSION")))
            // Not even through a redirect. Tests serve plain HTTP from this computer.
            .https_only(api_base.starts_with("https://"))
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| format!("{:#}", anyhow!(e)));
        Self {
            paths,
            channel,
            api_base,
            node_dist,
            http,
            runtimes: tokio::sync::Mutex::new(RuntimeCache::default()),
            cleaned: Arc::default(),
            replaced: None,
            languages: None,
        }
    }

    /// For tests: the files of the transcriber are pinned, so no mock server can offer them.
    pub fn with_spec(mut self, spec: DepSpec) -> Self {
        self.replaced = Some(spec);
        self
    }

    /// For tests: the models of the translator, by name.
    pub fn with_languages(mut self, languages: HashMap<String, Pin>) -> Self {
        self.languages = Some(languages);
        self
    }

    fn language(&self, pair: &str) -> Option<Pin> {
        match &self.languages {
            Some(replaced) => replaced.get(pair).cloned(),
            None => translator::model(pair),
        }
    }

    fn http(&self) -> anyhow::Result<&reqwest::Client> {
        self.http
            .as_ref()
            .map_err(|e| anyhow!("could not set up HTTPS connections: {e}"))
    }

    /// Cleans the folder before anything else looks at it. Not as soon as there is a manager: ymd
    /// makes it on the main thread, and the folder can be on a slow drive.
    async fn clean_first(&self) {
        if self.cleaned.get().is_some() {
            return;
        }
        let (cleaned, channel) = (Arc::clone(&self.cleaned), self.channel);
        let bin_dir = self.paths.bin_dir.clone();
        let cleaning = blocking(move || {
            clean_once(&cleaned, &bin_dir, channel);
            Ok(())
        });
        if let Err(e) = cleaning.await {
            log::error!("cleaning the folder of the tools: {e:#}");
        }
    }

    /// [`Self::clean_first`] for what may block.
    fn clean_now(&self) {
        clean_once(&self.cleaned, &self.paths.bin_dir, self.channel);
    }

    /// Forgets the cached JS runtime detection (something on disk or in the settings changed).
    pub async fn invalidate_tools(&self) {
        *self.runtimes.lock().await = RuntimeCache::default();
    }

    /// JS runtimes, from the cache while it is fresh, else detected now (and cached).
    async fn js_runtimes(&self) -> Vec<JsRuntimeInfo> {
        let mut cache = self.runtimes.lock().await;
        if let Some(found) = cache.fresh(Instant::now(), RUNTIME_CACHE_TTL) {
            return found;
        }
        let found = jsruntime::detect(&self.paths.bin_dir).await;
        cache.store(Instant::now(), found.clone());
        found
    }

    fn spec(&self, id: DepId) -> DepSpec {
        match &self.replaced {
            Some(spec) if spec.id == id => spec.clone(),
            _ => catalog::spec(id, Platform::current(), catalog::channel_repo(self.channel)),
        }
    }

    async fn resolve_release(&self, source: &Source) -> anyhow::Result<(Release, Asset)> {
        if let Checksum::Pinned(pin) = &source.checksum {
            let asset = Asset {
                name: pin.name.to_string(),
                browser_download_url: pin.url.to_string(),
                size: pin.bytes,
                updated_at: None,
                digest: None,
            };
            let release = Release {
                tag_name: source.tag.clone().unwrap_or_default(),
                published_at: None,
                assets: Vec::new(),
            };
            return Ok((release, asset));
        }
        let release = match source.host {
            Host::GitHub => {
                github::fetch_release(
                    self.http()?,
                    &self.api_base,
                    &source.repo,
                    source.tag.as_deref(),
                )
                .await?
            }
            Host::NodeJs => nodejs::fetch_latest_lts(self.http()?, &self.node_dist, source).await?,
        };
        let asset = release.find(source)?.clone();
        Ok((release, asset))
    }

    /// Status of every dependency + JS runtime detection. Does not hit the network
    /// unless `check_latest` is true.
    pub async fn report(&self, check_latest: bool) -> anyhow::Result<DepsReport> {
        self.clean_first().await;
        let bin_dir = self.paths.bin_dir.clone();
        let specs = DepId::ALL.map(|id| self.spec(id));
        let found = blocking(move || {
            let mut manifest = Manifest::load(&bin_dir);
            Ok(specs.map(|spec| look_for(&bin_dir, spec, &mut manifest)))
        });
        let found = found.await?.map(|found| self.status(found, check_latest));
        let statuses = futures_util::future::join_all(found);
        // A report always looks again (the user asked), and refreshes the cache for `tools`.
        let detect = async {
            let found = jsruntime::detect(&self.paths.bin_dir).await;
            self.runtimes
                .lock()
                .await
                .store(Instant::now(), found.clone());
            found
        };
        let (deps, js) = tokio::join!(statuses, detect);
        Ok(DepsReport {
            bin_dir: self.paths.bin_dir.to_string_lossy().into_owned(),
            deps,
            js_runtime: js.first().cloned(),
            js_runtimes_found: js,
        })
    }

    async fn status(&self, found: Found, check_latest: bool) -> DepStatus {
        let Found {
            spec,
            state,
            path,
            entry,
            size,
            languages,
        } = found;
        let id = spec.id;
        let (version, mut error) = match &path {
            Some(p) => match version::probe(p, spec.version_args, tool_for(id)).await {
                Probe::Version(v) => (v, None),
                Probe::Failed(e) => (None, Some(e)),
            },
            None => (None, None),
        };

        let mut latest = None;
        let mut update_available = false;
        // What is pinned is known without asking anybody.
        if let (true, Some(source)) = (check_latest || spec.pin().is_some(), &spec.source) {
            match self.resolve_release(source).await {
                Ok((release, asset)) => {
                    latest = Some(release.label(source, &asset));
                    if state == DepState::System {
                        // A system copy is never touched, but an outdated one is worth
                        // replacing with a managed copy (managed wins in `tools()`).
                        // Node: any LTS yt-dlp accepts (>= 22) is fine; only an unsupported
                        // system copy is worth replacing, not every one older than the latest LTS.
                        update_available = if id == DepId::Node {
                            !jsruntime::supported(
                                crate::model::JsRuntimeName::Node,
                                version.as_deref(),
                            )
                        } else {
                            system_outdated(source, &release.tag_name, &version)
                        };
                    } else if state == DepState::Installed {
                        update_available = match &entry {
                            Some(e) => e.revision != release.revision(source, &asset),
                            // Placed by hand: compare its version with the tag when the tag
                            // is a real version (not a rolling tag like `latest`).
                            None => {
                                source.tag.is_none()
                                    && version.as_deref().is_some_and(|v| {
                                        version::normalize_tag(&release.tag_name)
                                            != version::normalize_tag(v)
                                    })
                            }
                        };
                    }
                }
                Err(e) => {
                    error.get_or_insert_with(|| format!("could not check for updates: {e:#}"));
                }
            }
        }

        DepStatus {
            id,
            level: spec.level,
            state: if is_installing(&self.paths.bin_dir, id) {
                DepState::Installing
            } else {
                state
            },
            version,
            path: path.map(|p| p.to_string_lossy().into_owned()),
            latest,
            update_available,
            verified: entry.is_some_and(|e| e.verified),
            can_install: spec.source.is_some(),
            manual_hint: spec.manual_hint.map(str::to_string),
            size,
            languages,
            error: error.map(|text| without_home(&text)),
        }
    }

    /// What there is to transcribe with. While it is being installed, replaced or removed there
    /// is nothing. May block (disk).
    pub fn transcriber(&self) -> Transcriber {
        self.clean_now();
        let spec = self.spec(DepId::Transcriber);
        let (Some(_), Some(model)) = (&spec.source, &spec.model) else {
            return Transcriber::Unavailable;
        };
        let bin_dir = &self.paths.bin_dir;
        let exe = self.paths.bin(spec.exe);
        let whole = || is_whole(bin_dir, &spec, &Manifest::load(bin_dir));
        if is_installing(bin_dir, spec.id) || !exe.is_file() || !whole() {
            return Transcriber::Missing;
        }
        let model = bin_dir.join(&*model.name);
        Transcriber::Ready(Engine { exe, model })
    }

    /// What there is to translate with. It is there while a language is being added: each one
    /// arrives whole. May block (disk).
    pub fn translator(&self) -> Translator {
        self.clean_now();
        let spec = self.spec(DepId::Translator);
        if spec.source.is_none() {
            return Translator::Unavailable;
        }
        let bin_dir = &self.paths.bin_dir;
        let exe = self.paths.bin(spec.exe);
        if !exe.is_file() || !is_whole(bin_dir, &spec, &Manifest::load(bin_dir)) {
            return Translator::Missing;
        }
        Translator::Ready(translator::Engine {
            exe,
            models: translator::models_dir(bin_dir),
        })
    }

    /// What there is to separate with. It is there while its large model is being added, which
    /// arrives whole. May block (disk).
    pub fn separator(&self) -> Separator {
        self.clean_now();
        let spec = self.spec(DepId::Separator);
        let (Some(_), Some(fast)) = (&spec.source, &spec.model) else {
            return Separator::Unavailable;
        };
        let bin_dir = &self.paths.bin_dir;
        let exe = self.paths.bin(spec.exe);
        if !exe.is_file() || !is_whole(bin_dir, &spec, &Manifest::load(bin_dir)) {
            return Separator::Missing;
        }
        let best = spec.extra.filter(|best| has_model(bin_dir, best));
        Separator::Ready(separator::Engine {
            exe,
            fast: bin_dir.join(&*fast.name),
            best: best.map(|best| bin_dir.join(&*best.name)),
        })
    }

    /// What there is to sing with. May block (disk).
    pub fn karaoke(&self) -> Karaoke {
        self.clean_now();
        let spec = self.spec(DepId::Karaoke);
        let Some(source) = &spec.source else {
            return Karaoke::Unavailable;
        };
        let bin_dir = &self.paths.bin_dir;
        let exe = self.paths.bin(spec.exe);
        let manifest = Manifest::load(bin_dir);
        let its = |entry: &manifest::Entry| Some(&entry.tag) == source.tag.as_ref();
        if !exe.is_file()
            || !is_whole(bin_dir, &spec, &manifest)
            || !manifest.get(spec.id).is_some_and(its)
        {
            return Karaoke::Missing;
        }
        Karaoke::Ready(exe)
    }

    /// Stops the install of `id` that is under way, if there is one and it isn't yet replacing
    /// files. It ends with [`Canceled`].
    pub fn cancel(&self, id: DepId) {
        install_lock(&self.paths.bin_dir, id)
            .cancel
            .notify_waiters();
    }

    /// Stops every install under way in this folder.
    pub fn cancel_all(&self) {
        DepId::ALL.into_iter().for_each(|id| self.cancel(id));
    }

    pub async fn install(&self, id: DepId, progress: ProgressFn) -> anyhow::Result<()> {
        self.install_if(id, progress, || Ok(())).await
    }

    /// Installs `id`, asking `free` right before its files are replaced: a download may have begun
    /// to use them while the new ones arrived. An error from it leaves them as they are.
    pub async fn install_if(
        &self,
        id: DepId,
        progress: ProgressFn,
        free: impl Fn() -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        self.install_with(id, Wanted::Tool, progress, free).await
    }

    /// Installs those of `pairs`, such as `en-es`, the translator doesn't have, and the translator
    /// itself if it isn't there.
    pub async fn install_languages(
        &self,
        pairs: &[String],
        progress: ProgressFn,
    ) -> anyhow::Result<()> {
        let wanted = Wanted::Languages(pairs);
        self.install_with(DepId::Translator, wanted, progress, || Ok(()))
            .await
    }

    /// Installs the separator if it isn't there and, for the `best` quality, its large model.
    pub async fn install_separator(&self, best: bool, progress: ProgressFn) -> anyhow::Result<()> {
        self.install_with(DepId::Separator, Wanted::Rest(best), progress, || Ok(()))
            .await
    }

    async fn install_with(
        &self,
        id: DepId,
        wanted: Wanted<'_>,
        progress: ProgressFn,
        free: impl Fn() -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        use tracing::Instrument;
        let dep = crate::diagnostics::wire_name(&id);
        let span = tracing::info_span!("dep_update", dep = %dep);
        let started = std::time::Instant::now();
        let result = async {
            let slot = install_lock(&self.paths.bin_dir, id);
            // From here on a cancel counts, even while it waits for its turn.
            let canceled = slot.cancel.notified();
            self.clean_first().await;
            let _guard = slot.turn.lock().await;
            let result = self
                .install_locked(id, wanted, &progress, canceled, free)
                .await;
            self.invalidate_tools().await;
            result
        }
        .instrument(span.clone())
        .await;
        let _entered = span.enter();
        let duration_ms = crate::diagnostics::elapsed_ms(started);
        let canceled = result.as_ref().is_err_and(|e| e.is::<Canceled>());
        match &result {
            _ if canceled => tracing::info!(
                dep = %dep,
                duration_ms,
                outcome = "canceled",
                "{}",
                crate::diagnostics::MSG_DEP
            ),
            Ok(()) => tracing::info!(
                dep = %dep,
                duration_ms,
                outcome = "ok",
                "{}",
                crate::diagnostics::MSG_DEP
            ),
            Err(e) => tracing::warn!(
                dep = %dep,
                duration_ms,
                outcome = "error",
                detail = %format!("{e:#}"),
                "{}",
                crate::diagnostics::MSG_DEP
            ),
        }
        match &result {
            _ if canceled => emit(&progress, id, DepPhase::Canceled, 0, None, None),
            Ok(()) => emit(&progress, id, DepPhase::Done, 0, None, None),
            Err(e) => emit(
                &progress,
                id,
                DepPhase::Error,
                0,
                None,
                Some(format!("{e:#}")),
            ),
        }
        result
    }

    async fn install_locked(
        &self,
        id: DepId,
        wanted: Wanted<'_>,
        progress: &ProgressFn,
        canceled: impl Future<Output = ()>,
        free: impl Fn() -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        let spec = self.spec(id);
        let Some(source) = &spec.source else {
            let hint = spec
                .manual_hint
                .map(|h| format!("; install it with `{h}`"))
                .unwrap_or_default();
            bail!(
                "{} cannot be installed by ymd on this platform{hint}",
                spec.exe
            );
        };
        let bin_dir = self.paths.bin_dir.clone();
        let files = spec.files();
        let work = blocking(move || make_work_dir(&bin_dir, id, &files)).await?;
        // Up to here nothing in the folder has changed, so it can be left at any point.
        let (still_wanted, asked) = watch::channel(true);
        let fetching = self.fetch_all(&spec, source, wanted, &work, progress, asked);
        let fetched = unless_canceled(fetching, canceled, still_wanted).await;
        let fetched = fetched.and_then(|fetched| free().map(|()| fetched));
        let bin_dir = self.paths.bin_dir.clone();
        blocking(move || {
            let result = fetched.and_then(|fetched| put(&bin_dir, &spec, fetched));
            let _ = std::fs::remove_dir_all(&work);
            result
        })
        .await
    }

    /// Downloads into `work` what is `wanted` of `spec`.
    async fn fetch_all(
        &self,
        spec: &DepSpec,
        source: &Source,
        wanted: Wanted<'_>,
        work: &Path,
        progress: &ProgressFn,
        asked: watch::Receiver<bool>,
    ) -> anyhow::Result<Fetched> {
        let there = !matches!(wanted, Wanted::Tool) && {
            let (bin_dir, exe) = (self.paths.bin_dir.clone(), self.paths.bin(spec.exe));
            let spec = spec.clone();
            blocking(move || {
                Ok(exe.is_file() && is_whole(&bin_dir, &spec, &Manifest::load(&bin_dir)))
            })
            .await?
        };
        let program = if there {
            None
        } else {
            Some(self.fetch(spec, source, work, progress, &asked).await?)
        };
        let mut languages = Vec::new();
        if let Wanted::Languages(pairs) = wanted {
            let models = translator::models_dir(&self.paths.bin_dir);
            let folder = models.clone();
            let have = blocking(move || Ok(translator::installed(&folder))).await?;
            for pair in pairs.iter().filter(|pair| !have.contains(pair)) {
                let fetching = self.fetch_language(spec.id, pair, work, progress, &asked);
                let folder = fetching.await?;
                languages.push((folder, models.join(pair)));
            }
        }
        let extra = match (wanted, &spec.extra) {
            (Wanted::Rest(true), Some(extra)) => {
                self.fetch_model(spec.id, extra, work, progress).await?
            }
            _ => None,
        };
        Ok(Fetched {
            program,
            languages,
            extra,
        })
    }

    /// Downloads a model of the translator and takes it out of its archive, into a folder.
    async fn fetch_language(
        &self,
        id: DepId,
        pair: &str,
        work: &Path,
        progress: &ProgressFn,
        asked: &watch::Receiver<bool>,
    ) -> anyhow::Result<PathBuf> {
        let pin = self.language(pair);
        let pin = pin.ok_or_else(|| anyhow!("there is no model for {pair}"))?;
        let archive = work.join(format!("{}.part", pin.name));
        let size = Size::Exactly(pin.bytes);
        self.download(id, &pin.url, &archive, size, Some(&pin.sha256), progress)
            .await
            .with_context(|| format!("could not get {}", pin.name))?;
        emit(progress, id, DepPhase::Extracting, 0, None, None);
        let (folder, files) = (work.join(pair), translator::files(pair));
        let asked = asked.clone();
        blocking(move || {
            let still_wanted = || *asked.borrow();
            archive::extract(&archive, ArchiveKind::TarGz, &files, &folder, &still_wanted)?;
            Ok(folder)
        })
        .await
        .with_context(|| format!("could not extract {}", pin.name))
    }

    /// Downloads everything `spec` needs into `work`, checks it and takes it out of its archive.
    async fn fetch(
        &self,
        spec: &DepSpec,
        source: &Source,
        work: &Path,
        progress: &ProgressFn,
        asked: &watch::Receiver<bool>,
    ) -> anyhow::Result<Program> {
        let id = spec.id;
        emit(progress, id, DepPhase::Resolving, 0, None, None);
        let (release, asset) = self.resolve_release(source).await?;
        let (expected, verified) = self.expected_digest(&release, &asset, source).await?;
        let size = match &source.checksum {
            Checksum::Pinned(pin) => Size::Exactly(pin.bytes),
            _ => Size::About(asset.size),
        };
        let download = work.join(format!("{}.part", asset.name));
        let url = &asset.browser_download_url;
        self.download(id, url, &download, size, expected.as_deref(), progress)
            .await
            .with_context(|| format!("could not get {}", asset.name))?;

        let kind = source.archive;
        if kind != ArchiveKind::Raw {
            emit(progress, id, DepPhase::Extracting, 0, None, None);
        }
        let wanted: Vec<String> = source.binaries.iter().map(|b| exe_name(b)).collect();
        let dest = work.join("extract");
        let asked = asked.clone();
        let staged = blocking(move || {
            let still_wanted = || *asked.borrow();
            let staged = match kind {
                ArchiveKind::Raw => vec![download],
                kind => archive::extract(&download, kind, &wanted, &dest, &still_wanted)?,
            };
            for file in &staged {
                prepare_executable(file)?;
            }
            Ok(staged)
        })
        .await
        .with_context(|| format!("could not extract {}", asset.name))?;
        let finals = source.binaries.iter().map(|b| self.paths.bin(b));
        let mut files: Vec<(PathBuf, PathBuf)> = staged.into_iter().zip(finals).collect();
        if let Some(model) = &spec.model {
            files.extend(self.fetch_model(id, model, work, progress).await?);
        }
        Ok(Program {
            release,
            asset,
            verified,
            files,
        })
    }

    /// Downloads the model of a tool, unless the one in its place is still good: a new version
    /// of the program can go with the same model.
    async fn fetch_model(
        &self,
        id: DepId,
        model: &Pin,
        work: &Path,
        progress: &ProgressFn,
    ) -> anyhow::Result<Option<(PathBuf, PathBuf)>> {
        let place = self.paths.bin_dir.join(&*model.name);
        let there = {
            let (bin_dir, model) = (self.paths.bin_dir.clone(), model.clone());
            blocking(move || Ok(has_model(&bin_dir, &model))).await?
        };
        if there {
            emit(progress, id, DepPhase::Verifying, 0, None, None);
            if verify_file(&place, &model.sha256).await.is_ok() {
                return Ok(None);
            }
        }
        let part = work.join(format!("{}.part", model.name));
        let size = Size::Exactly(model.bytes);
        self.download(id, &model.url, &part, size, Some(&model.sha256), progress)
            .await
            .with_context(|| format!("could not get {}", model.name))?;
        Ok(Some((part, place)))
    }

    /// Expected SHA-256 and whether it comes from a checksum the publisher released.
    /// Without one, GitHub's upload digest (when present) still guards transport integrity.
    async fn expected_digest(
        &self,
        release: &Release,
        asset: &Asset,
        source: &Source,
    ) -> anyhow::Result<(Option<String>, bool)> {
        let sums_asset = match &source.checksum {
            Checksum::SumsFile { asset } => asset,
            Checksum::Pinned(pin) => return Ok((Some(pin.sha256.to_string()), true)),
            Checksum::None => return Ok((asset.sha256().map(str::to_string), false)),
        };
        let sums = release.asset(sums_asset)?;
        let text = github::fetch_text(self.http()?, &sums.browser_download_url).await?;
        let hex = verify::parse_sums_file(&text, &asset.name);
        let hex = hex.ok_or_else(|| anyhow!("{} has no checksum for {}", sums.name, asset.name))?;
        Ok((Some(hex), true))
    }

    /// Downloads a file and compares it with its checksum, when there is one.
    async fn download(
        &self,
        id: DepId,
        url: &str,
        dest: &Path,
        size: Size,
        sha256: Option<&str>,
        progress: &ProgressFn,
    ) -> anyhow::Result<()> {
        let report = |received, total| {
            emit(progress, id, DepPhase::Downloading, received, total, None);
        };
        download::to_file(self.http()?, url, dest, size, report).await?;
        if let Some(sha256) = sha256 {
            emit(progress, id, DepPhase::Verifying, 0, None, None);
            verify_file(dest, sha256)
                .await
                .context("failed verification")?;
        }
        Ok(())
    }

    pub async fn remove(&self, id: DepId) -> anyhow::Result<()> {
        self.remove_if(id, || Ok(())).await
    }

    /// Removes `id`, asking `free` right before: something may have begun to use its files while an
    /// install of it ended. An error from it leaves them as they are.
    pub async fn remove_if(
        &self,
        id: DepId,
        free: impl Fn() -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        self.clean_first().await;
        let slot = install_lock(&self.paths.bin_dir, id);
        let _guard = slot.turn.lock().await;
        free()?;
        let (bin_dir, spec) = (self.paths.bin_dir.clone(), self.spec(id));
        let mut files = spec.files();
        files.extend(spec.extra.map(|extra| extra.name.into_owned()));
        let removed = blocking(move || take_away(&bin_dir, id, files)).await;
        // Even when it failed halfway: some of them may be gone.
        self.invalidate_tools().await;
        removed
    }

    /// Paths handed to yt-dlp. Managed copies win over system ones.
    /// The JS runtime comes from a short-lived cache (see [`RUNTIME_CACHE_TTL`]).
    pub async fn tools(&self) -> Tools {
        self.clean_first().await;
        let paths = self.paths.clone();
        let find = blocking(move || Ok(find_tools(&paths)));
        let (js, found) = tokio::join!(self.js_runtimes(), find);
        let tools = found.unwrap_or_else(|e| {
            log::error!("looking for the tools: {e:#}");
            Tools::default()
        });
        Tools {
            js_runtime: js.into_iter().next(),
            ..tools
        }
    }
}

#[cfg(test)]
mod tests;
