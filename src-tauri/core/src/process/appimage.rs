//! What an AppImage sets in the environment is for the programs it carries: its libraries, its
//! GTK and a Python home that has no Python. A program of the system that inherits it may not
//! start: yt-dlp from `apt` or `pip` never does, and on a newer Linux neither does `gio`, which
//! the desktops open links and files with. Whatever ymd starts goes without it.

use crate::paths;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

/// Variables with their new value, or without one.
type Changes = Vec<(OsString, Option<OsString>)>;

/// `None` when ymd does not run from an AppImage.
static CHANGES: LazyLock<Option<Changes>> =
    LazyLock::new(|| Some(changes(std::env::vars_os(), &paths::mount()?)));

/// Those the AppImage sets without naming its folder. What they had before is lost already.
const ITS_OWN: [&str; 5] = [
    "APPIMAGE",
    "ARGV0",
    "OWD",
    "GTK_THEME",
    "PYTHONDONTWRITEBYTECODE",
];

/// Whether ymd runs from an AppImage.
pub fn is_own() -> bool {
    CHANGES.is_some()
}

/// Gives `cmd` the environment that ymd would have without its AppImage.
pub fn leave_out(cmd: &mut Command) {
    let Some(changes) = &*CHANGES else { return };
    for (name, value) in changes {
        match value {
            Some(value) => cmd.env(name, value),
            None => cmd.env_remove(name),
        };
    }
    // ymd runs in the folder of the AppImage: what stays open after it would be left in none.
    let home = std::env::home_dir().filter(|home| home.is_dir());
    cmd.current_dir(home.unwrap_or_else(|| PathBuf::from("/")));
}

/// Opens a file, a folder or a link with the default app of a Linux desktop.
pub fn open(target: impl AsRef<OsStr>) -> std::io::Result<()> {
    let target = target.as_ref();
    super::launch("xdg-open", [target])
        .or_else(|_| super::launch("gio", [OsStr::new("open"), target]))
}

/// What to change in `vars` to take `mount` out of them. The rest of a list stays, without its
/// empty entries: the AppImage leaves one, and a library path takes it for the current folder.
fn changes(vars: impl Iterator<Item = (OsString, OsString)>, mount: &Path) -> Changes {
    let real = mount.canonicalize().ok();
    let is_its = |entry: &PathBuf| {
        entry.starts_with(mount) || real.as_deref().is_some_and(|real| entry.starts_with(real))
    };
    vars.filter_map(|(name, value)| {
        if ITS_OWN.iter().any(|own| name == *own) {
            return Some((name, None));
        }
        let mut entries: Vec<PathBuf> = std::env::split_paths(&value).collect();
        if !entries.iter().any(is_its) {
            return None;
        }
        entries.retain(|entry| !entry.as_os_str().is_empty() && !is_its(entry));
        let rest = std::env::join_paths(entries).ok();
        Some((name, rest.filter(|rest| !rest.is_empty())))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(entries: &[&Path]) -> OsString {
        std::env::join_paths(entries).unwrap()
    }

    fn changed(name: &str, value: &OsStr, mount: &Path) -> Option<Option<OsString>> {
        let vars = [(OsString::from(name), value.to_owned())];
        let mut all = changes(vars.into_iter(), mount);
        assert!(all.len() <= 1);
        all.pop().map(|(changed, value)| {
            assert_eq!(changed, name);
            value
        })
    }

    #[test]
    fn what_names_the_mount_goes_and_the_rest_stays() {
        let root = tempfile::tempdir().unwrap();
        let mount = root.path().join(".mount_ymd");
        let (lib, mine) = (mount.join("usr").join("lib"), root.path().join("mine"));
        let empty = Path::new("");
        for (value, left) in [
            (list(&[&mount]), None),
            (list(&[&lib]), None),
            // As AppRun leaves a variable that was not there before.
            (list(&[&lib, &mount.join("usr").join("lib32"), empty]), None),
            (list(&[&lib, &mine]), Some(list(&[&mine]))),
            (
                list(&[&mine, &lib, empty, root.path()]),
                Some(list(&[&mine, root.path()])),
            ),
        ] {
            assert_eq!(
                changed("SOME_PATH", &value, &mount),
                Some(left),
                "{value:?}"
            );
        }
    }

    #[test]
    fn what_does_not_come_from_the_appimage_is_not_touched() {
        let root = tempfile::tempdir().unwrap();
        let mount = root.path().join(".mount_ymd");
        let similar = root.path().join(".mount_ymd2").join("lib");
        for value in [
            OsString::new(),
            OsString::from("es_HN.UTF-8"),
            list(&[&similar, Path::new("")]),
            list(&[root.path()]),
        ] {
            assert_eq!(changed("SOME_PATH", &value, &mount), None, "{value:?}");
        }
    }

    #[test]
    fn what_the_appimage_sets_by_name_goes_too() {
        for name in ITS_OWN {
            assert_eq!(changed(name, OsStr::new("1"), Path::new("/m")), Some(None));
        }
    }

    /// AppRun names its folder with the links resolved, and `APPDIR` may not: `TMPDIR` can be one.
    #[cfg(unix)]
    #[test]
    fn the_mount_goes_by_both_of_its_names() {
        let root = tempfile::tempdir().unwrap();
        let real = root.path().canonicalize().unwrap().join("real");
        std::fs::create_dir(&real).unwrap();
        let link = root.path().join("tmp");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        for named in [&real, &link] {
            assert_eq!(changed("PYTHONHOME", named.as_os_str(), &link), Some(None));
        }
    }

    /// The whole way, in a process whose environment is the one of an AppImage: it is read once.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_programs_ymd_starts_do_not_get_it() {
        const INSIDE: &str = "YMD_TEST_INSIDE";
        let exe = std::env::current_exe().unwrap();
        let mount = exe.parent().unwrap();
        if std::env::var_os(INSIDE).is_none() {
            let home = tempfile::tempdir().unwrap();
            let test = "process::appimage::tests::the_programs_ymd_starts_do_not_get_it";
            let out = Command::new(&exe)
                .args(["--exact", test])
                .env(INSIDE, "1")
                .env("APPDIR", mount)
                .env("APPIMAGE", "/home/ana/ymd.AppImage")
                .env("PYTHONHOME", mount.join("usr"))
                .env("LD_LIBRARY_PATH", list(&[mount, Path::new("/opt/mine")]))
                .env("HOME", home.path())
                .current_dir(mount)
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"));
            return;
        }
        assert!(is_own());
        let place = super::super::command("pwd").arg("-P").output().await;
        let place = String::from_utf8(place.unwrap().stdout).unwrap();
        let home = std::env::home_dir().unwrap().canonicalize().unwrap();
        assert_eq!(Path::new(place.trim_end()), home);
        let started = super::super::command("env").output().await.unwrap().stdout;
        let asked = super::super::stdout_within(Command::new("env"), super::super::QUERY_TIMEOUT);
        for out in [started, asked.unwrap()] {
            let out = String::from_utf8(out).unwrap();
            let has = |line: &str| out.lines().any(|l| l == line);
            assert!(has("YMD_TEST_INSIDE=1"), "{out}");
            assert!(has("LD_LIBRARY_PATH=/opt/mine"), "{out}");
            for gone in ["APPDIR=", "APPIMAGE=", "PYTHONHOME="] {
                assert!(!out.lines().any(|l| l.starts_with(gone)), "{gone} {out}");
            }
        }
    }
}
