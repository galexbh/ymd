//! System tray icon. Like a chat app, the window's X hides ymd next to the clock (downloads
//! keep running and «Descargar con ymd» answers at once); «Salir» in the icon's menu quits.
//! When the tray cannot be created (some Linux desktops), the X closes ymd as before.

use crate::shell::{focus_main, set_full_screen, tell};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime, Window, WindowEvent};
use ymd_core::app::{App, Event};
use ymd_core::model::{Language, Settings};

pub const TRAY_ID: &str = "main";
const MENU_OPEN: &str = "open";
const MENU_QUIT: &str = "quit";

/// Menu labels for the tray, in ymd's language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayLabels {
    pub open: &'static str,
    pub quit: &'static str,
}

/// What the dialog says when ymd cannot start, in the system's language: the settings may be
/// what could not be read.
pub fn cannot_start_text(system_locale: Option<&str>, why: &anyhow::Error) -> String {
    let newer = why.is::<ymd_core::history::Newer>();
    match (Language::System.is_english(system_locale), newer) {
        (true, true) => "The Catalog was saved by a later version of ymd. \
                         Install the latest version to open it."
            .into(),
        (false, true) => "El Catálogo es de una versión posterior de ymd. \
                          Instala la última versión para abrirlo."
            .into(),
        (true, false) => format!("ymd could not start.\n\n{why:#}"),
        (false, false) => format!("ymd no pudo iniciarse.\n\n{why:#}"),
    }
}

/// Labels for `lang` (see [`Language::is_english`]).
pub fn tray_labels(lang: Language, system_locale: Option<&str>) -> TrayLabels {
    if lang.is_english(system_locale) {
        TrayLabels {
            open: "Open ymd",
            quit: "Quit",
        }
    } else {
        TrayLabels {
            open: "Abrir ymd",
            quit: "Salir",
        }
    }
}

/// What the window's X does: hide to the tray (and whether this is the first time, which
/// deserves the one-time notice), ask what to do with a room that would stay open behind it, or
/// close normally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    Close,
    Hide { first_time: bool },
    AskAboutRoom,
}

/// `hosting` is whether the person has a room of their own open. ymd ends it when it quits, so it
/// only has to ask when it would go on.
pub fn close_action(settings: &Settings, tray_ready: bool, hosting: bool) -> CloseAction {
    if !(settings.close_to_tray && tray_ready) {
        CloseAction::Close
    } else if hosting {
        CloseAction::AskAboutRoom
    } else {
        CloseAction::Hide {
            first_time: !settings.tray_hint_shown,
        }
    }
}

fn build_menu<R: Runtime>(app: &AppHandle<R>, lang: Language) -> tauri::Result<Menu<R>> {
    let labels = tray_labels(lang, tauri_plugin_os::locale().as_deref());
    let open = MenuItem::with_id(app, MENU_OPEN, labels.open, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, labels.quit, true, None::<&str>)?;
    Menu::with_items(app, &[&open, &quit])
}

/// Creates the tray icon; `false` when the platform has no tray (the X then quits).
pub fn create<R: Runtime>(app: &AppHandle<R>, lang: Language) -> bool {
    let build = || -> tauri::Result<()> {
        let mut tray = TrayIconBuilder::with_id(TRAY_ID)
            .tooltip("ymd")
            .menu(&build_menu(app, lang)?)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, event| match event.id.as_ref() {
                MENU_OPEN => focus_main(app),
                // Same path as closing the last window: the run loop's exit events stop the
                // downloads (`JobManager::shutdown`), keeping them resumable on next start.
                MENU_QUIT => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    focus_main(tray.app_handle());
                }
            });
        if let Some(icon) = app.default_window_icon() {
            tray = tray.icon(icon.clone());
        }
        tray.build(app)?;
        Ok(())
    };
    match build() {
        Ok(()) => true,
        Err(e) => {
            log::warn!("tray: not available, the window's X will quit ymd: {e}");
            false
        }
    }
}

/// Re-labels the menu after a language change.
pub fn relabel<R: Runtime>(app: &AppHandle<R>, lang: Language) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = build_menu(app, lang) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

/// `on_window_event` hook: the main window's X hides it to the tray when the setting asks for
/// it; the first time, the setting remembers it and the UI is told to show the notice.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    if window.label() != "main" {
        return;
    }
    let app = window.app_handle();
    let Some(state) = app.try_state::<Arc<App>>() else {
        return;
    };
    let tray_ready = app.tray_by_id(TRAY_ID).is_some();
    match close_action(&state.core.settings(), tray_ready, state.rooms.is_hosting()) {
        CloseAction::Close => {}
        CloseAction::AskAboutRoom => {
            api.prevent_close();
            // It can also be closed from the taskbar, where nobody would see the question.
            focus_main(app);
            tell(app, Event::ClosingWithRoom);
        }
        CloseAction::Hide { first_time } => {
            api.prevent_close();
            hide(window, &state, first_time);
        }
    }
}

fn hide<R: Runtime>(window: &Window<R>, state: &Arc<App>, first_time: bool) {
    // Before hiding it: what gives it back its size also shows it. macOS has no Karaoke, and there it
    // takes a while to leave.
    if cfg!(not(target_os = "macos")) {
        if let Err(e) = set_full_screen(window, false) {
            log::warn!("tray: the window goes on taking the whole screen: {e}");
        }
    }
    let _ = window.hide();
    state.karaoke.in_view(false);
    if first_time {
        let state = Arc::clone(state);
        tauri::async_runtime::spawn(async move { state.remember_tray_notice().await });
        tell(window.app_handle(), Event::HiddenToTray);
    }
}

/// Goes on with what the X was going to do, once the person said what to do with their room.
pub fn hide_after_asking<R: Runtime>(window: &Window<R>, state: &Arc<App>) -> tauri::Result<()> {
    let tray_ready = window.app_handle().tray_by_id(TRAY_ID).is_some();
    match close_action(&state.core.settings(), tray_ready, false) {
        CloseAction::Hide { first_time } => hide(window, state, first_time),
        // Without a tray nobody could bring it back.
        CloseAction::Close | CloseAction::AskAboutRoom => window.close()?,
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const ES: TrayLabels = TrayLabels {
        open: "Abrir ymd",
        quit: "Salir",
    };
    const EN: TrayLabels = TrayLabels {
        open: "Open ymd",
        quit: "Quit",
    };

    #[test]
    fn the_reason_ymd_cannot_start_is_told_in_the_systems_language() {
        let other = anyhow::anyhow!("disk full").context("creating D:\\ymd");
        assert_eq!(
            cannot_start_text(Some("en-US"), &other),
            "ymd could not start.\n\ncreating D:\\ymd: disk full"
        );
        assert!(cannot_start_text(None, &other).starts_with("ymd no pudo iniciarse."));
    }

    #[test]
    fn labels_follow_the_language_setting() {
        assert_eq!(tray_labels(Language::Es, Some("en-US")), ES);
        assert_eq!(tray_labels(Language::En, Some("es-HN")), EN);
    }

    #[test]
    fn system_language_reads_the_locale_and_falls_back_to_spanish() {
        for en in ["en-US", "en_GB.UTF-8", "EN", "en"] {
            assert_eq!(tray_labels(Language::System, Some(en)), EN, "{en}");
        }
        for es in ["es-ES", "es_HN.UTF-8", "fr-FR", "eng", "", "C"] {
            assert_eq!(tray_labels(Language::System, Some(es)), ES, "{es}");
        }
        assert_eq!(tray_labels(Language::System, None), ES);
    }

    #[test]
    fn close_hides_only_with_the_setting_and_a_tray() {
        let mut s = ymd_core::settings::defaults(Path::new("/v"), Path::new("/a"));
        assert_eq!(
            close_action(&s, true, false),
            CloseAction::Hide { first_time: true }
        );
        assert_eq!(close_action(&s, false, false), CloseAction::Close);
        s.tray_hint_shown = true;
        assert_eq!(
            close_action(&s, true, false),
            CloseAction::Hide { first_time: false }
        );
        s.close_to_tray = false;
        assert_eq!(close_action(&s, true, false), CloseAction::Close);
    }

    /// Hidden, a room would go on spending hours. Where the X quits, ymd ends it.
    #[test]
    fn a_room_is_not_left_open_behind_without_asking() {
        let mut s = ymd_core::settings::defaults(Path::new("/v"), Path::new("/a"));
        assert_eq!(close_action(&s, true, true), CloseAction::AskAboutRoom);
        assert_eq!(close_action(&s, false, true), CloseAction::Close);
        s.close_to_tray = false;
        assert_eq!(close_action(&s, true, true), CloseAction::Close);
    }
}
