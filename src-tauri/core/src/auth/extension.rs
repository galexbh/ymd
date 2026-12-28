//! The ymd Cookies extension as Ajustes shows it: whether it is there, its last sync, and opening
//! the browser to set it up.

use super::{browser_exe, cookies, default_browser, native_host, native_registry};
use crate::model::{Browser, CmdResult, CommandError, ErrorCode, ExtensionStatus, ExtensionSync};
use crate::paths::AppPaths;
use std::path::PathBuf;

/// State of the cookie bridge: host registration per browser, the extension that comes with ymd
/// and the last sync it delivered. Of `folders`, the first that has an extension: an empty one (no
/// extension built yet) does not count. May block (disk, registry).
pub fn status(paths: &AppPaths, folders: impl IntoIterator<Item = PathBuf>) -> ExtensionStatus {
    let mut folders = folders.into_iter();
    let extension_dir = folders.find(|d| d.join("manifest.json").is_file());
    let bundled_version = extension_dir
        .as_deref()
        .and_then(native_host::manifest_version);
    let manifest = native_registry::manifest_path(&paths.data_dir);
    let last_sync = cookies::info(paths).and_then(|info| {
        let browser = info.origin.strip_prefix("extension:")?.to_string();
        Some(ExtensionSync {
            at: info.created_at,
            browser,
            cookie_count: info.cookie_count,
            domains: info.domains,
            signed_in: info.signed_in,
            extension_version: cookies::extension_version(paths),
            from_store: cookies::extension_from_store(paths),
        })
    });
    let default = default_browser::detect_info();
    ExtensionStatus {
        extension_id: native_host::EXTENSION_ID.to_string(),
        extension_dir: extension_dir.map(|d| d.to_string_lossy().into_owned()),
        bundled_version,
        host_manifest: manifest
            .is_file()
            .then(|| manifest.to_string_lossy().into_owned()),
        targets: native_registry::status(&paths.data_dir),
        last_sync,
        default_browser: default.as_ref().and_then(|d| d.browser),
        default_browser_name: default.as_ref().map(|d| d.name.clone()),
        default_browser_chromium: default.as_ref().is_some_and(|d| d.chromium),
    }
}

/// Launches (or focuses) `browser` for the extension setup. Chromium ignores internal pages
/// such as `brave://extensions` passed by another program, so the UI copies that address for
/// the user to paste. `store` opens the extension's Chrome Web Store page in it instead (a web
/// page, which the browser does accept).
/// `browser: None` launches the default browser by its own executable (Chromium forks such as
/// Arc or Yandex have no yt-dlp browser key).
pub async fn open_page(browser: Option<Browser>, store: bool) -> CmdResult<()> {
    let (program, args) = tokio::task::spawn_blocking(move || match browser {
        Some(b) => browser_exe::launch_command(b),
        None => default_browser::detect_info()
            .and_then(|d| d.exe)
            .filter(|p| p.is_file())
            .map(|exe| (exe, Vec::new()))
            .ok_or_else(|| {
                CommandError::new(
                    ErrorCode::BinaryMissing,
                    "could not find the default browser executable",
                )
            }),
    })
    .await
    .map_err(CommandError::unknown)??;
    let args = open_page_args(args, store);
    let mut cmd = crate::process::command(&program);
    // The browser must outlive this call (and ymd).
    cmd.kill_on_drop(false)
        .args(&args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut child = cmd.spawn().map_err(|e| {
        CommandError::new(
            ErrorCode::BinaryMissing,
            format!("{}: {e}", program.display()),
        )
    })?;
    // Reap it whenever it exits.
    tokio::spawn(async move {
        let _ = child.wait().await;
    });
    Ok(())
}

/// Launch arguments for [`open_page`]: the store page goes last (after `open -a App`
/// on macOS), as a fixed URL, never one from the UI.
fn open_page_args(mut args: Vec<String>, store: bool) -> Vec<String> {
    if store {
        args.push(native_host::STORE_LISTING_URL.to_string());
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::native_host::{STORE_EXTENSION_ID, STORE_LISTING_URL};

    #[test]
    fn store_page_goes_last() {
        assert_eq!(open_page_args(Vec::new(), false), Vec::<String>::new());
        assert_eq!(open_page_args(Vec::new(), true), [STORE_LISTING_URL]);
        let mac = vec!["-a".to_string(), "Brave Browser".to_string()];
        assert_eq!(open_page_args(mac.clone(), false), mac);
        assert_eq!(
            open_page_args(mac, true),
            ["-a", "Brave Browser", STORE_LISTING_URL]
        );
    }

    /// The store page is the published item, and the UI shows the same address.
    #[test]
    fn store_url_matches_the_item_and_the_ui() {
        assert!(STORE_LISTING_URL.starts_with("https://chromewebstore.google.com/detail/"));
        assert!(STORE_LISTING_URL.ends_with(&format!("/{STORE_EXTENSION_ID}")));
        let ts = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../src/screens/settings/extension.ts"),
        )
        .unwrap();
        assert!(
            ts.contains(&format!("\"{STORE_LISTING_URL}\"")),
            "STORE_URL in extension.ts"
        );
    }
}
