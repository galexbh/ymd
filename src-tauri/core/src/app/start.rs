//! Opening ymd: what it remembers, what a crash left behind, and what it does by itself while it
//! is open.

use super::shell::Shell;
use super::{App, Core};
use crate::auth::cookies;
use crate::auth::keychain::SecretStore;
use crate::auth::vault::Vault;
use crate::diagnostics::retention;
use crate::history::{History, PENDING_MAX_AGE_DAYS};
use crate::karaoke::library;
use crate::karaoke::{characters, venues};
use crate::model::JobId;
use crate::paths::AppPaths;
use crate::tmp::{discard_tmp, sweep_orphan_tmp};
use crate::{settings, timers};
use anyhow::Context;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where the system says that things go.
pub struct Folders {
    pub data: PathBuf,
    pub config: PathBuf,
    /// For the downloads, until the settings say another thing.
    pub videos: PathBuf,
    pub music: PathBuf,
}

impl App {
    /// Reads what ymd remembers and cleans up after a session that did not end well. Nothing
    /// starts by itself. May block (disk, SQLite).
    pub fn open(
        folders: Folders,
        shell: Arc<dyn Shell>,
        keychain: Arc<dyn SecretStore>,
        vault: Arc<dyn Vault>,
    ) -> anyhow::Result<Arc<Self>> {
        let defaults = settings::defaults(&folders.videos, &folders.music);
        let settings = settings::load(&folders.config.join(AppPaths::SETTINGS), defaults);
        let bin_dir = settings.bin_dir.as_deref();
        let paths = AppPaths::new(folders.data, folders.config, bin_dir);
        // It can be on a drive that isn't there now. The tools show as missing then, and another
        // folder can be chosen. A network drive takes seconds to say so, and nothing here needs it.
        let tools = paths.bin_dir.clone();
        std::thread::spawn(move || {
            if let Err(e) = std::fs::create_dir_all(&tools) {
                log::warn!("tools: cannot use the folder {}: {e}", tools.display());
            }
        });
        for dir in [
            &paths.data_dir,
            &paths.config_dir,
            &paths.tmp_dir(),
            &paths.auth_dir(),
        ] {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        // Plain cookie copies outlive their job only after a crash; none may stay on disk.
        let swept = cookies::sweep_stale_copies(&paths.tmp_dir());
        if swept > 0 {
            log::info!("removed {swept} left-over cookie copies");
        }
        // Temp files of an interrupted cookie sync (a native host killed mid-write).
        let swept = cookies::sweep_auth_temps(&paths);
        if swept > 0 {
            log::info!("removed {swept} left-over cookie temp files");
        }
        let history = Arc::new(History::open_or_begin_again(&paths.history_db())?);
        forget_old_downloads(&history, &paths.tmp_dir());
        // The songs that left the catalog while something had them open.
        let swept = library::sweep(&paths.songs_dir(), &history, HashSet::new);
        if swept > 0 {
            log::info!("removed {swept} left-over songs of karaoke");
        }
        let swept = characters::shelf::Shelf::new(paths.characters_dir()).sweep();
        if swept > 0 {
            log::info!("removed {swept} left-over files of characters");
        }
        let swept = venues::shelf::Shelf::new(paths.venues_dir()).sweep();
        if swept > 0 {
            log::info!("removed {swept} left-over files of stages");
        }
        Ok(Self::new(Core::new(
            shell, paths, settings, history, keychain, vault,
        )))
    }

    /// What ymd does by itself while it is open. It has to be called in tokio's runtime.
    pub fn keep_up(self: &Arc<Self>) {
        // Log retention: daily, by the wall clock (startup already pruned).
        let logs_dir = self.core.paths().logs_dir();
        timers::spawn_periodic(timers::DAY, timers::DAILY_TICK, false, move || {
            let logs_dir = logs_dir.clone();
            async move {
                let prune = move || retention::prune(&logs_dir);
                if let Ok(removed) = tokio::task::spawn_blocking(prune).await {
                    tracing::info!(removed, "old log files pruned");
                }
            }
        });

        // yt-dlp auto-update: on startup, then once a day by the wall clock.
        let me = Arc::clone(self);
        timers::spawn_periodic(timers::DAY, timers::DAILY_TICK, true, move || {
            let me = Arc::clone(&me);
            async move { me.auto_update().await }
        });

        // What was asked for in the chat of Telegram while ymd was closed.
        let me = Arc::clone(self);
        tokio::spawn(async move { me.telegram.wake().await });

        // Temporary files (job dirs a Windows handle kept, crash leftovers, cookie copies): a tray
        // session can last for weeks, so they are swept every 30 minutes too.
        let me = Arc::clone(self);
        timers::spawn_periodic(timers::SWEEP_PERIOD, timers::SWEEP_TICK, false, move || {
            let me = Arc::clone(&me);
            async move {
                let result = tokio::task::spawn_blocking(move || me.sweep_temporaries()).await;
                if let Ok((dirs, copies)) = result {
                    if dirs + copies > 0 {
                        log::info!(
                            "periodic sweep: removed {dirs} job folders, {copies} cookie copies"
                        );
                    }
                }
            }
        });
    }

    /// One periodic clean-up of `tmp/`: dirs of no active or resumable job and no transcript,
    /// separation, song, character, stage or file for Telegram under way, and cookie copies no
    /// probe, cookie test or running job can still be using. Returns how many of each went. The songs
    /// of Karaoke that are no longer in the catalog go too, and half a character or a stage. May
    /// block.
    pub fn sweep_temporaries(&self) -> (usize, usize) {
        self.karaoke.sweep();
        self.characters.sweep();
        self.venues.sweep();
        let tmp = self.core.paths().tmp_dir();
        let dirs = self
            .jobs
            .sweep_tmp(|| match self.core.history.pending_list() {
                Ok(rows) => rows
                    .into_iter()
                    .map(|p| p.id)
                    .chain(self.transcripts.ids())
                    .chain(self.separations.ids())
                    .chain(self.karaoke.ids())
                    .chain(self.characters.ids())
                    .chain(self.venues.ids())
                    .chain(self.included.ids())
                    .chain(self.telegram.ids())
                    .collect(),
                // Unknown rows: keep every job dir this time.
                Err(_) => std::fs::read_dir(&tmp)
                    .map(|it| {
                        it.flatten()
                            .filter_map(|e| JobId::try_parse(&e.file_name().to_string_lossy()).ok())
                            .collect()
                    })
                    .unwrap_or_default(),
            });
        let copies = cookies::sweep_stale_copies_while_running(
            &tmp,
            cookies::STALE_COPY_AGE,
            &self.jobs.active_ids(),
        );
        (dirs, copies)
    }
}

/// Deletes what is left of the downloads that can't be resumed any more.
fn forget_old_downloads(history: &History, tmp: &Path) {
    // Downloads nobody resumed for weeks: forget the row and delete the partial files.
    let cutoff = chrono::Utc::now() - chrono::Duration::days(PENDING_MAX_AGE_DAYS);
    match history.pending_expire(cutoff) {
        Ok(expired) => {
            for id in &expired {
                discard_tmp(tmp, id);
            }
            if !expired.is_empty() {
                log::info!(
                    "forgot {} unfinished downloads older than {PENDING_MAX_AGE_DAYS} days",
                    expired.len()
                );
            }
        }
        Err(e) => log::warn!("pending jobs: cannot expire old ones: {e:#}"),
    }
    // Job dirs survive only for downloads that can still be resumed (nothing auto-starts:
    // the Cola screen offers them). Any other `tmp/<uuid>` is left over from a crash.
    match history.pending_list() {
        Ok(rows) => {
            let keep = rows.into_iter().map(|p| p.id).collect();
            let orphans = sweep_orphan_tmp(tmp, || keep);
            if orphans > 0 {
                log::info!("removed {orphans} left-over job folders");
            }
        }
        // Any of them could be one that can still be resumed.
        Err(e) => log::warn!("pending jobs: cannot read them, nothing is cleaned up: {e:#}"),
    }
}
