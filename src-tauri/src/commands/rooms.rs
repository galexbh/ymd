use super::State;
use ymd_core::model::{CmdResult, RoomServer};

/// The server to open rooms in, if there is one, and how it goes when it is on its way. It does not
/// connect.
#[tauri::command]
pub async fn room_server(state: State<'_>) -> CmdResult<RoomServer> {
    state.cloud.status().await
}

/// Puts the server in the Cloudflare account of the person, or brings it up to date. While it waits
/// for one of several accounts, `account` says which. With `by_hand` the person creates the permission
/// and copies it, which is the only way if `signsIn` is `false`. How it goes comes in
/// `room://server`.
#[tauri::command]
pub async fn room_server_make(
    state: State<'_>,
    account: Option<String>,
    by_hand: Option<bool>,
) -> CmdResult<()> {
    let by_hand = by_hand.unwrap_or_default();
    state.cloud.make(account, by_hand).await
}

/// Gives it the permission it waits for, for who cannot or does not want to let it take it from the
/// clipboard.
#[tauri::command]
pub async fn room_server_paste(state: State<'_>, text: String) -> CmdResult<()> {
    state.cloud.paste(&text)
}

/// Takes it out of the account. It asks for permission again.
#[tauri::command]
pub async fn room_server_remove(state: State<'_>, by_hand: Option<bool>) -> CmdResult<()> {
    state.cloud.remove(by_hand.unwrap_or_default()).await
}

/// The person deleted the permission that was left (`leftover`).
#[tauri::command]
pub async fn room_server_forget_permission(state: State<'_>) -> CmdResult<()> {
    state.cloud.forget_permission();
    Ok(())
}

/// Stops either of them. With nothing to stop, forgets what went wrong.
#[tauri::command]
pub async fn room_server_cancel(state: State<'_>) -> CmdResult<()> {
    state.cloud.cancel();
    Ok(())
}
