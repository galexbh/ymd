use super::State;
use ymd_core::model::{
    CmdResult, Room, RoomMe, RoomSheet, RoomSingRequest, SingDifficulty, SingState,
};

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
pub async fn room_put_out(state: State<'_>, id: u8) -> CmdResult<()> {
    state.rooms.put_out(id)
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

/// Opens the song for the turn of whoever is here. From there it goes as one of `karaoke_sing`.
#[tauri::command]
pub async fn room_sing(state: State<'_>, request: RoomSingRequest) -> CmdResult<SingState> {
    state.rooms.sing(request).await
}

/// Whether the others only get the points of whoever sings here.
#[tauri::command]
pub async fn room_mute(state: State<'_>, muted: bool) -> CmdResult<()> {
    state.rooms.mute(muted)
}
