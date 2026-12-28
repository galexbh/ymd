use super::{blocking, State};
use std::sync::Arc;
use ymd_core::model::{CmdResult, JobId, SeparateRequest, SeparationJob, SeparationOptions};

/// What there is to choose from before separating a file of the catalog.
#[tauri::command]
pub async fn separation_options(state: State<'_>, item_id: i64) -> CmdResult<SeparationOptions> {
    state.separations.options(item_id).await
}

/// Asks for the voice and the music of a file of the catalog. A file that is already being worked
/// on answers with the run it has.
#[tauri::command]
pub async fn separation_start(state: State<'_>, req: SeparateRequest) -> CmdResult<SeparationJob> {
    state.separations.start(req).await
}

/// Answers a run that found files with its names: replace them, or leave them and forget it.
#[tauri::command]
pub async fn separation_resolve(state: State<'_>, run_id: JobId, replace: bool) -> CmdResult<()> {
    state.separations.resolve(&run_id, replace).await
}

/// Stops a run, or forgets one that failed.
#[tauri::command]
pub async fn separation_cancel(state: State<'_>, run_id: JobId) -> CmdResult<()> {
    let separations = Arc::clone(&state.separations);
    blocking(move || {
        separations.cancel(&run_id);
        CmdResult::Ok(())
    })
    .await
}

/// The runs under way, waiting for an answer or failed.
#[tauri::command]
pub async fn separations_list(state: State<'_>) -> CmdResult<Vec<SeparationJob>> {
    Ok(state.separations.list())
}
