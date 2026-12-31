//! The window's side of [`Shell`]: Tauri and its plugins.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, PhysicalSize, Runtime, Window, WindowEvent,
};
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

/// Whether the main window takes the whole screen, as its page was told the last time.
#[derive(Default)]
pub struct FullScreen(AtomicBool);

/// Makes a window take the whole screen where it is, or gives it back the size and the place it had.
pub fn set_full_screen<R: Runtime>(window: &Window<R>, on: bool) -> tauri::Result<()> {
    window.set_fullscreen(on)?;
    let asked = window.clone();
    // If its size is the same, no event tells it.
    window.run_on_main_thread(move || tell_full_screen(&asked))
}

/// Tells the page when its window begins or stops taking the whole screen: the system can do it too.
/// Always in the thread of the window, so that what is told last is how it is.
fn tell_full_screen<R: Runtime>(window: &Window<R>) {
    let Some(told) = window.try_state::<FullScreen>() else {
        return;
    };
    // One that doesn't answer is gone.
    let full = is_full_screen(window).unwrap_or(false);
    if told.0.swap(full, Ordering::Relaxed) != full {
        tell(window.app_handle(), Event::FullScreen(full));
    }
}

fn is_full_screen<R: Runtime>(window: &Window<R>) -> tauri::Result<bool> {
    let asked = window.is_fullscreen()?;
    // On Linux, Tauri only knows what it asked for, and not that the system took it out since.
    if !asked || !cfg!(target_os = "linux") {
        return Ok(asked);
    }
    let size = window.inner_size()?;
    let screen = window.current_monitor()?;
    Ok(screen.is_none_or(|screen| covers(size, *screen.size())))
}

fn covers(window: PhysicalSize<u32>, screen: PhysicalSize<u32>) -> bool {
    window.width >= screen.width && window.height >= screen.height
}

/// `on_window_event` hook: Karaoke pauses when the main window is hidden or minimized, without
/// waiting for its page to notice. Hiding it to the tray may give no event: `tray` tells it. And the
/// page knows when it takes the whole screen.
///
/// It waits in the thread of the window for whoever is telling how the song goes. That is a moment,
/// as long as Tauri's `tracing` feature is off: with it, `emit` waits for this same thread.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let seen = match event {
        _ if window.label() != "main" => return,
        WindowEvent::Resized(_) | WindowEvent::Focused(_) => {
            tell_full_screen(window);
            in_view(window.is_visible(), window.is_minimized())
        }
        WindowEvent::Destroyed => false,
        WindowEvent::DragDrop(drag) => return dragged(window, drag),
        _ => return,
    };
    if let Some(state) = window.try_state::<Arc<App>>() {
        state.karaoke.in_view(seen);
    }
}

/// Files that somebody drags over the window, or drops on it. Which ones, only ymd knows.
fn dragged(window: &Window, drag: &DragDropEvent) {
    let Some(app) = window.try_state::<Arc<App>>() else {
        return;
    };
    match drag {
        DragDropEvent::Enter { paths, .. } => app.files_over(paths),
        DragDropEvent::Drop { paths, .. } => app.files_dropped(paths),
        DragDropEvent::Leave => app.files_over(&[]),
        // Where they are, many times a second.
        _ => {}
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

    #[test]
    fn a_window_smaller_than_the_screen_does_not_take_all_of_it() {
        let screen = PhysicalSize::new(1920, 1080);
        assert!(covers(screen, screen));
        assert!(!covers(PhysicalSize::new(1920, 1048), screen));
        assert!(!covers(PhysicalSize::new(1180, 1080), screen));
    }
}
