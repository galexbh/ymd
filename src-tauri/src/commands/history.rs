use super::{blocking, State};
use crate::history::History;
use crate::model::{CmdResult, HistoryPage, HistoryQuery, MediaRef, OwnedItem};
use std::sync::Arc;

#[tauri::command]
pub async fn history_query(state: State<'_>, query: HistoryQuery) -> CmdResult<HistoryPage> {
    let h = state.core.history.clone();
    blocking(move || h.query(&query)).await
}

#[tauri::command]
pub async fn history_delete(state: State<'_>, id: i64) -> CmdResult<()> {
    forgetting(&state, move |h| h.delete(id)).await
}

#[tauri::command]
pub async fn history_clear(state: State<'_>) -> CmdResult<()> {
    forgetting(&state, |h| h.clear()).await
}

/// How many downloads `history_clear_missing` would remove from the whole catalog.
#[tauri::command]
pub async fn history_missing(state: State<'_>) -> CmdResult<u64> {
    let h = state.core.history.clone();
    blocking(move || h.missing()).await
}

#[tauri::command]
pub async fn history_clear_missing(state: State<'_>) -> CmdResult<()> {
    forgetting(&state, |h| h.clear_missing()).await
}

/// Runs a change that takes entries out of the catalog, and stops what was being made
/// from them.
async fn forgetting(
    state: &State<'_>,
    change: impl FnOnce(&History) -> anyhow::Result<()> + Send + 'static,
) -> CmdResult<()> {
    let h = state.core.history.clone();
    let state = Arc::clone(state);
    blocking(move || {
        let changed = change(&h);
        state.transcripts.forget_gone();
        state.separations.forget_gone();
        state.telegram.forget_gone();
        changed
    })
    .await
}

/// Which of these videos are already in the catalog with their file still there.
#[tauri::command]
pub async fn history_owned(state: State<'_>, videos: Vec<MediaRef>) -> CmdResult<Vec<OwnedItem>> {
    let h = state.core.history.clone();
    blocking(move || h.owned(&videos)).await
}
