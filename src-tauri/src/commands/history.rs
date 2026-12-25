use super::{blocking, State};
use crate::model::{CmdResult, HistoryPage, HistoryQuery};

#[tauri::command]
pub async fn history_query(state: State<'_>, query: HistoryQuery) -> CmdResult<HistoryPage> {
    let h = state.core.history.clone();
    blocking(move || h.query(&query)).await
}

#[tauri::command]
pub async fn history_delete(state: State<'_>, id: i64) -> CmdResult<()> {
    let h = state.core.history.clone();
    blocking(move || h.delete(id)).await
}

#[tauri::command]
pub async fn history_clear(state: State<'_>) -> CmdResult<()> {
    let h = state.core.history.clone();
    blocking(move || h.clear()).await
}

/// How many downloads `history_clear_missing` would remove from the whole catalog.
#[tauri::command]
pub async fn history_missing(state: State<'_>) -> CmdResult<u64> {
    let h = state.core.history.clone();
    blocking(move || h.missing()).await
}

#[tauri::command]
pub async fn history_clear_missing(state: State<'_>) -> CmdResult<()> {
    let h = state.core.history.clone();
    blocking(move || h.clear_missing()).await
}
