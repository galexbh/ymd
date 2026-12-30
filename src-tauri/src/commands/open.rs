use super::{blocking, State};
use anyhow::Context;
use std::sync::Arc;
use ymd_core::app::catalog::Shown;
use ymd_core::model::{CmdResult, CommandError, OpenTarget};
use ymd_core::open_url;
use ymd_core::process::appimage;

/// Opens a finished download or one of ymd's folders with the system's default app.
#[tauri::command]
pub async fn open_item(state: State<'_>, target: OpenTarget) -> CmdResult<()> {
    let state = Arc::clone(&state);
    blocking(move || match state.shown(&target)? {
        Shown::Opened(path) if appimage::is_own() => {
            appimage::open_path(path).map_err(CommandError::unknown)
        }
        Shown::Opened(path) => {
            tauri_plugin_opener::open_path(path, None::<&str>).map_err(CommandError::unknown)
        }
        Shown::InItsFolder(path) => {
            tauri_plugin_opener::reveal_item_in_dir(path).map_err(CommandError::unknown)
        }
    })
    .await
}

/// Opens a web page in the default browser. Anything else is refused: a link can name a file or
/// another program.
#[tauri::command]
pub async fn open_link(url: String) -> CmdResult<()> {
    blocking(move || open_page(&url)).await
}

/// The same, for what ymd opens by itself. May block.
pub fn open_page(url: &str) -> anyhow::Result<()> {
    let page = open_url::web_page(url).context("only a web page can be opened")?;
    if appimage::is_own() {
        Ok(appimage::open_page(&page)?)
    } else {
        Ok(tauri_plugin_opener::open_url(page, None::<&str>)?)
    }
}
