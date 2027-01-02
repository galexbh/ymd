#![deny(unsafe_code)]
#![deny(clippy::dbg_macro, clippy::undocumented_unsafe_blocks)]
#![cfg_attr(
    not(test),
    deny(
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented,
        clippy::unwrap_used
    )
)]

pub mod commands;
pub mod remove;
pub mod shell;
pub mod tray;

use crate::shell::TauriShell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::Manager;
use ymd_core::app::{remove_all, App, Event, Folders};
use ymd_core::auth::keychain::OsKeychain;
use ymd_core::auth::vault::SystemVault;
pub use ymd_core::paths::IDENTIFIER;
use ymd_core::{auth, diagnostics, lock, open_url, paths};

/// What ymd was launched with. An argument that isn't Unicode must not end the process.
fn arguments() -> Vec<String> {
    std::env::args_os()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

/// Runs `ymd --netrc-helper <extractor>` and returns its exit code, or `None` for a normal launch.
pub fn maybe_run_netrc_helper() -> Option<i32> {
    let args = arguments();
    if args.get(1).map(String::as_str) != Some(auth::netrc::HELPER_FLAG) {
        return None;
    }
    // No logging here: stdout is yt-dlp's answer channel and the helper must stay minimal.
    // The helper has no Tauri context: resolve the same data dir Tauri would use.
    let Some(data_dir) = helper_data_dir() else {
        eprintln!("{NO_DATA_DIR}");
        return Some(1);
    };
    let _open = match enter_to_answer(&data_dir) {
        Ok(open) => open,
        Err(code) => return Some(code),
    };
    let accounts = accounts(&data_dir, Arc::default());
    Some(auth::netrc::helper_main(&args[1..], &accounts))
}

/// Holds the folder of ymd while it answers ([`lock`]), if that can be done: a disk that cannot hold
/// files is no reason to stay silent. When ymd is being removed there is no answer, only the code to
/// exit with, and nothing is written.
fn enter_to_answer(data_dir: &Path) -> Result<Option<lock::Open>, i32> {
    match lock::enter_if_there(data_dir) {
        Ok(Some(open)) => Ok(Some(open)),
        Ok(None) => {
            eprintln!("ymd: it is being removed");
            Err(1)
        }
        Err(_) => Ok(None),
    }
}

/// The accounts of the keychain. The helper has to find the ones the window saved.
fn accounts(data_dir: &Path, vault: Arc<SystemVault>) -> OsKeychain {
    OsKeychain {
        vault,
        index_file: data_dir.join("auth").join("accounts.json"),
    }
}

/// Runs the cookie-bridge native-messaging host when a Chromium browser launched ymd as
/// `ymd chrome-extension://<id>/ ...`; returns its exit code, or `None` for a normal launch.
pub fn maybe_run_native_host() -> Option<i32> {
    let args = arguments();
    if !args
        .get(1)
        .is_some_and(|a| a.starts_with("chrome-extension://"))
    {
        return None;
    }
    let Some(data_dir) = test_data_dir().or_else(helper_data_dir) else {
        eprintln!("{NO_DATA_DIR}");
        return Some(1);
    };
    let _open = match enter_to_answer(&data_dir) {
        Ok(open) => open,
        Err(code) => return Some(code),
    };
    // File-only logs (stdout is the native-messaging channel), and only for an allowed
    // caller: a rejected origin writes nothing at all.
    if args
        .get(1)
        .is_some_and(|o| auth::native_host::is_allowed_origin(o))
    {
        diagnostics::logging::init_file_only(&paths::logs_dir(&data_dir));
    }
    Some(auth::native_host::host_main(
        &args[1..],
        &data_dir,
        std::io::stdin().lock(),
        std::io::stdout().lock(),
    ))
}

/// `YMD_DATA_DIR`, for the integration tests (tests/native_host.rs). A released ymd ignores it.
fn test_data_dir() -> Option<PathBuf> {
    if !cfg!(any(debug_assertions, feature = "test-support")) {
        return None;
    }
    std::env::var_os("YMD_DATA_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The app data dir Tauri would resolve (`%APPDATA%\com.ymd.app` and equivalents), for the
/// helper modes that run without a Tauri context.
fn helper_data_dir() -> Option<PathBuf> {
    data_dir_from(IDENTIFIER, |name| std::env::var_os(name))
}

/// [`helper_data_dir`] of the program called `identifier`, from the variables `var` gives. `None`
/// when none of them names an absolute folder: a relative one would put the cookies wherever the
/// browser happened to start ymd.
fn data_dir_from(
    identifier: &str,
    var: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    let folder = |name| var(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let base = if cfg!(windows) {
        folder("APPDATA")
    } else if cfg!(target_os = "macos") {
        folder("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        folder("XDG_DATA_HOME").or_else(|| folder("HOME").map(|h| h.join(".local/share")))
    };
    base.map(|b| b.join(identifier))
}

const NO_DATA_DIR: &str = "ymd: cannot tell where its data folder is";

/// Tauri's setup hook. An error returned from here would close ymd without a word, so what stops
/// it from starting is told in a dialog.
fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    if let Err(e) = start(app) {
        log::error!("ymd cannot start: {e:#}");
        tell_and_quit(app.handle(), &e);
    }
    Ok(())
}

fn tell_and_quit(app: &tauri::AppHandle, why: &anyhow::Error) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    // The window is there already, with nothing behind it that could answer.
    for window in app.webview_windows().values() {
        let _ = window.hide();
    }
    let text = tray::cannot_start_text(tauri_plugin_os::locale().as_deref(), why);
    let handle = app.clone();
    app.dialog()
        .message(text)
        .title("ymd")
        .kind(MessageDialogKind::Error)
        .show(move |_| handle.exit(1));
}

fn start(tauri: &mut tauri::App) -> anyhow::Result<()> {
    let handle = tauri.handle().clone();
    let path = tauri.path();
    let data = path.app_data_dir()?;
    let folders = Folders {
        config: path.app_config_dir()?,
        videos: path.video_dir().unwrap_or_else(|_| data.join("Videos")),
        music: path.audio_dir().unwrap_or_else(|_| data.join("Music")),
        data,
    };

    // Local logs first, so everything below is recorded. Old files go before the new one opens.
    let logs_dir = paths::logs_dir(&folders.data);
    diagnostics::retention::prune(&logs_dir);
    if let Some(guard) = diagnostics::logging::init_app(&logs_dir) {
        // Flushed on `RunEvent::Exit` (Tauri never drops managed state).
        tauri.manage(guard);
    }
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH,
        "ymd started"
    );

    let vault = Arc::new(SystemVault::default());
    let keychain = Arc::new(accounts(&folders.data, Arc::clone(&vault)));
    let shell = Arc::new(TauriShell(handle.clone()));
    let state = App::open(folders, shell, keychain, vault)?;
    tauri.manage(Arc::clone(&state));
    tray::create(&handle, state.core.settings().language);
    if cfg!(windows) {
        remove_all::forget_old_installers();
    }

    // «Descargar con ymd» on a cold start: the browser link came in this process's argv.
    if let Some(url) = open_url::parse_open_url_arg(&arguments()) {
        tauri.state::<open_url::PendingUrl>().set(url);
    }

    // Cookie bridge: (re)register the native-messaging host so it points at this ymd, which the
    // browser starts later, when this one may be closed. And the extension this ymd brings, for a
    // browser that loads it from its folder.
    let bridge_paths = state.core.paths();
    std::thread::spawn(move || {
        match paths::current_program() {
            Ok(exe) => {
                let targets = auth::native_registry::register(&bridge_paths.data_dir, &exe);
                let n = targets.iter().filter(|t| t.registered).count();
                log::info!("cookie bridge: host registered for {n} browser(s)");
            }
            Err(e) => log::warn!("cookie bridge: cannot resolve the executable: {e}"),
        }
        commands::auth::extension_folder(&handle, &bridge_paths);
    });

    tauri::async_runtime::spawn(async move { state.keep_up() });
    Ok(())
}

/// What the build knows of ymd. In one place: each one brings the whole interface.
fn context() -> tauri::Context {
    tauri::generate_context!()
}

/// Holds the folder of ymd for as long as this one is open ([`lock`]), before anything is written in
/// it.
fn enter(identifier: &str) -> Option<lock::Open> {
    let data_dir = data_dir_from(identifier, |name| std::env::var_os(name))?;
    match lock::enter(&data_dir) {
        Ok(Some(open)) => Some(open),
        Ok(None) => remove::tell_it_is_being_removed(),
        Err(e) => {
            // ymd opens all the same. Whoever removes it sees that it is running by other means.
            eprintln!("ymd: its folder cannot be held: {e}");
            None
        }
    }
}

pub fn run() {
    let context = context();
    // Until the process ends.
    let _open = enter(&context.config().identifier);
    let app = tauri::Builder::default()
        // Before the plugin below: another `ymd` can hand over its link while this one starts.
        .manage(open_url::PendingUrl::default())
        .manage(shell::FullScreen::default())
        // First: a second `ymd` (e.g. `ymd --open-url` from the cookie-bridge host) hands its
        // argv to this one and exits.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(url) = open_url::parse_open_url_arg(&argv) {
                app.state::<open_url::PendingUrl>().set(url);
                shell::tell(app, Event::OpenUrl);
            }
            shell::focus_main(app);
        }))
        // The links of the interface go through `open_link`.
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(setup)
        .on_window_event(tray::on_window_event)
        .on_window_event(shell::on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::deps::deps_report,
            commands::deps::deps_install,
            commands::deps::translator_install,
            commands::deps::separator_install,
            commands::deps::deps_cancel,
            commands::deps::deps_remove,
            commands::deps::deps_install_recommended,
            commands::jobs::probe,
            commands::jobs::enqueue,
            commands::jobs::jobs_list,
            commands::jobs::job_cancel,
            commands::jobs::job_retry,
            commands::jobs::job_remove,
            commands::jobs::jobs_clear_finished,
            commands::jobs::jobs_next_seq,
            commands::jobs::queue_schedule,
            commands::jobs::queue_schedule_get,
            commands::jobs::jobs_pause,
            commands::jobs::jobs_pending,
            commands::jobs::jobs_resume,
            commands::jobs::jobs_discard_pending,
            commands::open::open_item,
            commands::open::open_link,
            commands::history::history_query,
            commands::history::history_delete,
            commands::history::history_clear,
            commands::history::history_missing,
            commands::history::history_clear_missing,
            commands::history::history_owned,
            commands::history::albums_list,
            commands::history::album_create,
            commands::history::album_rename,
            commands::history::album_delete,
            commands::history::album_items_change,
            commands::history::albums_of,
            commands::history::files_add,
            commands::history::files_add_dropped,
            commands::history::files_forget_dropped,
            commands::transcribe::transcript_start,
            commands::transcribe::transcript_resolve,
            commands::transcribe::transcript_cancel,
            commands::transcribe::transcripts_list,
            commands::separate::separation_options,
            commands::separate::separation_start,
            commands::separate::separation_resolve,
            commands::separate::separation_cancel,
            commands::separate::separations_list,
            commands::karaoke::karaoke_songs,
            commands::karaoke::karaoke_options,
            commands::karaoke::karaoke_find,
            commands::karaoke::karaoke_prepare,
            commands::karaoke::karaoke_cancel,
            commands::karaoke::karaoke_preps,
            commands::karaoke::karaoke_install,
            commands::karaoke::karaoke_lyrics,
            commands::karaoke::karaoke_save_lyrics,
            commands::karaoke::karaoke_paste_lyrics,
            commands::karaoke::karaoke_remove,
            commands::karaoke::karaoke_set_key,
            commands::karaoke::karaoke_notes,
            commands::karaoke::karaoke_pulse,
            commands::karaoke::karaoke_devices,
            commands::karaoke::karaoke_check,
            commands::karaoke::karaoke_sing,
            commands::karaoke::karaoke_order,
            commands::karaoke::full_screen,
            commands::karaoke::karaoke_characters,
            commands::karaoke::karaoke_character_sheet,
            commands::karaoke::karaoke_gallery,
            commands::karaoke::karaoke_character_get,
            commands::karaoke::karaoke_character_remove,
            commands::karaoke::karaoke_character_template,
            commands::karaoke::karaoke_character_try,
            commands::karaoke::karaoke_character_send,
            commands::karaoke::karaoke_character_report,
            commands::karaoke::karaoke_included,
            commands::karaoke::karaoke_venues,
            commands::karaoke::karaoke_venue_sheet,
            commands::karaoke::karaoke_venue_gallery,
            commands::karaoke::karaoke_venue_small,
            commands::karaoke::karaoke_venue_get,
            commands::karaoke::karaoke_venue_remove,
            commands::karaoke::karaoke_venue_template,
            commands::karaoke::karaoke_venue_try,
            commands::karaoke::karaoke_venue_send,
            commands::karaoke::karaoke_venue_report,
            commands::telegram::telegram_status,
            commands::telegram::telegram_look_for_key,
            commands::telegram::telegram_set_key,
            commands::telegram::telegram_set_api,
            commands::telegram::telegram_forget_api,
            commands::telegram::telegram_link,
            commands::telegram::telegram_stop_linking,
            commands::telegram::telegram_listen,
            commands::telegram::telegram_off,
            commands::telegram::telegram_send,
            commands::telegram::telegram_cancel_send,
            commands::telegram::telegram_sends,
            commands::rooms::room_server,
            commands::rooms::room_server_make,
            commands::rooms::room_server_paste,
            commands::rooms::room_server_remove,
            commands::rooms::room_server_cancel,
            commands::rooms::room_server_forget_permission,
            commands::rooms::room,
            commands::rooms::room_open,
            commands::rooms::room_read,
            commands::rooms::room_join,
            commands::rooms::room_leave,
            commands::rooms::hide_window,
            commands::rooms::room_admit,
            commands::rooms::room_refuse,
            commands::rooms::room_put_out,
            commands::rooms::room_renew,
            commands::rooms::room_song,
            commands::rooms::room_turns,
            commands::rooms::room_start,
            commands::rooms::room_stop,
            commands::rooms::room_skip,
            commands::rooms::room_pass,
            commands::rooms::room_listen,
            commands::rooms::room_me,
            commands::rooms::room_get_song,
            commands::rooms::room_sheet,
            commands::rooms::room_sing,
            commands::rooms::room_mute,
            commands::settings::settings_get,
            commands::settings::settings_set,
            commands::settings::take_pending_url,
            commands::auth::browsers_detect,
            commands::auth::cookies_info,
            commands::auth::cookies_clear,
            commands::auth::cookies_test,
            commands::auth::credentials_list,
            commands::auth::credentials_set,
            commands::auth::credentials_delete,
            commands::auth::extension_status,
            commands::auth::extension_open_page,
            commands::diagnostics::diagnostics_export,
            commands::remove::removal_preview,
            commands::remove::remove_everything,
        ])
        .build(context);
    let app = match app {
        Ok(app) => app,
        Err(e) => {
            log::error!("ymd cannot start: {e}");
            eprintln!("ymd cannot start: {e}");
            std::process::exit(1);
        }
    };
    app.run(|app, event| {
        match &event {
            // «Salir» in the tray (`app.exit(0)`) or the last window closing: kill the
            // downloads now, but keep their `.part` files and rows so they can be resumed.
            tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit => {
                if let Some(state) = app.try_state::<Arc<App>>() {
                    tauri::async_runtime::block_on(state.shutdown());
                }
                if matches!(event, tauri::RunEvent::Exit) {
                    tracing::info!("ymd exiting");
                    if let Some(guard) = app.try_state::<diagnostics::logging::LogGuard>() {
                        guard.flush();
                    }
                }
            }
            // macOS: clicking the Dock icon brings back a window hidden to the menu bar.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => shell::focus_main(app),
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn data_dir_is_never_relative() {
        let root = if cfg!(windows) { "C:\\data" } else { "/data" };
        let all = |_: &str| Some(OsString::from(root));
        let dir = data_dir_from(IDENTIFIER, all).unwrap();
        assert!(dir.starts_with(root) && dir.ends_with(IDENTIFIER));
        let none = |var: fn(&str) -> Option<OsString>| data_dir_from(IDENTIFIER, var).is_none();
        assert!(none(|_| None));
        assert!(none(|_| Some(OsString::new())));
        assert!(none(|_| Some("data".into())));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_relative_xdg_data_home_is_ignored() {
        let dir = data_dir_from(IDENTIFIER, |name| match name {
            "XDG_DATA_HOME" => Some("data".into()),
            _ => Some("/home/me".into()),
        });
        let expected = std::path::Path::new("/home/me/.local/share").join(IDENTIFIER);
        assert_eq!(dir.as_deref(), Some(expected.as_path()));
    }
}
