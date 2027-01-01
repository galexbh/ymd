use super::State;
use crate::shell::{in_view, set_full_screen};
use std::path::PathBuf;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, WebviewWindow, Window};
use tauri_plugin_dialog::DialogExt;
use ymd_core::model::{
    CharacterTrial, CmdResult, CommandError, DepsReport, GalleryCharacter, GalleryVenue,
    IncludedArt, JobId, KaraokeCharacter, KaraokeFound, KaraokeLyrics, KaraokeNote, KaraokeOptions,
    KaraokePrep, KaraokePrepRequest, KaraokePulse, KaraokeSong, KaraokeVenue, LyricLineEdit,
    SingOrder, SingRequest, SingState, SongKey, SoundCheck, SoundCheckRequest, SoundDevices,
    VenueTrial,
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

/// Leaves a song that much lower or higher than the original, also while it is being sung here.
#[tauri::command]
pub async fn karaoke_set_key(state: State<'_>, item_id: i64, key: SongKey) -> CmdResult<()> {
    state.karaoke.set_key(item_id, key).await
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

/// The window takes the whole screen where it is, or gets back the size and the place it had. Once it
/// is so, `app://full-screen` tells it.
#[tauri::command]
pub async fn full_screen(window: Window, on: bool) -> CmdResult<()> {
    set_full_screen(&window, on).map_err(CommandError::unknown)
}

/// Those that can sing on the stage besides the ones of ymd.
#[tauri::command]
pub async fn karaoke_characters(state: State<'_>) -> CmdResult<Vec<KaraokeCharacter>> {
    state.characters.all().await
}

/// The PNG of one of them, as it is.
#[tauri::command]
pub async fn karaoke_character_sheet(state: State<'_>, id: String) -> CmdResult<Response> {
    state.characters.sheet(&id).await.map(Response::new)
}

/// Those that others drew. It asks the gallery for its list.
#[tauri::command]
pub async fn karaoke_gallery(state: State<'_>) -> CmdResult<Vec<GalleryCharacter>> {
    state.characters.gallery().await
}

/// Downloads one of the gallery, or its new version.
#[tauri::command]
pub async fn karaoke_character_get(state: State<'_>, id: String) -> CmdResult<KaraokeCharacter> {
    state.characters.get(&id).await
}

/// Deletes one that was downloaded, or stops trying the one that somebody draws.
#[tauri::command]
pub async fn karaoke_character_remove(state: State<'_>, id: String) -> CmdResult<()> {
    state.characters.remove(&id).await
}

/// «Crear el mío»: asks where to leave the folder with what there is to paint, and opens it. `None`
/// when the dialog is cancelled.
#[tauri::command]
pub async fn karaoke_character_template(
    app: AppHandle,
    state: State<'_>,
) -> CmdResult<Option<String>> {
    let Some(place) = ask_folder(&app, None).await? else {
        return Ok(None);
    };
    let folder = state.characters.template(place).await?;
    Ok(Some(folder.to_string_lossy().into_owned()))
}

/// «Probar»: asks for the folder of who draws, or reads `again` the one there is. `None` when the
/// dialog is cancelled.
#[tauri::command]
pub async fn karaoke_character_try(
    app: AppHandle,
    state: State<'_>,
    again: bool,
) -> CmdResult<Option<CharacterTrial>> {
    let last = state.characters.folder();
    let folder = match last {
        Some(folder) if again => Some(folder),
        last => ask_folder(&app, last).await?,
    };
    let Some(folder) = folder else {
        return Ok(None);
    };
    state.characters.try_out(folder).await.map(Some)
}

/// «Enviar a la galería»: opens the form with what was drawn, and shows its sheet. Nothing is sent
/// from here.
#[tauri::command]
pub async fn karaoke_character_send(state: State<'_>) -> CmdResult<()> {
    state.characters.send().await
}

/// Opens the form to report one of the gallery.
#[tauri::command]
pub async fn karaoke_character_report(state: State<'_>, id: String) -> CmdResult<()> {
    state.characters.report(&id).await
}

/// A drawing that comes with Karaoke: a WebP, as it is.
#[tauri::command]
pub async fn karaoke_included(state: State<'_>, art: IncludedArt) -> CmdResult<Response> {
    state.venues.included(art).await.map(Response::new)
}

/// Those where a song can be sung besides the ones of ymd.
#[tauri::command]
pub async fn karaoke_venues(state: State<'_>) -> CmdResult<Vec<KaraokeVenue>> {
    state.venues.all().await
}

/// The PNG of one of them, as it is.
#[tauri::command]
pub async fn karaoke_venue_sheet(state: State<'_>, id: String) -> CmdResult<Response> {
    state.venues.sheet(&id).await.map(Response::new)
}

/// Those that others drew. It asks the gallery for its list.
#[tauri::command]
pub async fn karaoke_venue_gallery(state: State<'_>) -> CmdResult<Vec<GalleryVenue>> {
    state.venues.gallery().await
}

/// The PNG of one of the gallery, at half its size. It is downloaded the first time.
#[tauri::command]
pub async fn karaoke_venue_small(state: State<'_>, id: String) -> CmdResult<Response> {
    state.venues.small(&id).await.map(Response::new)
}

/// Downloads one of the gallery, or its new version.
#[tauri::command]
pub async fn karaoke_venue_get(state: State<'_>, id: String) -> CmdResult<KaraokeVenue> {
    state.venues.get(&id).await
}

/// Deletes one that was downloaded, or stops trying the one that somebody draws.
#[tauri::command]
pub async fn karaoke_venue_remove(state: State<'_>, id: String) -> CmdResult<()> {
    state.venues.remove(&id).await
}

/// «Crear el mío»: asks where to leave the folder with what there is to paint, and opens it. `None`
/// when the dialog is cancelled.
#[tauri::command]
pub async fn karaoke_venue_template(app: AppHandle, state: State<'_>) -> CmdResult<Option<String>> {
    let Some(place) = ask_folder(&app, None).await? else {
        return Ok(None);
    };
    let folder = state.venues.template(place).await?;
    Ok(Some(folder.to_string_lossy().into_owned()))
}

/// «Probar»: asks for the folder of who draws, or reads `again` the one there is. `None` when the
/// dialog is cancelled.
#[tauri::command]
pub async fn karaoke_venue_try(
    app: AppHandle,
    state: State<'_>,
    again: bool,
) -> CmdResult<Option<VenueTrial>> {
    let last = state.venues.folder();
    let folder = match last {
        Some(folder) if again => Some(folder),
        last => ask_folder(&app, last).await?,
    };
    let Some(folder) = folder else {
        return Ok(None);
    };
    state.venues.try_out(folder).await.map(Some)
}

/// «Enviar a la galería»: opens the form with the name and the author of what was drawn, and shows
/// its sheet. Nothing is sent from here.
#[tauri::command]
pub async fn karaoke_venue_send(state: State<'_>) -> CmdResult<()> {
    state.venues.send().await
}

/// Opens the form to report one of the gallery.
#[tauri::command]
pub async fn karaoke_venue_report(state: State<'_>, id: String) -> CmdResult<()> {
    state.venues.report(&id).await
}

/// Asks for a folder, beginning in `last` or among the pictures. The window never says where one is.
async fn ask_folder(app: &AppHandle, last: Option<PathBuf>) -> CmdResult<Option<PathBuf>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dialog = app.dialog().file();
    let begins = last.filter(|last| last.is_dir());
    if let Some(dir) = begins.or_else(|| app.path().picture_dir().ok()) {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_folder(move |picked| {
        // Nobody waits for it when ymd closes.
        let _ = tx.send(picked);
    });
    let Some(picked) = rx.await.ok().flatten() else {
        return Ok(None);
    };
    let folder = picked.into_path();
    let folder = folder.map_err(|e| CommandError::unknown(format!("invalid folder: {e}")))?;
    Ok(Some(folder))
}
