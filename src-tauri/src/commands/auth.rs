use super::{blocking, State};
use crate::auth::{native_host, native_registry};
use crate::model::{
    Browser, BrowserInfo, CmdResult, CommandError, CookieFileInfo, CookieSource, CookieTestResult,
    ErrorCode, ExtensionStatus, ExtensionSync, SiteCredential,
};
use std::sync::Arc;
use tauri::Manager;

#[tauri::command]
pub async fn browsers_detect() -> CmdResult<Vec<BrowserInfo>> {
    tokio::task::spawn_blocking(crate::auth::browsers::detect)
        .await
        .map_err(CommandError::unknown)
}

#[tauri::command]
pub async fn cookies_info(state: State<'_>) -> CmdResult<Option<CookieFileInfo>> {
    let paths = state.paths();
    blocking(move || Ok::<_, CommandError>(crate::auth::cookies::info(&paths))).await
}

#[tauri::command]
pub async fn cookies_clear(state: State<'_>) -> CmdResult<()> {
    let paths = state.paths();
    blocking(move || crate::auth::cookies::clear(&paths)).await
}

/// Tests a cookie source without saving it.
#[tauri::command]
pub async fn cookies_test(state: State<'_>, source: CookieSource) -> CmdResult<CookieTestResult> {
    let tools = state.tools().await;
    let paths = state.paths();
    // yt-dlp gets a throwaway copy of the jar (deleted when `_jar` drops).
    let (args, _jar) = blocking(move || {
        let helper = crate::state::Core::helper_exe();
        let args = crate::auth::args_for(&source, &paths, false, &helper, None);
        crate::auth::cookies::ephemeral_args(&args, &paths.tmp_dir())
    })
    .await?;
    let settings = state.settings();
    Ok(crate::auth::cookies::test(&tools, &settings.network, &args).await)
}

#[tauri::command]
pub async fn credentials_list(state: State<'_>) -> CmdResult<Vec<SiteCredential>> {
    let keychain = Arc::clone(&state.keychain);
    blocking(move || keychain.list()).await
}

#[tauri::command]
pub async fn credentials_set(
    state: State<'_>,
    extractor: String,
    username: String,
    password: String,
) -> CmdResult<Vec<SiteCredential>> {
    let keychain = Arc::clone(&state.keychain);
    blocking(move || {
        keychain.set(extractor.trim(), username.trim(), &password)?;
        keychain.list()
    })
    .await
}

#[tauri::command]
pub async fn credentials_delete(
    state: State<'_>,
    extractor: String,
) -> CmdResult<Vec<SiteCredential>> {
    let keychain = Arc::clone(&state.keychain);
    blocking(move || {
        keychain.delete(&extractor)?;
        keychain.list()
    })
    .await
}

/// State of the cookie bridge: host registration per browser, bundled extension folder and
/// the last sync the extension delivered. Owner: bridge agent.
#[tauri::command]
pub async fn extension_status(state: State<'_>) -> CmdResult<ExtensionStatus> {
    let paths = state.paths();
    let resource = state.app.path().resource_dir().ok();
    tokio::task::spawn_blocking(move || {
        let dev = cfg!(debug_assertions).then(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap_or(std::path::Path::new("."))
                .join("extension")
                .join("dist")
        });
        // Dev builds prefer the live `extension/dist`; release uses the bundled copy. An empty
        // folder (no extension built yet) does not count.
        let extension_dir = dev
            .into_iter()
            .chain(resource.map(|r| r.join("extension")))
            .find(|d| d.join("manifest.json").is_file());
        let bundled_version = extension_dir
            .as_deref()
            .and_then(native_host::manifest_version);
        let extension_dir = extension_dir.map(|d| d.to_string_lossy().into_owned());
        let manifest = native_registry::manifest_path(&paths.data_dir);
        let last_sync = crate::auth::cookies::info(&paths).and_then(|info| {
            let browser = info.origin.strip_prefix("extension:")?.to_string();
            Some(ExtensionSync {
                at: info.created_at,
                browser,
                cookie_count: info.cookie_count,
                domains: info.domains,
                signed_in: info.signed_in,
                extension_version: crate::auth::cookies::extension_version(&paths),
                from_store: crate::auth::cookies::extension_from_store(&paths),
            })
        });
        let default = crate::auth::default_browser::detect_info();
        ExtensionStatus {
            extension_id: native_host::EXTENSION_ID.to_string(),
            extension_dir,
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
    })
    .await
    .map_err(CommandError::unknown)
}

/// Launches (or focuses) `browser` for the extension setup. Chromium ignores internal pages
/// such as `brave://extensions` passed by another program, so the UI copies that address for
/// the user to paste. `store` opens the extension's Chrome Web Store page in it instead (a web
/// page, which the browser does accept).
#[tauri::command]
/// `browser: None` launches the default browser by its own executable (Chromium forks such as
/// Arc or Yandex have no yt-dlp browser key).
pub async fn extension_open_page(
    state: State<'_>,
    browser: Option<Browser>,
    store: bool,
) -> CmdResult<()> {
    let _ = state;
    let (program, args) = tokio::task::spawn_blocking(move || match browser {
        Some(b) => crate::auth::browser_exe::launch_command(b),
        None => crate::auth::default_browser::detect_info()
            .and_then(|d| d.exe)
            .filter(|p| p.is_file())
            .map(|exe| (exe, Vec::new()))
            .ok_or_else(|| {
                CommandError::new(
                    crate::model::ErrorCode::BinaryMissing,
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

/// Launch arguments for [`extension_open_page`]: the store page goes last (after `open -a App`
/// on macOS), as a fixed URL, never one from the UI.
fn open_page_args(mut args: Vec<String>, store: bool) -> Vec<String> {
    if store {
        args.push(crate::auth::native_host::STORE_LISTING_URL.to_string());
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
                .join("../src/screens/settings/extension.ts"),
        )
        .unwrap();
        assert!(
            ts.contains(&format!("\"{STORE_LISTING_URL}\"")),
            "STORE_URL in extension.ts"
        );
    }
}
