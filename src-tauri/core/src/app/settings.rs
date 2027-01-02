//! Saving the settings and applying what they change.

use super::{blocking, App};
use crate::deps::former;
use crate::deps::manager::DepsManager;
use crate::model::{CmdResult, CommandError, Settings};
use crate::paths::AppPaths;
use std::path::PathBuf;
use std::sync::Arc;

/// The settings as they were stored.
pub struct Saved {
    pub settings: Arc<Settings>,
    /// The tray's menu has to be written again.
    pub language_changed: bool,
}

impl App {
    /// Saves sanitized settings and applies side effects (concurrency, bin dir, channel).
    pub async fn save_settings(&self, settings: Settings) -> CmdResult<Saved> {
        // One save at a time and in order: the file and the settings in memory must not end up
        // coming from different calls.
        let _saving = self.core.saving_settings.lock().await;
        let old = self.core.settings();
        let new = crate::settings::keep_backend_fields(&old, crate::settings::sanitize(settings));
        let new = Arc::new(new);
        let paths = self.core.paths();
        {
            let (file, new) = (paths.settings_file(), Arc::clone(&new));
            blocking(move || crate::settings::save(&file, &new)).await?;
        }
        self.core.set_settings(Arc::clone(&new));

        if new.concurrency != old.concurrency {
            self.jobs.set_concurrency(new.concurrency);
        }
        if new.bin_dir != old.bin_dir || new.ytdlp_channel != old.ytdlp_channel {
            let left = paths.bin_dir.clone();
            let paths = AppPaths::new(
                paths.data_dir.clone(),
                paths.config_dir.clone(),
                new.bin_dir.as_deref(),
            );
            // Getting HTTPS ready may read the certificates of the system.
            let (at, channel) = (paths.clone(), new.ytdlp_channel);
            let deps = blocking(move || anyhow::Ok(DepsManager::new(at, channel))).await?;
            let before = std::mem::replace(&mut *self.core.deps.write().await, Arc::new(deps));
            if new.bin_dir != old.bin_dir {
                // Nobody could stop it any more, and it would end up where ymd no longer looks.
                before.cancel_all();
                remember_folder(left, paths.clone()).await;
            }
            self.core.set_paths(Arc::new(paths));
        } else {
            // Saving settings is also the user's way to make ymd look at the tools again.
            let deps = self.core.deps.read().await.clone();
            deps.invalidate_tools().await;
        }
        Ok(Saved {
            language_changed: new.language != old.language,
            settings: new,
        })
    }

    /// Writes down that the notice about the tray was shown. Not from the window's thread, which
    /// would wait for the disk, nor while the settings are being saved, or one of the two changes
    /// would be lost.
    pub async fn remember_tray_notice(&self) {
        let _saving = self.core.saving_settings.lock().await;
        let settings = self.core.update_settings(|s| s.tray_hint_shown = true);
        let file = self.core.paths().settings_file();
        if let Err(e) = blocking(move || crate::settings::save(&file, &settings)).await {
            log::warn!("tray: cannot save the notice flag: {}", e.detail);
        }
    }
}

/// What ymd downloaded to the folder it stops using stays there: it has to be found if ymd is
/// removed.
async fn remember_folder(left: PathBuf, now: AppPaths) {
    let note = move || former::note(&now.config_dir, &left, &now.bin_dir);
    if let Err(e) = blocking(move || note().map_err(CommandError::unknown)).await {
        log::warn!("tools: cannot write down the former folder: {}", e.detail);
    }
}
