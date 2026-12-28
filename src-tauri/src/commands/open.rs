use super::{blocking, State};
use crate::app::catalog::Shown;
use crate::model::{CmdResult, CommandError, OpenTarget};
use std::sync::Arc;

/// Opens a finished download or one of ymd's folders with the system's default app.
#[tauri::command]
pub async fn open_item(state: State<'_>, target: OpenTarget) -> CmdResult<()> {
    let state = Arc::clone(&state);
    blocking(move || {
        let done = match state.shown(&target)? {
            Shown::Opened(path) => tauri_plugin_opener::open_path(path, None::<&str>),
            Shown::InItsFolder(path) => tauri_plugin_opener::reveal_item_in_dir(path),
        };
        done.map_err(CommandError::unknown)
    })
    .await
}
