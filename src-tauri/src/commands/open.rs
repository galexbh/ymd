use super::State;
use crate::model::{CmdResult, CommandError, OpenTarget};
use crate::state::AppState;

/// Opens a finished download or one of ymd's folders with the system's default app.
#[tauri::command]
pub async fn open_item(state: State<'_>, target: OpenTarget) -> CmdResult<()> {
    let path = path_of(&state, &target)?
        .ok_or_else(|| CommandError::unknown("there is nothing to open for this item"))?;
    tokio::task::spawn_blocking(move || tauri_plugin_opener::open_path(path, None::<&str>))
        .await
        .map_err(CommandError::unknown)?
        .map_err(CommandError::unknown)
}

/// The path behind `target`, from ymd's own records. `None` for an item ymd does not know.
fn path_of(state: &AppState, target: &OpenTarget) -> CmdResult<Option<String>> {
    let paths = state.core.paths();
    let folder = |dir: &std::path::Path| Some(dir.to_string_lossy().into_owned());
    Ok(match target {
        OpenTarget::Job { id } => state.jobs.file_of(id),
        OpenTarget::History { id } => state.core.history.file_of(*id)?,
        OpenTarget::Transcript { id } => state.core.history.transcript_of(*id)?,
        OpenTarget::BinDir => folder(&paths.bin_dir),
        OpenTarget::DataDir => folder(&paths.data_dir),
    })
}
