use super::karaoke::look;
use super::State;
use crate::tray;
use tauri::{WebviewWindow, Window};
use ymd_core::model::{
    CmdResult, CommandError, Room, RoomMe, RoomServer, RoomSheet, RoomSingRequest, SingDifficulty,
    SingState,
};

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

/// The room there is, or the one that ended and nobody left yet. It does not connect.
#[tauri::command]
pub async fn room(state: State<'_>) -> CmdResult<Option<Room>> {
    Ok(state.rooms.room())
}

/// Opens a room in the server of the person. How it goes comes in `room://update`.
#[tauri::command]
pub async fn room_open(state: State<'_>, me: RoomMe) -> CmdResult<Room> {
    state.rooms.open(me).await
}

/// The name of the server that an invitation goes to. It does not connect.
#[tauri::command]
pub async fn room_read(state: State<'_>, invitation: String) -> CmdResult<String> {
    state.rooms.read(&invitation)
}

/// Calls at the door of a room.
#[tauri::command]
pub async fn room_join(state: State<'_>, invitation: String, me: RoomMe) -> CmdResult<Room> {
    state.rooms.join(&invitation, me).await
}

/// Leaves the room. If it is of whoever leaves, it is over for everybody.
#[tauri::command]
pub async fn room_leave(state: State<'_>) -> CmdResult<()> {
    state.rooms.leave().await;
    Ok(())
}

/// Hides the window as its X does, once the person said what to do with their room.
#[tauri::command]
pub async fn hide_window(window: Window, state: State<'_>) -> CmdResult<()> {
    tray::hide_after_asking(&window, &state).map_err(CommandError::unknown)
}

/// Lets in whoever calls (`RoomKnock::call`). Only the host, as all of these until `room_skip`.
#[tauri::command]
pub async fn room_admit(state: State<'_>, call: u32) -> CmdResult<()> {
    state.rooms.answer(call, true)
}

#[tauri::command]
pub async fn room_refuse(state: State<'_>, call: u32) -> CmdResult<()> {
    state.rooms.answer(call, false)
}

/// Puts somebody out. The invitation is another one from then on.
#[tauri::command]
pub async fn room_put_out(state: State<'_>, id: u16) -> CmdResult<()> {
    state.rooms.put_out(id)
}

/// Another invitation, without putting anybody out: with the one before nobody calls any more.
#[tauri::command]
pub async fn room_renew(state: State<'_>) -> CmdResult<()> {
    state.rooms.renew()
}

/// Chooses a song of Karaoke for everybody, or none.
#[tauri::command]
pub async fn room_song(state: State<'_>, item_id: Option<i64>) -> CmdResult<()> {
    state.rooms.song(item_id).await
}

/// Plans who sings, and in which order. Nobody begins yet.
#[tauri::command]
pub async fn room_turns(
    state: State<'_>,
    who: Vec<u8>,
    difficulty: SingDifficulty,
) -> CmdResult<()> {
    state.rooms.turns(&who, difficulty)
}

/// Begins with what was planned, or again with the same people once everybody sang.
#[tauri::command]
pub async fn room_start(state: State<'_>) -> CmdResult<()> {
    state.rooms.start()
}

/// Ends it before the last turn.
#[tauri::command]
pub async fn room_stop(state: State<'_>) -> CmdResult<()> {
    state.rooms.stop()
}

/// Leaves out a turn that is not over (`RoomTurn::turn`).
#[tauri::command]
pub async fn room_skip(state: State<'_>, turn: u32) -> CmdResult<()> {
    state.rooms.skip(turn)
}

/// Gives up the turn of whoever is here, before singing it or meanwhile.
#[tauri::command]
pub async fn room_pass(state: State<'_>) -> CmdResult<()> {
    state.rooms.pass()
}

/// Whether whoever is here only wants to listen.
#[tauri::command]
pub async fn room_listen(state: State<'_>, listens: bool) -> CmdResult<()> {
    state.rooms.listen(listens)
}

/// Another name or another character.
#[tauri::command]
pub async fn room_me(state: State<'_>, me: RoomMe) -> CmdResult<()> {
    state.rooms.me(&me)
}

/// Downloads the song of the room and prepares it. How it goes comes in the room.
#[tauri::command]
pub async fn room_get_song(state: State<'_>) -> CmdResult<()> {
    state.rooms.get_song()
}

/// What the song of the room is sung with, once it is here.
#[tauri::command]
pub async fn room_sheet(state: State<'_>) -> CmdResult<RoomSheet> {
    state.rooms.sheet().await
}

/// Opens the song for the turn of whoever is here. From there it goes as one of `karaoke_sing`. If it
/// was closed after a long pause, this opens it where it was.
#[tauri::command]
pub async fn room_sing(
    window: WebviewWindow,
    state: State<'_>,
    request: RoomSingRequest,
) -> CmdResult<SingState> {
    look(&window, &state);
    state.rooms.sing(request).await
}

/// Whether the others only get the points of whoever sings here.
#[tauri::command]
pub async fn room_mute(state: State<'_>, muted: bool) -> CmdResult<()> {
    state.rooms.mute(muted)
}
