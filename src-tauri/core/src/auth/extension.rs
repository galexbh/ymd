//! The ymd Cookies extension as Ajustes shows it: whether it is there, its last sync, and opening
//! the browser to set it up.

use super::{browser_exe, cookies, default_browser, native_host, native_registry};
use crate::model::{Browser, CmdResult, CommandError, ErrorCode, ExtensionStatus, ExtensionSync};
use crate::paths::{self, AppPaths};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// The folder of the extension that comes with ymd, to load it without the store. Of `folders`,
/// the first that has an extension: an empty one (no extension built yet) does not count.
///
/// The browser reads that folder every time it starts, and the one inside an AppImage goes away
/// when ymd closes. From that `mount` it is a copy in ymd's data, made again when ymd brings
/// another one. May block (disk).
pub fn folder(
    data_dir: &Path,
    folders: impl IntoIterator<Item = PathBuf>,
    mount: Option<&Path>,
) -> Option<PathBuf> {
    let mut folders = folders.into_iter();
    let found = folders.find(|d| d.join("manifest.json").is_file())?;
    if !mount.is_some_and(|mount| paths::is_inside(&found, mount)) {
        return Some(found);
    }
    let copy = data_dir.join("extension");
    Some(match keep(&found, &copy) {
        Ok(()) => copy,
        Err(e) => {
            // It works until ymd closes.
            log::warn!("extension: cannot copy it to {}: {e}", copy.display());
            found
        }
    })
}

/// Makes `copy` have the files of `folder`, all of them or none.
fn keep(folder: &Path, copy: &Path) -> io::Result<()> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let mut files = Vec::new();
    read_into(&mut files, folder, Path::new(""))?;
    // The browser may have left something else there.
    let is_there = |(name, bytes): &(PathBuf, Vec<u8>)| {
        std::fs::read(copy.join(name)).is_ok_and(|there| there == *bytes)
    };
    if files.iter().all(is_there) {
        return Ok(());
    }
    let draft = copy.with_extension("new");
    clear(&draft)?;
    for (name, bytes) in &files {
        let file = draft.join(name);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(file, bytes)?;
    }
    clear(copy)?;
    std::fs::rename(&draft, copy)
}

/// Adds every file under `folder/inside`, by its path from `folder`.
fn read_into(files: &mut Vec<(PathBuf, Vec<u8>)>, folder: &Path, inside: &Path) -> io::Result<()> {
    for entry in std::fs::read_dir(folder.join(inside))? {
        let entry = entry?;
        let name = inside.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            read_into(files, folder, &name)?;
        } else {
            let bytes = std::fs::read(entry.path())?;
            files.push((name, bytes));
        }
    }
    Ok(())
}

fn clear(dir: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// State of the cookie bridge: host registration per browser, the extension that comes with ymd
/// (its [`folder`]) and the last sync it delivered. May block (disk, registry).
pub fn status(paths: &AppPaths, extension_dir: Option<PathBuf>) -> ExtensionStatus {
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
    crate::process::launch(&program, &args).map_err(|e| {
        CommandError::new(
            ErrorCode::BinaryMissing,
            format!("{}: {e}", program.display()),
        )
    })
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

    /// Where the ymd in `root` has its extension.
    fn inside(root: &Path) -> PathBuf {
        root.join("usr").join("lib").join("ymd").join("extension")
    }

    /// Puts another version of the extension in `root`.
    fn bring(root: &Path, version: &str, files: &[&str]) -> io::Result<()> {
        let folder = inside(root);
        clear(&folder)?;
        std::fs::create_dir_all(folder.join("chunks"))?;
        for name in files {
            std::fs::write(folder.join(name), version)?;
        }
        let manifest = format!("{{\"version\":\"{version}\"}}");
        std::fs::write(folder.join("manifest.json"), manifest)
    }

    #[test]
    fn an_installed_ymd_gives_its_own_folder() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let at = |name: &str| root.path().join(name);
        bring(&at("opt"), "1.5.0", &["popup.js"])?;
        // A build without the extension yet leaves an empty folder.
        std::fs::create_dir(at("empty"))?;
        std::fs::create_dir(at("mount"))?;
        for mount in [None, Some(at("mount"))] {
            let folders = [at("empty"), inside(&at("opt"))];
            let given = folder(&at("data"), folders, mount.as_deref());
            assert_eq!(given, Some(inside(&at("opt"))));
        }
        assert_eq!(folder(&at("data"), [at("empty")], None), None);
        assert!(!at("data").exists());
        Ok(())
    }

    #[test]
    fn the_folder_of_an_appimage_outlives_it() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let (data, mount) = (root.path().join("data"), root.path().join(".mount_ymd"));
        bring(&mount, "1.5.0", &["popup.js", "chunks/a.js"])?;
        let copy = data.join("extension");
        let given = folder(&data, [inside(&mount)], Some(&mount));
        assert_eq!(given.as_deref(), Some(copy.as_path()));
        std::fs::remove_dir_all(&mount)?;
        let version = native_host::manifest_version(&copy);
        assert_eq!(version.as_deref(), Some("1.5.0"));
        let chunk = copy.join("chunks").join("a.js");
        assert_eq!(std::fs::read_to_string(chunk)?, "1.5.0");
        Ok(())
    }

    #[test]
    fn a_new_ymd_brings_its_extension_to_the_same_folder() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let (data, mount) = (root.path().join("data"), root.path().join(".mount_ymd"));
        let copy = data.join("extension");
        for (version, chunk) in [("1.5.0", "chunks/a.js"), ("1.6.0", "chunks/b.js")] {
            bring(&mount, version, &["popup.js", chunk])?;
            // What an interrupted copy leaves does not get in the way.
            std::fs::create_dir_all(data.join("extension.new").join("chunks"))?;
            let given = folder(&data, [inside(&mount)], Some(&mount));
            assert_eq!(given.as_deref(), Some(copy.as_path()));
        }
        assert_eq!(std::fs::read_to_string(copy.join("popup.js"))?, "1.6.0");
        assert_eq!(std::fs::read_to_string(copy.join("chunks/b.js"))?, "1.6.0");
        assert!(!copy.join("chunks/a.js").exists());
        assert_eq!(std::fs::read_dir(&data)?.count(), 1);
        Ok(())
    }

    #[test]
    fn a_copy_is_only_made_again_when_something_is_missing() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let (data, mount) = (root.path().join("data"), root.path().join(".mount_ymd"));
        bring(&mount, "1.5.0", &["popup.js"])?;
        let copy = data.join("extension");
        let get = || folder(&data, [inside(&mount)], Some(&mount));
        assert_eq!(get().as_deref(), Some(copy.as_path()));
        // What the browser adds there.
        std::fs::write(copy.join("of-the-browser"), "")?;
        get();
        assert!(copy.join("of-the-browser").exists());
        std::fs::remove_file(copy.join("popup.js"))?;
        get();
        assert!(copy.join("popup.js").exists());
        Ok(())
    }

    /// Without room or permission for the copy, the one it brings works until ymd closes.
    #[test]
    fn without_a_copy_there_is_still_a_folder() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let (data, mount) = (root.path().join("data"), root.path().join(".mount_ymd"));
        std::fs::write(&data, "a file, not a folder")?;
        bring(&mount, "1.5.0", &["popup.js"])?;
        let given = folder(&data, [inside(&mount)], Some(&mount));
        assert_eq!(given, Some(inside(&mount)));
        Ok(())
    }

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
