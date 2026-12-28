use super::State;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use ymd_core::diagnostics::export;
use ymd_core::model::{CmdResult, CommandError};

/// «Exportar diagnóstico»: asks where to save, writes the zip and returns its path; `None`
/// when the save dialog is cancelled. Built locally; nothing is uploaded.
#[tauri::command]
pub async fn diagnostics_export(app: AppHandle, state: State<'_>) -> CmdResult<Option<String>> {
    let name = export::default_file_name(&chrono::Local::now());
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dialog = app
        .dialog()
        .file()
        .set_file_name(&name)
        .add_filter("ZIP", &["zip"]);
    if let Ok(dir) = app.path().download_dir() {
        dialog = dialog.set_directory(dir);
    }
    dialog.save_file(move |picked| {
        let _ = tx.send(picked);
    });
    let Some(picked) = rx.await.ok().flatten() else {
        return Ok(None);
    };
    let out = picked
        .into_path()
        .map_err(|e| CommandError::unknown(format!("invalid save location: {e}")))?;
    let os_version = tauri_plugin_os::version().to_string();
    let out = state.export_diagnostics(out, os_version).await?;
    Ok(Some(out.to_string_lossy().into_owned()))
}
