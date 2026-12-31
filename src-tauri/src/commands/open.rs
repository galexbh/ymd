use super::{blocking, State};
use crate::shell;
use std::sync::Arc;
use ymd_core::app::catalog::Shown;
use ymd_core::model::{CmdResult, OpenTarget};

/// Opens a finished download or one of ymd's folders with the system's default app.
#[tauri::command]
pub async fn open_item(state: State<'_>, target: OpenTarget) -> CmdResult<()> {
    let state = Arc::clone(&state);
    blocking(move || match state.shown(&target)? {
        Shown::Opened(path) => shell::open_path(path),
        Shown::InItsFolder(path) => shell::show_file(path),
    })
    .await
}

/// Opens a web page in the default browser.
#[tauri::command]
pub async fn open_link(url: String) -> CmdResult<()> {
    blocking(move || shell::open_page(&url)).await
}
