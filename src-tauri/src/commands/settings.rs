use super::{blocking, State};
use crate::deps::manager::DepsManager;
use crate::model::{CmdResult, Settings};
use crate::paths::AppPaths;
use std::sync::Arc;

#[tauri::command]
pub async fn settings_get(state: State<'_>) -> CmdResult<Arc<Settings>> {
    Ok(state.core.settings())
}

/// Saves sanitized settings and applies side effects (concurrency, bin dir, channel).
/// Returns what was actually stored.
#[tauri::command]
pub async fn settings_set(state: State<'_>, settings: Settings) -> CmdResult<Arc<Settings>> {
    // One save at a time and in order: the file and the settings in memory must not end up
    // coming from different calls.
    let _saving = state.core.saving_settings.lock().await;
    let old = state.core.settings();
    let new = crate::settings::keep_backend_fields(&old, crate::settings::sanitize(settings));
    let new = Arc::new(new);
    let paths = state.core.paths();
    {
        let (file, new) = (paths.settings_file(), Arc::clone(&new));
        blocking(move || crate::settings::save(&file, &new)).await?;
    }
    state.core.set_settings(new.clone());

    if new.concurrency != old.concurrency {
        state.jobs.set_concurrency(new.concurrency);
    }
    if new.bin_dir != old.bin_dir || new.ytdlp_channel != old.ytdlp_channel {
        let paths = AppPaths::new(
            paths.data_dir.clone(),
            paths.config_dir.clone(),
            new.bin_dir.as_deref(),
        );
        // Cleans the folder up first, so off the async threads as well.
        let (at, channel) = (paths.clone(), new.ytdlp_channel);
        let deps = blocking(move || anyhow::Ok(DepsManager::new(at, channel))).await?;
        let before = std::mem::replace(&mut *state.core.deps.write().await, Arc::new(deps));
        if new.bin_dir != old.bin_dir {
            // Nobody could stop it any more, and it would end up where ymd no longer looks.
            before.cancel_all();
        }
        state.core.set_paths(Arc::new(paths));
    } else {
        // Saving settings is also the user's way to make ymd look at the tools again.
        let deps = state.core.deps.read().await.clone();
        deps.invalidate_tools().await;
    }
    if new.language != old.language {
        crate::tray::relabel(&state.core.app, new.language);
    }
    Ok(new)
}

/// The link sent from the browser («Descargar con ymd»), handed over once.
#[tauri::command]
pub fn take_pending_url(pending: tauri::State<'_, crate::open_url::PendingUrl>) -> Option<String> {
    pending.take()
}
