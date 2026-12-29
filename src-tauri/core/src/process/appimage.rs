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

/// Opens a file or a folder with the default app of a Linux desktop.
pub fn open_path(path: impl AsRef<Path>) -> std::io::Result<()> {
    // Once `xdg-open` runs, nobody hears that there is nothing there.
    path.as_ref().metadata()?;
    open(path.as_ref().as_os_str())
}

/// Opens a web page with the default browser of a Linux desktop.
pub fn open_page(address: &str) -> std::io::Result<()> {
    open(OsStr::new(address))
}

fn open(target: &OsStr) -> std::io::Result<()> {
    super::launch("xdg-open", [target])
        .or_else(|_| super::launch("gio", [OsStr::new("open"), target]))
}

/// What to change in `vars` to take `mount` out of them. The rest of a list stays, without its
/// empty entries: the AppImage leaves one, and a library path takes it for the current folder.
fn changes(vars: impl Iterator<Item = (OsString, OsString)>, mount: &Path) -> Changes {
    // Without it, the name in `APPDIR` is the only one there is to look for.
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
        // It only fails for an entry with a separator, and these come from splitting by it.
        let rest = std::env::join_paths(entries).ok();
        Some((name, rest.filter(|rest| !rest.is_empty())))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env::{join_paths, JoinPathsError};

    fn list(entries: &[&Path]) -> Result<OsString, JoinPathsError> {
        join_paths(entries)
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
    fn what_names_the_mount_goes_and_the_rest_stays() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let mount = root.path().join(".mount_ymd");
        let (lib, mine) = (mount.join("usr").join("lib"), root.path().join("mine"));
        let lib32 = mount.join("usr").join("lib32");
        let empty = Path::new("");
        for (value, left) in [
            (list(&[&mount])?, None),
            (list(&[&lib])?, None),
            // As AppRun leaves a variable that was not there before.
            (list(&[&lib, &lib32, empty])?, None),
            (list(&[&lib, &mine])?, Some(list(&[&mine])?)),
            (
                list(&[&mine, &lib, empty, root.path()])?,
                Some(list(&[&mine, root.path()])?),
            ),
        ] {
            let now = changed("SOME_PATH", &value, &mount);
            assert_eq!(now, Some(left), "{value:?}");
        }
        Ok(())
    }

    #[test]
    fn what_does_not_come_from_the_appimage_is_not_touched() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let mount = root.path().join(".mount_ymd");
        let similar = root.path().join(".mount_ymd2").join("lib");
        for value in [
            OsString::new(),
            OsString::from("es_HN.UTF-8"),
            list(&[&similar, Path::new("")])?,
            list(&[root.path()])?,
        ] {
            assert_eq!(changed("SOME_PATH", &value, &mount), None, "{value:?}");
        }
        Ok(())
    }

    #[test]
    fn what_the_appimage_sets_by_name_goes_too() {
        for name in ITS_OWN {
            assert_eq!(changed(name, OsStr::new("1"), Path::new("/m")), Some(None));
        }
    }

    #[test]
    fn a_file_that_is_not_there_is_told() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let told = open_path(root.path().join("moved.mp4")).map_err(|e| e.kind());
        assert_eq!(told, Err(std::io::ErrorKind::NotFound));
        Ok(())
    }

    /// AppRun names its folder with the links resolved, and `APPDIR` may not: `TMPDIR` can be one.
    #[cfg(unix)]
    #[test]
    fn the_mount_goes_by_both_of_its_names() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let real = root.path().canonicalize()?.join("real");
        std::fs::create_dir(&real)?;
        let link = root.path().join("tmp");
        std::os::unix::fs::symlink(&real, &link)?;
        for named in [&real, &link] {
            assert_eq!(changed("PYTHONHOME", named.as_os_str(), &link), Some(None));
        }
        Ok(())
    }

    /// The whole way, in a process whose environment is the one of an AppImage: it is read once.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_programs_ymd_starts_do_not_get_it() -> anyhow::Result<()> {
        use crate::process::{command, stdout_within, QUERY_TIMEOUT};
        use anyhow::Context;

        const INSIDE: &str = "YMD_TEST_INSIDE";
        let exe = std::env::current_exe()?;
        let mount = exe.parent().context("the tests are in no folder")?;
        if std::env::var_os(INSIDE).is_none() {
            let home = tempfile::tempdir()?;
            let test = "process::appimage::tests::the_programs_ymd_starts_do_not_get_it";
            let out = tokio::process::Command::new(&exe)
                .args(["--exact", test])
                .env(INSIDE, "1")
                .env("APPDIR", mount)
                .env("APPIMAGE", "/home/ana/ymd.AppImage")
                .env("PYTHONHOME", mount.join("usr"))
                .env("LD_LIBRARY_PATH", list(&[mount, Path::new("/opt/mine")])?)
                .env("HOME", home.path())
                .current_dir(mount)
                .output()
                .await?;
            assert!(out.status.success(), "{out:?}");
            assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"));
            return Ok(());
        }
        assert!(is_own());
        let place = String::from_utf8(command("pwd").arg("-P").output().await?.stdout)?;
        let home = std::env::home_dir().context("no home")?.canonicalize()?;
        assert_eq!(Path::new(place.trim_end()), home);
        let started = command("env").output().await?.stdout;
        let ask = || stdout_within(Command::new("env"), QUERY_TIMEOUT);
        let asked = tokio::task::spawn_blocking(ask).await?;
        let asked = asked.context("no answer")?;
        for out in [started, asked] {
            let out = String::from_utf8(out)?;
            let has = |line: &str| out.lines().any(|l| l == line);
            assert!(has("YMD_TEST_INSIDE=1"), "{out}");
            assert!(has("LD_LIBRARY_PATH=/opt/mine"), "{out}");
            for gone in ["APPDIR=", "APPIMAGE=", "PYTHONHOME="] {
                assert!(!out.lines().any(|l| l.starts_with(gone)), "{gone} {out}");
            }
        }
        Ok(())
    }
}
