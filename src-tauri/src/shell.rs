//! The window's side of [`Shell`]: Tauri and its plugins.

use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_clipboard_manager::ClipboardExt;
use ymd_core::app::{Event, Shell};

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
}

/// Tells every window. One that has just closed is no problem of whoever tells it.
///
/// Tauri leaves it for the thread of the window and goes on, as [`Shell::emit`] has to. With its
/// `tracing` feature it would wait for that thread.
pub fn tell<R: Runtime>(app: &AppHandle<R>, event: Event<'_>) {
    let _ = app.emit(event.name(), event);
}

/// Brings the main window to the front (restores it when minimized).
pub fn focus_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}
