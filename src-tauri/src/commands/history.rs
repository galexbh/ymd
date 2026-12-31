use super::{blocking, State};
use std::path::PathBuf;
use tauri::WebviewWindow;
use tauri_plugin_dialog::DialogExt;
use ymd_core::addon::media::EXTENSIONS;
use ymd_core::history::albums::AlbumName;
use ymd_core::model::{
    Album, AlbumItemsChange, CmdResult, CommandError, FilesAdded, HistoryPage, HistoryQuery,
    ItemAlbums, MediaRef, OwnedItem,
};

#[tauri::command]
pub async fn history_query(state: State<'_>, query: HistoryQuery) -> CmdResult<HistoryPage> {
    let h = state.core.history.clone();
    blocking(move || h.query(&query)).await
}

#[tauri::command]
pub async fn history_delete(state: State<'_>, id: i64) -> CmdResult<()> {
    state.forget(move |h| h.delete(id)).await
}

#[tauri::command]
pub async fn history_clear(state: State<'_>) -> CmdResult<()> {
    state.forget(|h| h.clear()).await
}

/// How many downloads `history_clear_missing` would remove from the whole catalog.
#[tauri::command]
pub async fn history_missing(state: State<'_>) -> CmdResult<u64> {
    let h = state.core.history.clone();
    blocking(move || h.missing()).await
}

#[tauri::command]
pub async fn history_clear_missing(state: State<'_>) -> CmdResult<()> {
    state.forget(|h| h.clear_missing()).await
}

/// Which of these videos are already in the catalog with their file still there.
#[tauri::command]
pub async fn history_owned(state: State<'_>, videos: Vec<MediaRef>) -> CmdResult<Vec<OwnedItem>> {
    let h = state.core.history.clone();
    blocking(move || h.owned(&videos)).await
}

#[tauri::command]
pub async fn albums_list(state: State<'_>) -> CmdResult<Vec<Album>> {
    let h = state.core.history.clone();
    blocking(move || h.albums()).await
}

#[tauri::command]
pub async fn album_create(state: State<'_>, name: String) -> CmdResult<Album> {
    let h = state.core.history.clone();
    blocking(move || h.create_album(&AlbumName::new(&name)?)).await
}

#[tauri::command]
pub async fn album_rename(state: State<'_>, id: i64, name: String) -> CmdResult<()> {
    let h = state.core.history.clone();
    blocking(move || h.rename_album(id, &AlbumName::new(&name)?)).await
}

/// Its entries stay in the catalog, and no file is touched.
#[tauri::command]
pub async fn album_delete(state: State<'_>, id: i64) -> CmdResult<()> {
    let h = state.core.history.clone();
    blocking(move || h.delete_album(id)).await
}

#[tauri::command]
pub async fn album_items_change(state: State<'_>, change: AlbumItemsChange) -> CmdResult<()> {
    let h = state.core.history.clone();
    blocking(move || h.change_album_items(&change)).await
}

/// The albums of the entries that are selected in the window. One that is gone is not in the answer.
#[tauri::command]
pub async fn albums_of(state: State<'_>, item_ids: Vec<i64>) -> CmdResult<Vec<ItemAlbums>> {
    let h = state.core.history.clone();
    blocking(move || h.albums_of(&item_ids)).await
}

/// «Agregar archivos»: asks for sounds and videos of the person, and adds them to the catalog and to
/// the open album. `None` when the dialog is cancelled. The window never says which ones.
#[tauri::command]
pub async fn files_add(
    window: WebviewWindow,
    state: State<'_>,
    album: Option<i64>,
) -> CmdResult<Option<FilesAdded>> {
    let english = state.core.english();
    state.add_picked(ask_files(&window, english), album).await
}

/// Adds what was dropped on the window to the catalog and to the open album, once:
/// `files://dropped` says that it is there.
#[tauri::command]
pub async fn files_add_dropped(state: State<'_>, album: Option<i64>) -> CmdResult<FilesAdded> {
    state.add_dropped(album).await
}

/// Nothing can be dropped now: what was is not added later.
#[tauri::command]
pub async fn files_forget_dropped(state: State<'_>) -> CmdResult<()> {
    state.forget_dropped();
    Ok(())
}

async fn ask_files(window: &WebviewWindow, english: bool) -> CmdResult<Option<Vec<PathBuf>>> {
    let name = if english {
        "Audio and video"
    } else {
        "Audio y video"
    };
    let (tx, rx) = tokio::sync::oneshot::channel();
    let endings = endings();
    let endings: Vec<_> = endings.iter().map(String::as_str).collect();
    let dialog = window.dialog().file().add_filter(name, &endings);
    // Over the window, which waits for it: there is never a second one.
    #[cfg(any(windows, target_os = "macos"))]
    let dialog = dialog.set_parent(window);
    dialog.pick_files(move |picked| {
        // Nobody waits for it when ymd closes.
        let _ = tx.send(picked);
    });
    let Some(picked) = rx.await.ok().flatten() else {
        return Ok(None);
    };
    let files = picked.into_iter().map(|file| {
        let file = file.into_path();
        file.map_err(|e| CommandError::unknown(format!("invalid file: {e}")))
    });
    files.collect::<CmdResult<Vec<_>>>().map(Some)
}

/// The endings that the dialog shows. The one of Linux tells `.MP3` from `.mp3`.
fn endings() -> Vec<String> {
    let upper = EXTENSIONS.iter().map(|known| known.to_uppercase());
    let upper = upper.filter(|_| cfg!(target_os = "linux"));
    let known = EXTENSIONS.iter().map(|known| known.to_string());
    known.chain(upper).collect()
}

#[cfg(test)]
mod tests {
    /// The path of a file of the person comes from the dialog or from what they drop, and never from
    /// the page.
    #[test]
    fn commands_take_no_path() {
        let source = include_str!("history.rs");
        let takes = |command: &str| {
            let (_, command) = source
                .split_once(&format!("pub async fn {command}("))
                .unwrap();
            let (takes, _) = command.split_once(") ->").unwrap();
            let takes = takes.split(',').map(str::trim);
            let takes: Vec<_> = takes.filter(|one| !one.is_empty()).collect();
            takes.join(", ")
        };
        assert_eq!(
            takes("files_add"),
            "window: WebviewWindow, state: State<'_>, album: Option<i64>"
        );
        assert_eq!(
            takes("files_add_dropped"),
            "state: State<'_>, album: Option<i64>"
        );
    }
}
