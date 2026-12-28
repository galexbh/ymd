use super::State;
use std::sync::Arc;
use tauri::AppHandle;
use ymd_core::model::{CmdResult, Settings};

#[tauri::command]
pub async fn settings_get(state: State<'_>) -> CmdResult<Arc<Settings>> {
    Ok(state.core.settings())
}

/// Saves the settings and applies what they change. Returns what was actually stored.
#[tauri::command]
pub async fn settings_set(
    app: AppHandle,
    state: State<'_>,
    settings: Settings,
) -> CmdResult<Arc<Settings>> {
    let saved = state.save_settings(settings).await?;
    if saved.language_changed {
        // The language of now, not of this save: another one may have ended after it.
        crate::tray::relabel(&app, state.core.settings().language);
    }
    Ok(saved.settings)
}

/// The link sent from the browser («Descargar con ymd»), handed over once.
#[tauri::command]
pub fn take_pending_url(
    pending: tauri::State<'_, ymd_core::open_url::PendingUrl>,
) -> Option<String> {
    pending.take()
}
