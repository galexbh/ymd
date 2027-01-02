// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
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

fn main() {
    // Chromium launches ymd as the cookie-bridge native-messaging host
    // (`ymd chrome-extension://<id>/`): read one message, reply and exit, with no window.
    if let Some(code) = ymd_lib::maybe_run_native_host() {
        std::process::exit(code);
    }
    // yt-dlp calls back into this executable through `--netrc-cmd`; answer and exit before
    // any window is created.
    if let Some(code) = ymd_lib::maybe_run_netrc_helper() {
        std::process::exit(code);
    }
    // The uninstaller, or the window before it closed: remove everything and exit.
    if let Some(code) = ymd_lib::remove::maybe_remove_everything() {
        std::process::exit(code);
    }
    ymd_lib::run()
}
