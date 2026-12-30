//! The window's side of [`Shell`]: Tauri and its plugins.

use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, Runtime, Window, WindowEvent};
use tauri_plugin_clipboard_manager::ClipboardExt;
use ymd_core::app::{App, Event, Shell};
use ymd_core::model::{CmdResult, CommandError};
use ymd_core::open_url;
use ymd_core::process::appimage;

pub struct TauriShell(pub AppHandle);

impl Shell for TauriShell {
    fn emit(&self, event: Event<'_>) {
        tell(&self.0, event);
    }
    fn locale(&self) -> Option<String> {
        tauri_plugin_os::locale()
    }
    fn clipboard(&self) -> Option<String> {
        let window = self.0.get_webview_window("main")?;
        window.is_visible().ok().filter(|visible| *visible)?;
        self.0.clipboard().read_text().ok()
    }
    fn clear_clipboard(&self) {
        if self.0.clipboard().clear().is_err() {
            log::warn!("the clipboard could not be cleared");
        }
    }
    fn open_page(&self, page: &str) -> CmdResult<()> {
        open_page(page)
    }
    fn open_folder(&self, folder: &Path) -> CmdResult<()> {
        open_path(folder)
    }
    fn show_file(&self, file: &Path) -> CmdResult<()> {
        show_file(file)
    }
}

/// Opens a web page in the default browser. Anything else is refused: a link can name a file or
/// another program. May block, as the next two.
pub fn open_page(page: &str) -> CmdResult<()> {
    let page = open_url::web_page(page)
        .ok_or_else(|| CommandError::unknown("only a web page can be opened"))?;
    if appimage::is_own() {
        appimage::open_page(&page).map_err(CommandError::unknown)
    } else {
        tauri_plugin_opener::open_url(page, None::<&str>).map_err(CommandError::unknown)
    }
}

/// Opens a file or a folder with the system's default app.
pub fn open_path(path: impl AsRef<Path>) -> CmdResult<()> {
    if appimage::is_own() {
        appimage::open_path(path).map_err(CommandError::unknown)
    } else {
        tauri_plugin_opener::open_path(path, None::<&str>).map_err(CommandError::unknown)
    }
}

/// Shows a file picked out in the folder it is in.
pub fn show_file(file: impl AsRef<Path>) -> CmdResult<()> {
    tauri_plugin_opener::reveal_item_in_dir(file).map_err(CommandError::unknown)
}

/// Tells every window. One that has just closed is no problem of whoever tells it.
///
/// Tauri leaves it for the thread of the window and goes on, as [`Shell::emit`] has to. With its
/// `tracing` feature it would wait for that thread.
pub fn tell<R: Runtime>(app: &AppHandle<R>, event: Event<'_>) {
    let _ = app.emit(event.name(), event);
}

/// Whether somebody can see a window, from what it says of itself. One that doesn't answer is gone.
pub fn in_view(visible: tauri::Result<bool>, minimized: tauri::Result<bool>) -> bool {
    visible.unwrap_or(false) && !minimized.unwrap_or(true)
}

/// `on_window_event` hook: Karaoke pauses when the main window is hidden or minimized, without
/// waiting for its page to notice. Hiding it to the tray may give no event: `tray` tells it.
///
/// It waits in the thread of the window for whoever is telling how the song goes. That is a moment,
/// as long as Tauri's `tracing` feature is off: with it, `emit` waits for this same thread.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let seen = match event {
        _ if window.label() != "main" => return,
        WindowEvent::Resized(_) | WindowEvent::Focused(_) => {
            in_view(window.is_visible(), window.is_minimized())
        }
        WindowEvent::Destroyed => false,
        _ => return,
    };
    if let Some(state) = window.try_state::<Arc<App>>() {
        state.karaoke.in_view(seen);
    }
}

/// Brings the main window to the front (restores it when minimized).
pub fn focus_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_says_nothing_is_not_in_view() {
        let gone = || Err(tauri::Error::WindowNotFound);
        assert!(in_view(Ok(true), Ok(false)));
        assert!(!in_view(Ok(false), Ok(false)));
        assert!(!in_view(Ok(true), Ok(true)));
        assert!(!in_view(gone(), Ok(false)));
        assert!(!in_view(Ok(true), gone()));
    }
}
