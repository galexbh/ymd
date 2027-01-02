//! What ymd ends, it ends whole: also what was only starting then.

use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use ymd_core::process;

/// yt-dlp starts FFmpeg when it likes, also while ymd is ending it.
#[tokio::test(flavor = "multi_thread")]
async fn what_starts_meanwhile_ends_too() {
    for wait in [0, 60, 200] {
        let mut command = process::command(env!("CARGO_BIN_EXE_fake-ytdlp"));
        command
            .env("FAKE_YTDLP_SCENARIO", "breed")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut program = process::spawn(&mut command).unwrap();
        let mut out = program.stdout.take().unwrap();
        tokio::time::sleep(Duration::from_millis(wait)).await;
        program.kill().await;
        // It closes when nobody who could write there is left.
        let mut said = Vec::new();
        let closed = tokio::time::timeout(Duration::from_secs(10), out.read_to_end(&mut said));
        assert!(closed.await.is_ok(), "something still runs, {wait} ms");
    }
}
