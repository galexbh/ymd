use super::{blocking, State};
use std::sync::Arc;
use ymd_core::model::{CmdResult, JobId, TelegramSend, TelegramStatus};

/// Whether there is a bot, and whose files it takes.
#[tauri::command]
pub async fn telegram_status(state: State<'_>) -> CmdResult<TelegramStatus> {
    Ok(state.telegram.status())
}

/// Looks at the clipboard, once, for the key of a bot, and uses it. The key is not in the answer.
#[tauri::command]
pub async fn telegram_look_for_key(state: State<'_>) -> CmdResult<TelegramStatus> {
    state.telegram.look_for_key().await
}

/// Uses the bot of a key that was written by hand.
#[tauri::command]
pub async fn telegram_set_key(state: State<'_>, key: String) -> CmdResult<TelegramStatus> {
    state.telegram.set_key(&key).await
}

/// Waits for the person to press the start button of the bot, at the address it answers with.
#[tauri::command]
pub async fn telegram_link(state: State<'_>) -> CmdResult<TelegramStatus> {
    state.telegram.link().await
}

/// Stops waiting for it. The bot stays.
#[tauri::command]
pub async fn telegram_stop_linking(state: State<'_>) -> CmdResult<()> {
    state.telegram.stop_linking();
    Ok(())
}

/// Listens to the chat again, after something stopped it.
#[tauri::command]
pub async fn telegram_listen(state: State<'_>) -> CmdResult<TelegramStatus> {
    state.telegram.listen().await
}

/// Deletes the key, and stops everything that uses it.
#[tauri::command]
pub async fn telegram_off(state: State<'_>) -> CmdResult<TelegramStatus> {
    state.telegram.off().await
}

/// Sends a file of the catalog to the linked account. A file that is already on its way answers
/// with the run it has.
#[tauri::command]
pub async fn telegram_send(state: State<'_>, item_id: i64) -> CmdResult<TelegramSend> {
    state.telegram.send(item_id).await
}

/// Stops a run, or forgets one that failed.
#[tauri::command]
pub async fn telegram_cancel_send(state: State<'_>, run_id: JobId) -> CmdResult<()> {
    let telegram = Arc::clone(&state.telegram);
    blocking(move || {
        telegram.cancel_send(&run_id);
        CmdResult::Ok(())
    })
    .await
}

/// The runs under way or failed.
#[tauri::command]
pub async fn telegram_sends(state: State<'_>) -> CmdResult<Vec<TelegramSend>> {
    Ok(state.telegram.sends())
}
