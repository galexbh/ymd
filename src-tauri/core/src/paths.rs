//! Filesystem layout. Owner: deps agent (A).
//!
//! - bin dir: Windows `%LOCALAPPDATA%\ymd\bin` (falls back to `<data dir>/bin`),
//!   macOS `~/Library/Application Support/<id>/bin`, Linux `$XDG_DATA_HOME/<id>/bin`;
//!   overridable from settings.
//! - data dir: history db, download archive, auth/cookies.txt, karaoke, characters, venues,
//!   tmp, logs.
//! - config dir: settings.json.

mod home;

pub use home::{hide, home, without_home};

use std::path::{Path, PathBuf};

/// The name of ymd for the system, and of its folders.
pub const IDENTIFIER: &str = "com.ymd.app";

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub bin_dir: PathBuf,
    pub data_dir: PathBuf,
    pub config_dir: PathBuf,
}

/// Renames `file` to `<file>.bak-<time>`: what ymd cannot read is not lost when it writes a new
/// one. Returns the new path.
pub fn set_aside(file: &Path) -> std::io::Result<PathBuf> {
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S%3f");
    let mut aside = file.as_os_str().to_owned();
    aside.push(format!(".bak-{stamp}"));
    let aside = PathBuf::from(aside);
    std::fs::rename(file, &aside)?;
    Ok(aside)
}

impl AppPaths {
    pub const SETTINGS: &str = "settings.json";
    pub const CATALOG: &str = "history.sqlite3";

    pub fn new(data_dir: PathBuf, config_dir: PathBuf, bin_override: Option<&str>) -> Self {
        let bin_dir = match bin_override.map(str::trim).filter(|s| !s.is_empty()) {
            Some(custom) => PathBuf::from(custom),
            None => default_bin_dir(&data_dir),
        };
        Self {
            bin_dir,
            data_dir,
            config_dir,
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join(Self::SETTINGS)
    }
    pub fn history_db(&self) -> PathBuf {
        self.data_dir.join(Self::CATALOG)
    }
    pub fn archive_file(&self) -> PathBuf {
        self.data_dir.join("download-archive.txt")
    }
    pub fn auth_dir(&self) -> PathBuf {
        self.data_dir.join("auth")
    }
    pub fn cookies_file(&self) -> PathBuf {
        self.auth_dir().join("cookies.txt")
    }
    pub fn tmp_dir(&self) -> PathBuf {
        self.data_dir.join("tmp")
    }
    /// A folder for each song of Karaoke, with its sound.
    pub fn songs_dir(&self) -> PathBuf {
        self.data_dir.join("karaoke")
    }
    /// The characters of Karaoke that were downloaded.
    pub fn characters_dir(&self) -> PathBuf {
        self.data_dir.join("characters")
    }
    /// The stages of Karaoke that were downloaded.
    pub fn venues_dir(&self) -> PathBuf {
        self.data_dir.join("venues")
    }
    /// Local JSON-lines logs (`ymd.YYYY-MM-DD.jsonl`), never sent anywhere.
    pub fn logs_dir(&self) -> PathBuf {
        logs_dir(&self.data_dir)
    }
    /// Executable path for a managed tool inside the bin dir (adds `.exe` on Windows).
    pub fn bin(&self, name: &str) -> PathBuf {
        self.bin_dir.join(exe_name(name))
    }
}

/// The file that starts ymd again once this process is gone, for what outlives it: the manifests
/// the browsers keep.
///
/// An AppImage runs from a folder in `/tmp` that goes away when it closes, and names its own file in
/// `APPIMAGE` and that folder in `APPDIR`. Whatever it opens inherits both, so they only count when
/// `exe` is inside that folder: an installed ymd opened from the AppImage of a terminal or a browser
/// must not hand the cookies to that program.
pub fn program(exe: PathBuf, appimage: Option<PathBuf>, appdir: Option<PathBuf>) -> PathBuf {
    match (appimage, appdir) {
        (Some(file), Some(mount))
            if file.is_absolute() && file.is_file() && is_inside(&exe, &mount) =>
        {
            file
        }
        _ => exe,
    }
}

/// [`program`] for the ymd that is running. What only has to work while it does, such as the
/// `--netrc-cmd` helper, takes `current_exe`: it starts faster.
pub fn current_program() -> std::io::Result<PathBuf> {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    Ok(program(
        std::env::current_exe()?,
        var("APPIMAGE"),
        var("APPDIR"),
    ))
}

/// The folder of the AppImage that ymd runs from, which goes away when it closes.
pub fn mount() -> Option<PathBuf> {
    let mount = PathBuf::from(std::env::var_os("APPDIR")?);
    is_inside(&std::env::current_exe().ok()?, &mount).then_some(mount)
}

/// Whether `file` is somewhere under `dir`, with the links of both resolved. An empty or relative
/// `dir` holds nothing.
pub fn is_inside(file: &Path, dir: &Path) -> bool {
    dir.is_absolute()
        && match (file.canonicalize(), dir.canonicalize()) {
            (Ok(file), Ok(dir)) => file.starts_with(dir),
            _ => false,
        }
}

/// What a drive answers when asked whether it is there. One that refuses is: in a company, the
/// root of a shared one is often closed, and only some of its folders can be read.
pub(crate) fn is_on(answer: std::io::Result<bool>) -> bool {
    answer.unwrap_or_else(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
}

/// The folder that is only there while the drive holding `path` is connected: `D:\` or
/// `\\server\share\` on Windows, the mount folder of a removable drive on macOS and Linux.
pub(crate) fn drive_of(path: &Path) -> &Path {
    // Where they are mounted, and how many folders below it name the drive.
    const MOUNTS: [(&str, usize); 4] = [
        ("/Volumes", 1),
        ("/run/media", 2),
        ("/media", 2),
        ("/mnt", 1),
    ];
    MOUNTS
        .iter()
        .find_map(|(base, names)| {
            let below = path.strip_prefix(base).ok()?.components().count();
            path.ancestors().nth(below.saturating_sub(*names))
        })
        .or_else(|| path.ancestors().last())
        .unwrap_or(path)
}

/// `<data dir>/logs`; also used by the helper modes, which have no `AppPaths`.
pub fn logs_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("logs")
}

/// Platform default bin dir. On Windows this is `%LOCALAPPDATA%\ymd\bin`.
pub fn default_bin_dir(data_dir: &Path) -> PathBuf {
    bin_dir_for(cfg!(windows), std::env::var_os("LOCALAPPDATA"), data_dir)
}

/// Pure form of [`default_bin_dir`] so every platform's rule is testable on any host.
pub(crate) fn bin_dir_for(
    windows: bool,
    local_app_data: Option<std::ffi::OsString>,
    data_dir: &Path,
) -> PathBuf {
    if windows {
        if let Some(base) = local_app_data.filter(|v| !v.is_empty()) {
            return PathBuf::from(base).join("ymd").join("bin");
        }
    }
    data_dir.join("bin")
}

pub fn exe_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_uses_localappdata() {
        let data = Path::new("/data/com.ymd.app");
        let dir = bin_dir_for(true, Some(r"C:\Users\me\AppData\Local".into()), data);
        assert_eq!(
            dir,
            PathBuf::from(r"C:\Users\me\AppData\Local")
                .join("ymd")
                .join("bin")
        );
    }

    #[test]
    fn windows_without_localappdata_falls_back_to_data_dir() {
        let data = Path::new("/data/com.ymd.app");
        assert_eq!(bin_dir_for(true, None, data), data.join("bin"));
        assert_eq!(bin_dir_for(true, Some("".into()), data), data.join("bin"));
    }

    #[test]
    fn unix_uses_data_dir_even_if_localappdata_is_set() {
        let data = Path::new("/home/me/.local/share/com.ymd.app");
        assert_eq!(
            bin_dir_for(false, Some("/ignored".into()), data),
            data.join("bin")
        );
    }

    #[test]
    fn default_bin_dir_matches_platform_rule() {
        let data = Path::new("data-root");
        let expected = bin_dir_for(cfg!(windows), std::env::var_os("LOCALAPPDATA"), data);
        assert_eq!(default_bin_dir(data), expected);
        if cfg!(windows) {
            if let Some(lad) = std::env::var_os("LOCALAPPDATA") {
                assert_eq!(
                    default_bin_dir(data),
                    PathBuf::from(lad).join("ymd").join("bin")
                );
            }
        } else {
            assert_eq!(default_bin_dir(data), data.join("bin"));
        }
    }

    #[test]
    fn override_wins_and_blank_override_is_ignored() {
        let p = AppPaths::new("d".into(), "c".into(), Some("  custom/bin "));
        assert_eq!(p.bin_dir, PathBuf::from("custom/bin"));
        let p = AppPaths::new("d".into(), "c".into(), Some("   "));
        assert_eq!(p.bin_dir, default_bin_dir(Path::new("d")));
        let p = AppPaths::new("d".into(), "c".into(), None);
        assert_eq!(p.bin_dir, default_bin_dir(Path::new("d")));
    }

    #[test]
    fn derived_paths() {
        let p = AppPaths::new("d".into(), "c".into(), Some("b"));
        assert_eq!(p.settings_file(), Path::new("c").join("settings.json"));
        assert_eq!(
            p.cookies_file(),
            Path::new("d").join("auth").join("cookies.txt")
        );
        assert_eq!(p.bin("yt-dlp"), Path::new("b").join(exe_name("yt-dlp")));
        assert_eq!(p.logs_dir(), Path::new("d").join("logs"));
        // Apart from the songs: what is left over there is deleted.
        assert_eq!(p.characters_dir(), Path::new("d").join("characters"));
        assert_eq!(p.venues_dir(), Path::new("d").join("venues"));
        assert_eq!(exe_name("x").ends_with(".exe"), cfg!(windows));
    }

    /// A mounted AppImage: the file, the folder it runs from and the program inside.
    fn mounted(root: &Path, name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let file = root.join(format!("{name}.AppImage"));
        let mount = root.join(format!(".mount_{name}"));
        let exe = mount.join("usr").join("bin").join(name);
        std::fs::create_dir_all(mount.join("usr").join("bin")).unwrap();
        std::fs::write(&file, b"").unwrap();
        std::fs::write(&exe, b"").unwrap();
        (file, mount, exe)
    }

    #[test]
    fn an_appimage_is_started_again_from_its_own_file() {
        let root = tempfile::tempdir().unwrap();
        let (file, mount, exe) = mounted(root.path(), "ymd");
        assert_eq!(program(exe, Some(file.clone()), Some(mount)), file);
    }

    #[test]
    fn an_installed_ymd_ignores_the_appimage_that_opened_it() {
        let root = tempfile::tempdir().unwrap();
        let (file, mount, _) = mounted(root.path(), "terminal");
        let exe = root.path().join("ymd");
        std::fs::write(&exe, b"").unwrap();
        assert_eq!(program(exe.clone(), Some(file), Some(mount)), exe);
    }

    #[test]
    fn a_folder_that_only_begins_like_the_mount_is_another_one() {
        let root = tempfile::tempdir().unwrap();
        let (file, _, exe) = mounted(root.path(), "ymd");
        let similar = root.path().join(".mount_y");
        std::fs::create_dir(&similar).unwrap();
        assert_eq!(program(exe.clone(), Some(file), Some(similar)), exe);
    }

    #[test]
    fn without_an_appimage_that_exists_ymd_is_the_program() {
        let root = tempfile::tempdir().unwrap();
        let (file, mount, exe) = mounted(root.path(), "ymd");
        let mount = Some(mount);
        for appimage in [
            None,
            Some(PathBuf::new()),
            Some(PathBuf::from("ymd.AppImage")),
            Some(root.path().join("moved.AppImage")),
            // A folder is not a program.
            Some(root.path().to_path_buf()),
        ] {
            assert_eq!(program(exe.clone(), appimage, mount.clone()), exe);
        }
        for appdir in [None, Some(PathBuf::new()), Some(root.path().join("gone"))] {
            assert_eq!(program(exe.clone(), Some(file.clone()), appdir), exe);
        }
    }

    /// `current_exe` has no links left in it, and `APPDIR` may: `TMPDIR` can be one.
    #[cfg(unix)]
    #[test]
    fn the_mount_can_be_reached_through_a_link() {
        let root = tempfile::tempdir().unwrap();
        let real = root.path().join("real");
        std::fs::create_dir(&real).unwrap();
        let (file, _, exe) = mounted(&real, "ymd");
        let link = root.path().join("tmp");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let mount = link.join(".mount_ymd");
        assert_eq!(program(exe, Some(file.clone()), Some(mount)), file);
    }

    #[test]
    fn drive_of_removable_mounts_and_the_root() {
        for (path, drive) in [
            ("/Volumes/USB/videos/a.mp4", "/Volumes/USB"),
            ("/run/media/me/USB/a.mp4", "/run/media/me/USB"),
            ("/media/me/USB/videos/a.mp4", "/media/me/USB"),
            ("/mnt/nas/a.mp4", "/mnt/nas"),
            ("/home/me/Videos/a.mp4", "/"),
        ] {
            assert_eq!(drive_of(Path::new(path)), Path::new(drive), "{path}");
        }
    }

    #[test]
    fn a_drive_that_refuses_is_connected() {
        use std::io::ErrorKind::{NotFound, PermissionDenied, TimedOut};
        assert!(is_on(Ok(true)) && is_on(Err(PermissionDenied.into())));
        assert!(!is_on(Ok(false)) && !is_on(Err(NotFound.into())) && !is_on(Err(TimedOut.into())));
    }

    #[cfg(windows)]
    #[test]
    fn drive_of_windows_letters_and_shares() {
        for (path, drive) in [
            (r"D:\Videos\a.mp4", r"D:\"),
            (r"\\nas\media\Videos\a.mp4", r"\\nas\media\"),
        ] {
            assert_eq!(drive_of(Path::new(path)), Path::new(drive), "{path}");
        }
    }
}
