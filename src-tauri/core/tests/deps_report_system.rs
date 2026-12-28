//! `report` / `tools` / `remove` with a tool found on PATH. The test proper runs in a process of
//! its own, with a PATH that holds only that tool.

use ymd_core::deps::manager::DepsManager;
use ymd_core::model::{DepId, DepState, UpdateChannel};
use ymd_core::paths::AppPaths;

#[path = "support/child.rs"]
mod child;

const FAKE: &str = if cfg!(windows) {
    "aria2c.cmd"
} else {
    "aria2c"
};

#[test]
fn system_tools_are_detected_and_never_removed() {
    let dir = tempfile::tempdir().unwrap();
    let sys = dir.path().join("system-bin");
    std::fs::create_dir_all(&sys).unwrap();

    // A fake aria2c that prints a real-looking banner.
    let fake = sys.join(FAKE);
    #[cfg(windows)]
    std::fs::write(&fake, "@echo aria2 version 1.36.0\r\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(&fake, "#!/bin/sh\necho 'aria2 version 1.36.0'\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // Only our directory on PATH (plus the Windows system dir so `.cmd` files can run).
    let mut path_dirs = vec![sys.clone()];
    if cfg!(windows) {
        if let Some(root) = std::env::var_os("SystemRoot") {
            path_dirs.push(std::path::PathBuf::from(root).join("System32"));
        }
    }
    let path = std::env::join_paths(path_dirs).unwrap();
    child::run_test_with_env("with_only_a_system_aria2c", &[("PATH", &path)]);
}

#[tokio::test]
#[ignore = "system_tools_are_detected_and_never_removed runs it with its environment"]
async fn with_only_a_system_aria2c() {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let Some(fake) = std::env::split_paths(&path)
        .next()
        .filter(|dir| dir.ends_with("system-bin"))
        .map(|dir| dir.join(FAKE))
    else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    let paths = AppPaths::new(
        dir.path().join("data"),
        dir.path().join("config"),
        Some(bin.to_str().unwrap()),
    );
    let mgr = DepsManager::with_api_base(paths, UpdateChannel::Stable, "http://127.0.0.1:9".into());

    let report = mgr.report(false).await.unwrap();
    let aria = report.deps.iter().find(|d| d.id == DepId::Aria2c).unwrap();
    assert_eq!(aria.state, DepState::System, "{aria:?}");
    assert_eq!(aria.version.as_deref(), Some("1.36.0"), "{aria:?}");
    assert!(aria.path.as_deref().unwrap().contains("system-bin"));
    assert!(!aria.verified);

    let ytdlp = report.deps.iter().find(|d| d.id == DepId::Ytdlp).unwrap();
    if !cfg!(target_os = "macos") {
        // macOS also looks in Homebrew dirs, which may hold a real yt-dlp.
        assert_eq!(ytdlp.state, DepState::Missing);
        assert!(ytdlp.path.is_none() && ytdlp.version.is_none());
    }
    assert!(ytdlp.can_install);

    let tools = mgr.tools().await;
    assert_eq!(tools.aria2c.as_deref(), Some(fake.as_path()));

    // A managed copy wins over the system one.
    std::fs::create_dir_all(&bin).unwrap();
    let managed = mgr.paths.bin("aria2c");
    std::fs::write(&managed, b"managed").unwrap();
    assert_eq!(mgr.tools().await.aria2c.as_deref(), Some(managed.as_path()));
    let report = mgr.report(false).await.unwrap();
    let aria = report.deps.iter().find(|d| d.id == DepId::Aria2c).unwrap();
    assert_eq!(aria.state, DepState::Installed);

    // `remove` takes the managed copy and leaves the system one alone.
    mgr.remove(DepId::Aria2c).await.unwrap();
    assert!(!managed.exists());
    assert!(fake.exists());
    assert_eq!(tools.aria2c.as_deref(), Some(fake.as_path()));
    println!("{}", child::DONE);
}
