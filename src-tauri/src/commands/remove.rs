//! «Quitar ymd». Neither takes anything from the window: what goes is known here.

use super::State;
use crate::remove;
use tauri::AppHandle;
use ymd_core::model::{CmdResult, RemovalPreview};

/// What goes and what stays. Nothing is touched.
#[tauri::command]
pub async fn removal_preview(app: AppHandle, state: State<'_>) -> CmdResult<RemovalPreview> {
    let (places, uninstaller) = remove::of_window(&app)?;
    state.removal_preview(places, uninstaller).await
}

/// Starts who removes everything, which waits for ymd, and closes ymd.
#[tauri::command]
pub async fn remove_everything(app: AppHandle) -> CmdResult<()> {
    remove::hand_over(&app)?;
    // As «Salir» in the tray: the downloads stop, and the room closes.
    app.exit(0);
    Ok(())
}
