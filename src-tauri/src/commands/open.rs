use super::{blocking, State};
use crate::model::{CmdResult, CommandError, OpenTarget};
use crate::state::AppState;
use crate::{separate, transcribe};
use std::sync::Arc;

/// Opens a finished download or one of ymd's folders with the system's default app.
#[tauri::command]
pub async fn open_item(state: State<'_>, target: OpenTarget) -> CmdResult<()> {
    let state = Arc::clone(&state);
    blocking(move || {
        let path = path_of(&state, &target)?
            .ok_or_else(|| CommandError::unknown("there is nothing to open for this item"))?;
        if matches!(target, OpenTarget::Separation { folder: true, .. }) {
            return tauri_plugin_opener::reveal_item_in_dir(path).map_err(CommandError::unknown);
        }
        tauri_plugin_opener::open_path(path, None::<&str>).map_err(CommandError::unknown)
    })
    .await
}

/// The path behind `target`, from ymd's own records. `None` for an item ymd does not know.
fn path_of(state: &AppState, target: &OpenTarget) -> CmdResult<Option<String>> {
    let paths = state.core.paths();
    let folder = |dir: &std::path::Path| Some(dir.to_string_lossy().into_owned());
    Ok(match target {
        OpenTarget::Job { id } => state.jobs.file_of(id),
        OpenTarget::History { id } => state.core.history.file_of(*id)?,
        OpenTarget::Transcript { id } => transcribe::text_of(&state.core.history, *id)?
            .map(|text| text.to_string_lossy().into_owned()),
        OpenTarget::Separation { id, output, .. } => {
            separate::file_of(&state.core.history, *id, *output)?
                .map(|file| file.to_string_lossy().into_owned())
        }
        OpenTarget::BinDir => folder(&paths.bin_dir),
        OpenTarget::DataDir => folder(&paths.data_dir),
    })
}
