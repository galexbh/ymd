use super::{blocking, State};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};
use ymd_core::auth::extension;
use ymd_core::model::{
    Browser, BrowserInfo, CmdResult, CommandError, CookieFileInfo, CookieSource, CookieTestResult,
    ExtensionStatus, SiteCredential,
};
use ymd_core::paths::{self, AppPaths};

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
    state.accounts().await
}

#[tauri::command]
pub async fn credentials_set(
    state: State<'_>,
    extractor: String,
    username: String,
    password: String,
) -> CmdResult<Vec<SiteCredential>> {
    state.save_account(extractor, username, password).await
}

#[tauri::command]
pub async fn credentials_delete(
    state: State<'_>,
    extractor: String,
) -> CmdResult<Vec<SiteCredential>> {
    state.delete_account(extractor).await
}

/// Where the extension that comes with ymd is. May block (disk).
pub fn extension_folder(app: &AppHandle, paths: &AppPaths) -> Option<PathBuf> {
    // Dev builds prefer the live `extension/dist`; release uses the bundled copy.
    let live = cfg!(debug_assertions)
        .then(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../extension/dist"));
    let bundled = app.path().resource_dir().ok().map(|r| r.join("extension"));
    let folders = live.into_iter().chain(bundled);
    extension::folder(&paths.data_dir, folders, paths::mount().as_deref())
}

/// State of the cookie bridge, for Ajustes.
#[tauri::command]
pub async fn extension_status(app: AppHandle, state: State<'_>) -> CmdResult<ExtensionStatus> {
    let paths = state.core.paths();
    blocking(move || {
        let folder = extension_folder(&app, &paths);
        CmdResult::Ok(extension::status(&paths, folder))
    })
    .await
}

/// Opens a browser to set the extension up, or its page in the store.
#[tauri::command]
pub async fn extension_open_page(browser: Option<Browser>, store: bool) -> CmdResult<()> {
    extension::open_page(browser, store).await
}
