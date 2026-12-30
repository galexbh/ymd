use super::State;
use crate::shell::in_view;
use tauri::WebviewWindow;
use ymd_core::model::{
    CmdResult, DepsReport, JobId, KaraokeFound, KaraokeLyrics, KaraokeNote, KaraokeOptions,
    KaraokePrep, KaraokePrepRequest, KaraokePulse, KaraokeSong, LyricLineEdit, SingOrder,
    SingRequest, SingState, SoundCheck, SoundCheckRequest, SoundDevices,
};

/// The songs that can be sung, from the last one that was prepared.
#[tauri::command]
pub async fn karaoke_songs(state: State<'_>) -> CmdResult<Vec<KaraokeSong>> {
    state.karaoke.songs().await
}

/// What there is to choose from before preparing a song. It may ask the site.
#[tauri::command]
pub async fn karaoke_options(state: State<'_>, item_id: i64) -> CmdResult<KaraokeOptions> {
    state.karaoke.options(item_id).await
}

/// Looks in LRCLIB for the lyrics of a song, with the words that somebody wrote. Only they go there.
#[tauri::command]
pub async fn karaoke_find(
    state: State<'_>,
    item_id: i64,
    words: String,
) -> CmdResult<Vec<KaraokeFound>> {
    state.karaoke.find(item_id, &words).await
}

/// Gets a song ready to be sung. One that is already being prepared answers with the run it has.
#[tauri::command]
pub async fn karaoke_prepare(
    state: State<'_>,
    request: KaraokePrepRequest,
) -> CmdResult<KaraokePrep> {
    state.karaoke.prepare(request).await
}

/// Stops a run, or forgets one that failed.
#[tauri::command]
pub async fn karaoke_cancel(state: State<'_>, run_id: JobId) -> CmdResult<()> {
    state.karaoke.cancel(&run_id);
    Ok(())
}

/// The runs under way or failed.
#[tauri::command]
pub async fn karaoke_preps(state: State<'_>) -> CmdResult<Vec<KaraokePrep>> {
    Ok(state.karaoke.preps())
}

/// Installs what a run could not go on without.
#[tauri::command]
pub async fn karaoke_install(state: State<'_>, run_id: JobId) -> CmdResult<DepsReport> {
    state.install_karaoke_for(&run_id).await
}

#[tauri::command]
pub async fn karaoke_lyrics(state: State<'_>, item_id: i64) -> CmdResult<KaraokeLyrics> {
    state.karaoke.lyrics(item_id).await
}

/// Saves the lyrics as somebody corrected them, and puts in time the lines that changed.
#[tauri::command]
pub async fn karaoke_save_lyrics(
    state: State<'_>,
    item_id: i64,
    lines: Vec<LyricLineEdit>,
) -> CmdResult<KaraokeLyrics> {
    state.karaoke.save_lyrics(item_id, lines).await
}

/// Changes all the lyrics of a song for others.
#[tauri::command]
pub async fn karaoke_paste_lyrics(
    state: State<'_>,
    item_id: i64,
    text: String,
) -> CmdResult<KaraokeLyrics> {
    state.karaoke.paste_lyrics(item_id, text).await
}

/// Takes a song out of Karaoke. Its file stays where it is.
#[tauri::command]
pub async fn karaoke_remove(state: State<'_>, item_id: i64) -> CmdResult<()> {
    state.karaoke.remove(item_id).await
}

/// The notes of a song, to be drawn.
#[tauri::command]
pub async fn karaoke_notes(state: State<'_>, item_id: i64) -> CmdResult<Vec<KaraokeNote>> {
    state.karaoke.notes(item_id).await
}

/// What the music of a song does, for the stage to move with it.
#[tauri::command]
pub async fn karaoke_pulse(state: State<'_>, item_id: i64) -> CmdResult<KaraokePulse> {
    state.karaoke.pulse(item_id).await
}

/// What microphones and speakers there are. It opens none.
#[tauri::command]
pub async fn karaoke_devices(state: State<'_>) -> CmdResult<SoundDevices> {
    state.karaoke.devices().await
}

/// Tries a microphone. What was open is closed: a song, or another microphone.
#[tauri::command]
pub async fn karaoke_check(
    window: WebviewWindow,
    state: State<'_>,
    request: SoundCheckRequest,
) -> CmdResult<SoundCheck> {
    look(&window, &state);
    state.karaoke.check(request).await
}

/// Opens a song, in pause. What was open is closed.
#[tauri::command]
pub async fn karaoke_sing(
    window: WebviewWindow,
    state: State<'_>,
    request: SingRequest,
) -> CmdResult<SingState> {
    look(&window, &state);
    state.karaoke.sing(request).await
}

/// Tells Karaoke whether somebody sees the window. Some systems give no event when it changes.
pub(super) fn look(window: &WebviewWindow, state: &State<'_>) {
    let seen = in_view(window.is_visible(), window.is_minimized());
    state.karaoke.in_view(seen);
}

/// Gives an order to the song that is being sung, or to the microphone that is being tried. It is not `async`, so that they come one after
/// another and in the thread of the window, which can say there whether somebody sees it.
#[tauri::command]
pub fn karaoke_order(
    window: WebviewWindow,
    state: State<'_>,
    run_id: JobId,
    order: SingOrder,
) -> CmdResult<bool> {
    look(&window, &state);
    state.karaoke.order(&run_id, order)
}
