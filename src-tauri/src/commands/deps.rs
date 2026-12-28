use super::State;
use ymd_core::model::{CmdResult, DepId, DepsReport, JobId};

#[tauri::command]
pub async fn deps_report(state: State<'_>, check_latest: bool) -> CmdResult<DepsReport> {
    state.tools_report(check_latest).await
}

/// Installs or updates `id`. Canceled with `deps_cancel`, the report says that it is still as it
/// was.
#[tauri::command]
pub async fn deps_install(state: State<'_>, id: DepId) -> CmdResult<DepsReport> {
    state.install_tool(id).await
}

/// Installs what a run could not be translated without.
#[tauri::command]
pub async fn translator_install(state: State<'_>, run_id: JobId) -> CmdResult<DepsReport> {
    state.install_translator_for(&run_id).await
}

/// Installs what a separation could not go on without.
#[tauri::command]
pub async fn separator_install(state: State<'_>, run_id: JobId) -> CmdResult<DepsReport> {
    state.install_separator_for(&run_id).await
}

/// Stops the install of `id`; `deps_install` answers then.
#[tauri::command]
pub async fn deps_cancel(state: State<'_>, id: DepId) -> CmdResult<()> {
    state.cancel_install(id).await;
    Ok(())
}

#[tauri::command]
pub async fn deps_remove(state: State<'_>, id: DepId) -> CmdResult<DepsReport> {
    state.remove_tool(id).await
}

/// Installs every required + recommended dependency that is missing.
#[tauri::command]
pub async fn deps_install_recommended(state: State<'_>) -> CmdResult<DepsReport> {
    state.install_recommended().await
}
