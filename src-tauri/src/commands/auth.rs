use super::{blocking, State};
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Manager};
use ymd_core::auth::extension;
use ymd_core::model::{
    Browser, BrowserInfo, CmdResult, CommandError, CookieFileInfo, CookieSource, CookieTestResult,
    ExtensionStatus, SiteCredential,
};

#[tauri::command]
pub async fn browsers_detect() -> CmdResult<Vec<BrowserInfo>> {
    tokio::task::spawn_blocking(ymd_core::auth::browsers::detect)
        .await
        .map_err(CommandError::unknown)
}

#[tauri::command]
pub async fn cookies_info(state: State<'_>) -> CmdResult<Option<CookieFileInfo>> {
    let paths = state.core.paths();
    blocking(move || Ok::<_, CommandError>(ymd_core::auth::cookies::info(&paths))).await
}

#[tauri::command]
pub async fn cookies_clear(state: State<'_>) -> CmdResult<()> {
    let paths = state.core.paths();
    blocking(move || ymd_core::auth::cookies::clear(&paths)).await
}

/// Tests a cookie source without saving it.
#[tauri::command]
pub async fn cookies_test(state: State<'_>, source: CookieSource) -> CmdResult<CookieTestResult> {
    state.test_cookies(source).await
}

#[tauri::command]
pub async fn credentials_list(state: State<'_>) -> CmdResult<Vec<SiteCredential>> {
    let keychain = Arc::clone(&state.core.keychain);
    blocking(move || keychain.list()).await
}

#[tauri::command]
pub async fn credentials_set(
    state: State<'_>,
    extractor: String,
    username: String,
    password: String,
) -> CmdResult<Vec<SiteCredential>> {
    let keychain = Arc::clone(&state.core.keychain);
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
    let keychain = Arc::clone(&state.core.keychain);
    blocking(move || {
        keychain.delete(&extractor)?;
        keychain.list()
    })
    .await
}

/// State of the cookie bridge, for Ajustes.
#[tauri::command]
pub async fn extension_status(app: AppHandle, state: State<'_>) -> CmdResult<ExtensionStatus> {
    // Dev builds prefer the live `extension/dist`; release uses the bundled copy.
    let live = cfg!(debug_assertions)
        .then(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../extension/dist"));
    let bundled = app.path().resource_dir().ok().map(|r| r.join("extension"));
    let paths = state.core.paths();
    blocking(move || CmdResult::Ok(extension::status(&paths, live.into_iter().chain(bundled))))
        .await
}

/// Opens a browser to set the extension up, or its page in the store.
#[tauri::command]
pub async fn extension_open_page(browser: Option<Browser>, store: bool) -> CmdResult<()> {
    extension::open_page(browser, store).await
}
