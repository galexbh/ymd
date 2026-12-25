use super::State;
use crate::deps::manager::DepsManager;
use crate::model::{CmdResult, Settings};
use crate::paths::AppPaths;
use std::sync::Arc;

#[tauri::command]
pub async fn settings_get(state: State<'_>) -> CmdResult<Arc<Settings>> {
    Ok(state.settings())
}

/// Saves sanitized settings and applies side effects (concurrency, bin dir, channel).
/// Returns what was actually stored.
#[tauri::command]
pub async fn settings_set(state: State<'_>, settings: Settings) -> CmdResult<Arc<Settings>> {
    let old = state.settings();
    let new = crate::settings::keep_backend_fields(&old, crate::settings::sanitize(settings));
    let new = Arc::new(new);
    let paths = state.paths();
    crate::settings::save(&paths.settings_file(), &new)?;
    state.set_settings(new.clone());

    if new.concurrency != old.concurrency {
        state.jobs.set_concurrency(new.concurrency).await;
    }
    if new.bin_dir != old.bin_dir || new.ytdlp_channel != old.ytdlp_channel {
        let paths = AppPaths::new(
            paths.data_dir.clone(),
            paths.config_dir.clone(),
            new.bin_dir.as_deref(),
        );
        *state.deps.write().await = Arc::new(DepsManager::new(paths.clone(), new.ytdlp_channel));
        state.set_paths(Arc::new(paths));
    } else {
        // Saving settings is also the user's way to make ymd look at the tools again.
        state.deps.read().await.invalidate_tools().await;
    }
    if new.language != old.language {
        crate::tray::relabel(&state.app, new.language);
    }
    Ok(new)
}

/// The link sent from the browser («Descargar con ymd»), handed over once.
#[tauri::command]
pub fn take_pending_url(pending: tauri::State<'_, crate::open_url::PendingUrl>) -> Option<String> {
    pending.take()
}
