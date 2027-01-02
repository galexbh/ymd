//! The real `ymd --remove-everything`, next to the other ways ymd runs without a window
//! (`docs/specs/desinstalar.md`). `YMD_DATA_DIR` gives it a folder of its own, and a build for tests
//! has its keychain in memory and does not touch the browsers.
#![cfg(feature = "test-support")]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;
use ymd_core::auth::native_host::EXTENSION_ID;
use ymd_core::lock;
use ymd_core::paths::IDENTIFIER;

const YMD: &str = env!("CARGO_BIN_EXE_ymd");

fn ymd(data: &Path, args: &[&str]) -> Command {
    let mut ymd = Command::new(YMD);
    ymd.args(args).env("YMD_DATA_DIR", data);
    // What the password helper looks at.
    for base in ["APPDATA", "HOME", "XDG_DATA_HOME"] {
        ymd.env(base, data.parent().unwrap());
    }
    ymd.stdin(Stdio::null());
    ymd.stdout(Stdio::piped()).stderr(Stdio::piped());
    ymd
}

fn answer(data: &Path, args: &[&str]) -> Output {
    ymd(data, args).output().unwrap()
}

/// The folder of a ymd that was opened once.
fn used(root: &Path) -> PathBuf {
    let data = root.join(IDENTIFIER);
    drop(lock::enter(&data).unwrap().unwrap());
    for file in ["auth/cookies.txt", "karaoke/1/vocals.ogg", "settings.json"] {
        let file = data.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, b"{}").unwrap();
    }
    data
}

/// The browser asks for the cookies, and has not said anything yet.
fn bridge(data: &Path) -> Child {
    let origin = format!("chrome-extension://{EXTENSION_ID}/");
    let mut bridge = ymd(data, &[&origin]);
    bridge.stdin(Stdio::piped()).spawn().unwrap()
}

#[test]
fn it_writes_nothing() {
    let root = tempfile::tempdir().unwrap();
    let data = used(root.path());
    let out = answer(&data, &["--remove-everything"]);
    let said = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(out.stdout.is_empty());
    assert_eq!(said.trim(), "ymd: removed");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

#[test]
fn the_helpers_hold_it_too() {
    let root = tempfile::tempdir().unwrap();
    let data = used(root.path());
    let mut bridge = bridge(&data);
    // It is open once nobody can have the folder alone.
    while lock::alone(&data, Duration::ZERO).unwrap().is_some() {
        std::thread::sleep(Duration::from_millis(20));
    }

    let mut remover = ymd(&data, &["--remove-everything"]).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(remover.try_wait().unwrap().is_none(), "it did not wait");
    assert!(data.join("auth/cookies.txt").exists());

    // The browser goes, and the bridge with it.
    drop(bridge.stdin.take());
    bridge.wait().unwrap();
    assert_eq!(remover.wait().unwrap().code(), Some(0));
    assert!(!data.exists());
}

#[test]
fn it_cannot_start_meanwhile() {
    let root = tempfile::tempdir().unwrap();
    let data = used(root.path());
    let remover = lock::alone(&data, Duration::ZERO).unwrap().unwrap();

    let helper = answer(&data, &["--netrc-helper", "twitch.tv"]);
    assert_eq!(helper.status.code(), Some(1));
    assert!(helper.stdout.is_empty());

    let mut bridge = bridge(&data);
    // It may be gone before it is asked anything.
    let _ = bridge
        .stdin
        .take()
        .unwrap()
        .write_all(&[2, 0, 0, 0, b'{', b'}']);
    let bridge = bridge.wait_with_output().unwrap();
    assert_eq!(bridge.status.code(), Some(1));
    assert!(bridge.stdout.is_empty());
    assert!(!data.join("logs").exists());

    drop(remover);
    let another = answer(&data, &["--remove-everything", "--keep-keys"]);
    assert_eq!(another.status.code(), Some(6));
}

#[test]
fn without_its_folder_nothing_goes() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("anything else");
    std::fs::create_dir(&data).unwrap();
    std::fs::write(data.join("settings.json"), b"{}").unwrap();
    let out = answer(&data, &["--remove-everything"]);
    assert_eq!(out.status.code(), Some(5));
    assert!(data.join("settings.json").exists());
}
