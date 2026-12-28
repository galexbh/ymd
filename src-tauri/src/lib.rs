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

pub mod addon;
pub mod auth;
pub mod commands;
pub mod deps;
pub mod diagnostics;
pub mod history;
pub mod jobs;
pub mod model;
pub mod open_url;
pub mod paths;
pub mod process;
pub mod separate;
pub mod settings;
pub mod state;
pub mod telegram;
pub mod timers;
pub mod transcribe;
pub mod tray;
pub mod ytdlp;

use crate::auth::keychain::OsKeychain;
use crate::history::History;
use crate::paths::AppPaths;
use crate::state::{AppState, Core};
use anyhow::Context;
use std::sync::Arc;
use tauri::Manager;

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
    let store = OsKeychain {
        index_file: data_dir.join("auth").join("accounts.json"),
    };
    Some(auth::netrc::helper_main(&args[1..], &store))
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
fn test_data_dir() -> Option<std::path::PathBuf> {
    if !cfg!(any(debug_assertions, feature = "test-support")) {
        return None;
    }
    std::env::var_os("YMD_DATA_DIR")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
}

/// The app data dir Tauri would resolve (`%APPDATA%\com.ymd.app` and equivalents), for the
/// helper modes that run without a Tauri context.
fn helper_data_dir() -> Option<std::path::PathBuf> {
    data_dir_from(|name| std::env::var_os(name))
}

/// [`helper_data_dir`] from the variables `var` gives. `None` when none of them names an absolute
/// folder: a relative one would put the cookies wherever the browser happened to start ymd.
fn data_dir_from(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
    let folder = |name| {
        var(name)
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        folder("APPDATA")
    } else if cfg!(target_os = "macos") {
        folder("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        folder("XDG_DATA_HOME").or_else(|| folder("HOME").map(|h| h.join(".local/share")))
    };
    base.map(|b| b.join(IDENTIFIER))
}

const NO_DATA_DIR: &str = "ymd: cannot tell where its data folder is";

pub const IDENTIFIER: &str = "com.ymd.app";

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

fn start(app: &mut tauri::App) -> anyhow::Result<()> {
    let handle = app.handle().clone();
    let path = app.path();
    let data_dir = path.app_data_dir()?;
    let config_dir = path.app_config_dir()?;
    let video_dir = path.video_dir().unwrap_or_else(|_| data_dir.join("Videos"));
    let audio_dir = path.audio_dir().unwrap_or_else(|_| data_dir.join("Music"));

    // Local logs first, so everything below is recorded. Old files go before the new one opens.
    let logs_dir = paths::logs_dir(&data_dir);
    diagnostics::retention::prune_logs(
        &logs_dir,
        std::time::SystemTime::now(),
        diagnostics::retention::max_age(),
        diagnostics::retention::LOG_MAX_BYTES,
    );
    if let Some(guard) = diagnostics::logging::init_app(&logs_dir) {
        // Flushed on `RunEvent::Exit` (Tauri never drops managed state).
        app.manage(guard);
    }
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH,
        "ymd started"
    );

    let defaults = settings::defaults(&video_dir, &audio_dir);
    let settings = settings::load(&config_dir.join("settings.json"), defaults);
    let paths = AppPaths::new(data_dir, config_dir, settings.bin_dir.as_deref());
    // It can be on a drive that isn't there now. The tools show as missing then, and another
    // folder can be chosen. A network drive takes seconds to say so, and nothing here needs it.
    let bin_dir = paths.bin_dir.clone();
    std::thread::spawn(move || {
        if let Err(e) = std::fs::create_dir_all(&bin_dir) {
            log::warn!("tools: cannot use the folder {}: {e}", bin_dir.display());
        }
    });
    for dir in [
        &paths.data_dir,
        &paths.config_dir,
        &paths.tmp_dir(),
        &paths.auth_dir(),
    ] {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    // Plain cookie copies outlive their job only after a crash; none may stay on disk.
    let swept = auth::cookies::sweep_stale_copies(&paths.tmp_dir());
    if swept > 0 {
        log::info!("removed {swept} left-over cookie copies");
    }
    // Temp files of an interrupted cookie sync (a native host killed mid-write).
    let swept = auth::cookies::sweep_auth_temps(&paths);
    if swept > 0 {
        log::info!("removed {swept} left-over cookie temp files");
    }

    let history = Arc::new(History::open_or_begin_again(&paths.history_db())?);
    // Downloads nobody resumed for weeks: forget the row and delete the partial files.
    let cutoff = chrono::Utc::now() - chrono::Duration::days(history::PENDING_MAX_AGE_DAYS);
    match history.pending_expire(cutoff) {
        Ok(expired) => {
            for id in &expired {
                jobs::discard_tmp(&paths.tmp_dir(), id);
            }
            if !expired.is_empty() {
                log::info!(
                    "forgot {} unfinished downloads older than 14 days",
                    expired.len()
                );
            }
        }
        Err(e) => log::warn!("pending jobs: cannot expire old ones: {e:#}"),
    }
    // Job dirs survive only for downloads that can still be resumed (nothing auto-starts:
    // the Cola screen offers them). Any other `tmp/<uuid>` is left over from a crash.
    match history.pending_list() {
        Ok(rows) => {
            let keep = rows.into_iter().map(|p| p.id).collect();
            let orphans = jobs::sweep_orphan_tmp(&paths.tmp_dir(), || keep);
            if orphans > 0 {
                log::info!("removed {orphans} left-over job folders");
            }
        }
        // Any of them could be one that can still be resumed.
        Err(e) => log::warn!("pending jobs: cannot read them, nothing is cleaned up: {e:#}"),
    }
    let keychain = Arc::new(OsKeychain {
        index_file: paths.auth_dir().join("accounts.json"),
    });

    let language = settings.language;
    let state = Arc::new(AppState::new(Core::new(
        handle.clone(),
        paths,
        settings,
        history,
        keychain,
    )));
    app.manage(state.clone());
    tray::create(&handle, language);

    // «Descargar con ymd» on a cold start: the browser link came in this process's argv.
    if let Some(url) = open_url::parse_open_url_arg(&arguments()) {
        app.state::<open_url::PendingUrl>().set(url);
    }

    // Cookie bridge: (re)register the native-messaging host so it points at this ymd, which the
    // browser starts later, when this one may be closed.
    let bridge_paths = state.core.paths();
    std::thread::spawn(move || match paths::current_program() {
        Ok(exe) => {
            let targets = auth::native_registry::register(&bridge_paths.data_dir, &exe);
            let n = targets.iter().filter(|t| t.registered).count();
            log::info!("cookie bridge: host registered for {n} browser(s)");
        }
        Err(e) => log::warn!("cookie bridge: cannot resolve the executable: {e}"),
    });

    // Log retention: daily, by the wall clock (startup already pruned).
    timers::spawn_periodic(timers::DAY, timers::DAILY_TICK, false, move || {
        let logs_dir = logs_dir.clone();
        async move {
            let prune = move || {
                diagnostics::retention::prune_logs(
                    &logs_dir,
                    std::time::SystemTime::now(),
                    diagnostics::retention::max_age(),
                    diagnostics::retention::LOG_MAX_BYTES,
                )
            };
            if let Ok(removed) = tokio::task::spawn_blocking(prune).await {
                tracing::info!(removed, "old log files pruned");
            }
        }
    });

    // yt-dlp auto-update: on startup, then once a day by the wall clock.
    let update_state = state.clone();
    timers::spawn_periodic(timers::DAY, timers::DAILY_TICK, true, move || {
        commands::deps::auto_update(handle.clone(), update_state.clone())
    });

    // Temporary files (job dirs a Windows handle kept, crash leftovers, cookie copies): a tray
    // session can last for weeks, so they are swept every 30 minutes too.
    timers::spawn_periodic(timers::SWEEP_PERIOD, timers::SWEEP_TICK, false, move || {
        let state = state.clone();
        async move {
            let result = tokio::task::spawn_blocking(move || sweep_temporaries(&state)).await;
            if let Ok((dirs, copies)) = result {
                if dirs + copies > 0 {
                    log::info!(
                        "periodic sweep: removed {dirs} job folders, {copies} cookie copies"
                    );
                }
            }
        }
    });
    Ok(())
}

/// One periodic clean-up of `tmp/`: dirs of no active or resumable job and no transcript,
/// separation or file for Telegram under way, and cookie copies no probe, cookie test or running job can still be using.
fn sweep_temporaries(state: &AppState) -> (usize, usize) {
    let tmp = state.core.paths().tmp_dir();
    let dirs = state
        .jobs
        .sweep_tmp(|| match state.core.history.pending_list() {
            Ok(rows) => rows
                .into_iter()
                .map(|p| p.id)
                .chain(state.transcripts.ids())
                .chain(state.separations.ids())
                .chain(state.telegram.ids())
                .collect(),
            // Unknown rows: keep every job dir this time.
            Err(_) => std::fs::read_dir(&tmp)
                .map(|it| {
                    it.flatten()
                        .filter_map(|e| {
                            model::JobId::try_parse(&e.file_name().to_string_lossy()).ok()
                        })
                        .collect()
                })
                .unwrap_or_default(),
        });
    let copies = auth::cookies::sweep_stale_copies_while_running(
        &state.core.paths().tmp_dir(),
        auth::cookies::STALE_COPY_AGE,
        &state.jobs.active_ids(),
    );
    (dirs, copies)
}

pub fn run() {
    let app = tauri::Builder::default()
        // Before the plugin below: another `ymd` can hand over its link while this one starts.
        .manage(open_url::PendingUrl::default())
        // First: a second `ymd` (e.g. `ymd --open-url` from the cookie-bridge host) hands its
        // argv to this one and exits.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            use tauri::Emitter;
            if let Some(url) = open_url::parse_open_url_arg(&argv) {
                app.state::<open_url::PendingUrl>().set(url);
                let _ = app.emit(model::EVT_OPEN_URL, ());
            }
            open_url::focus_main(app);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(setup)
        .on_window_event(tray::on_window_event)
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
            commands::history::history_query,
            commands::history::history_delete,
            commands::history::history_clear,
            commands::history::history_missing,
            commands::history::history_clear_missing,
            commands::history::history_owned,
            commands::transcribe::transcript_start,
            commands::transcribe::transcript_resolve,
            commands::transcribe::transcript_cancel,
            commands::transcribe::transcripts_list,
            commands::separate::separation_options,
            commands::separate::separation_start,
            commands::separate::separation_resolve,
            commands::separate::separation_cancel,
            commands::separate::separations_list,
            commands::telegram::telegram_status,
            commands::telegram::telegram_look_for_key,
            commands::telegram::telegram_set_key,
            commands::telegram::telegram_link,
            commands::telegram::telegram_stop_linking,
            commands::telegram::telegram_off,
            commands::telegram::telegram_send,
            commands::telegram::telegram_cancel_send,
            commands::telegram::telegram_sends,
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
        ])
        .build(tauri::generate_context!());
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
                if let Some(state) = app.try_state::<Arc<AppState>>() {
                    tauri::async_runtime::block_on(async {
                        tokio::join!(
                            state.jobs.shutdown(),
                            state.transcripts.shutdown(),
                            state.separations.shutdown(),
                            state.telegram.shutdown()
                        )
                    });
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
            tauri::RunEvent::Reopen { .. } => open_url::focus_main(app),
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
        let dir = data_dir_from(all).unwrap();
        assert!(dir.starts_with(root) && dir.ends_with(IDENTIFIER));
        assert_eq!(data_dir_from(|_| None), None);
        assert_eq!(data_dir_from(|_| Some(OsString::new())), None);
        assert_eq!(data_dir_from(|_| Some("data".into())), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_relative_xdg_data_home_is_ignored() {
        let dir = data_dir_from(|name| match name {
            "XDG_DATA_HOME" => Some("data".into()),
            _ => Some("/home/me".into()),
        });
        let expected = std::path::Path::new("/home/me/.local/share").join(IDENTIFIER);
        assert_eq!(dir.as_deref(), Some(expected.as_path()));
    }
}
