use super::State;
use ymd_core::model::{CmdResult, RoomServer};

/// The server to open rooms in, if there is one, and how it goes when it is on its way. It does not
/// connect.
#[tauri::command]
pub async fn room_server(state: State<'_>) -> CmdResult<RoomServer> {
    state.cloud.status().await
}

/// Puts the server in the Cloudflare account of the person, or brings it up to date. While it waits
/// for one of several accounts, `account` says which. How it goes comes in `room://server`.
#[tauri::command]
pub async fn room_server_make(state: State<'_>, account: Option<String>) -> CmdResult<()> {
    state.cloud.make(account).await
}

/// Takes it out of the account. It asks for permission again.
#[tauri::command]
pub async fn room_server_remove(state: State<'_>) -> CmdResult<()> {
    state.cloud.remove().await
}

/// Stops either of them. With nothing to stop, forgets what went wrong and what was left to delete.
#[tauri::command]
pub async fn room_server_cancel(state: State<'_>) -> CmdResult<()> {
    state.cloud.cancel();
    Ok(())
}
