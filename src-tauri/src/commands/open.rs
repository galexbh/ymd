use super::{blocking, State};
use std::sync::Arc;
use ymd_core::model::{CmdResult, CommandError, OpenTarget};

/// Opens a finished download or one of ymd's folders with the system's default app.
#[tauri::command]
pub async fn open_item(state: State<'_>, target: OpenTarget) -> CmdResult<()> {
    let state = Arc::clone(&state);
    blocking(move || {
        let path = state
            .path_of(&target)?
            .ok_or_else(|| CommandError::unknown("there is nothing to open for this item"))?;
        if matches!(target, OpenTarget::Separation { folder: true, .. }) {
            return tauri_plugin_opener::reveal_item_in_dir(path).map_err(CommandError::unknown);
        }
        tauri_plugin_opener::open_path(path, None::<&str>).map_err(CommandError::unknown)
    })
    .await
}
