//! A probe that times out takes yt-dlp down before it returns, and one whose yt-dlp leaves a
//! process behind has its answer all the same. The question for the version of a tool takes down
//! what the tool started, too. Own test binary: it sets `FAKE_YTDLP_SCRIPT` for the whole process.
#![cfg(feature = "test-support")]

use std::path::PathBuf;
use std::time::{Duration, Instant};
use ymd_core::deps::version::{self, Probe, Tool};
use ymd_core::deps::Tools;
use ymd_core::model::{ErrorCode, NetworkSettings};
use ymd_core::process::PIPE_GRACE;
use ymd_core::ytdlp::probe;

#[path = "support/child.rs"]
mod child;
#[path = "support/process.rs"]
mod process;
use process::{is_alive, kill};

const FAKE: &str = env!("CARGO_BIN_EXE_fake-ytdlp");
/// Read by the fake yt-dlp, which inherits it.
const SCRIPT: &str = "FAKE_YTDLP_SCRIPT";

fn fake() -> Tools {
    Tools {
        ytdlp: Some(FAKE.into()),
        ..Tools::default()
    }
}

#[test]
fn an_output_that_stays_open_keeps_the_answer() {
    let dir = tempfile::tempdir().unwrap();
    let (script, pid) = (dir.path().join("leave.txt"), dir.path().join("left"));
    let pid = pid.to_string_lossy().into_owned();
    let answer = r#"out {"id": "x", "title": "Still here"}"#;
    std::fs::write(&script, format!("leave {pid}\n{answer}\n")).unwrap();
    let vars = [(SCRIPT, script.as_os_str())];
    child::run_test_with_env("the_answer_does_not_wait_for_who_is_left", &vars);
}

#[tokio::test]
#[ignore = "an_output_that_stays_open_keeps_the_answer runs it with its environment"]
async fn the_answer_does_not_wait_for_who_is_left() {
    let Some(script) = std::env::var_os(SCRIPT).map(PathBuf::from) else {
        return;
    };
    let started = Instant::now();
    let found = probe::probe(
        "https://example.com/v",
        &fake(),
        &NetworkSettings::default(),
        &[],
    )
    .await;
    let waited = started.elapsed();
    let pid = std::fs::read_to_string(script.with_file_name("left")).unwrap();
    let pid: u32 = pid.parse().unwrap();
    assert!(waited >= PIPE_GRACE, "nothing was left behind");
    // On Windows it ends with yt-dlp.
    if cfg!(windows) {
        let gone = || !is_alive(pid);
        let limit = Instant::now() + Duration::from_secs(10);
        while !gone() && Instant::now() < limit {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(gone());
    } else {
        assert!(is_alive(pid));
        kill(pid);
    }
    assert_eq!(found.unwrap().title, "Still here");
    assert!(waited < Duration::from_secs(20), "waited {waited:?} for it");
    println!("{}", child::DONE);
}

#[test]
fn timed_out_probe_kills_ytdlp() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("hang.txt");
    let marker = dir.path().join("pid");
    std::fs::write(
        &script,
        format!("touch {}-{{pid}}\nhang\n", marker.to_string_lossy()),
    )
    .unwrap();
    let vars = [(SCRIPT, script.as_os_str())];
    child::run_test_with_env("hanging_probe_is_killed", &vars);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "timed_out_probe_kills_ytdlp runs it with its environment"]
async fn hanging_probe_is_killed() {
    let Some(script) = std::env::var_os(SCRIPT).map(PathBuf::from) else {
        return;
    };
    let dir = script.parent().unwrap();
    let started = Instant::now();
    let err = probe::probe_with_timeout(
        "https://example.com/v",
        &fake(),
        &NetworkSettings::default(),
        &[],
        Duration::from_millis(1500),
    )
    .await
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::Network);
    assert!(started.elapsed() < Duration::from_secs(20));

    let pid: u32 = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .strip_prefix("pid-")
                .and_then(|p| p.parse().ok())
        })
        .next()
        .expect("the fake started");
    let deadline = Instant::now() + Duration::from_secs(10);
    while is_alive(pid) {
        assert!(Instant::now() < deadline, "yt-dlp {pid} still running");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    println!("{}", child::DONE);
}

#[test]
fn a_version_that_hangs_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (script, pid) = (dir.path().join("hang.txt"), dir.path().join("left"));
    let pid = pid.to_string_lossy().into_owned();
    std::fs::write(&script, format!("leave {pid}\nhang\n")).unwrap();
    let vars = [(SCRIPT, script.as_os_str())];
    child::run_test_with_env("what_a_hanging_version_started_is_killed", &vars);
}

#[tokio::test]
#[ignore = "a_version_that_hangs_leaves_nothing runs it with its environment"]
async fn what_a_hanging_version_started_is_killed() {
    let Some(script) = std::env::var_os(SCRIPT).map(PathBuf::from) else {
        return;
    };
    // The fake always answers `--version`.
    let (exe, args, limit) = (FAKE.as_ref(), ["-h"], Duration::from_millis(1500));
    let found = version::probe_with_timeout(exe, &args, Tool::Ytdlp, limit).await;
    assert!(matches!(found, Probe::Failed(_)), "{found:?}");
    let pid = std::fs::read_to_string(script.with_file_name("left")).unwrap();
    let pid: u32 = pid.parse().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while is_alive(pid) {
        if Instant::now() > deadline {
            kill(pid);
            panic!("what it started is still running");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    println!("{}", child::DONE);
}
