//! Spawning external tools consistently: no console window on Windows, own
//! process group on Unix (so a cancel can take ffmpeg down with yt-dlp), and
//! killed when dropped.

use std::ffi::OsStr;
use tokio::process::{Child, Command};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;

/// A `tokio::process::Command` prepared for a background tool.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    cmd.kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        cmd.process_group(0);
    }
    cmd
}

/// Starts a `cmd` made with [`command`] so that everything else goes before it.
pub fn spawn_low(cmd: &mut Command) -> std::io::Result<Child> {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    let child = cmd.spawn()?;
    #[cfg(unix)]
    {
        let pid = child.id().and_then(|pid| i32::try_from(pid).ok());
        let pid = pid.and_then(rustix::process::Pid::from_raw);
        if pid.is_some() {
            let _ = rustix::process::setpriority_process(pid, 10);
        }
    }
    Ok(child)
}

/// How long the output of a process that already exited may stay open: something it started
/// (FFmpeg, aria2c) can still hold it, and must not keep ymd waiting.
pub const PIPE_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

/// Time limit for the small system queries ymd runs synchronously (`tasklist`, `ps`,
/// `defaults`, `xdg-settings`): a stuck one must not stall the screen that asked.
pub const QUERY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Runs a blocking `cmd` (stdin null, stdout piped, stderr discarded) and returns its stdout
/// when it exits successfully within `timeout`. On timeout the process is killed and `None`
/// comes back.
pub fn stdout_within(
    mut cmd: std::process::Command,
    timeout: std::time::Duration,
) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let left = deadline.saturating_duration_since(std::time::Instant::now());
    let stdout = rx
        .recv_timeout(left.max(std::time::Duration::from_millis(500)))
        .ok()?;
    status.success().then_some(stdout)
}

/// Kill a child and every process it spawned (yt-dlp → ffmpeg / aria2c).
pub async fn kill_tree(child: &mut Child) {
    let Some(pid) = child.id() else {
        return; // already exited
    };
    #[cfg(windows)]
    {
        let _ = command("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .await;
    }
    #[cfg(unix)]
    {
        use rustix::process::{kill_process_group, Pid, Signal};
        // The group `command` created with `process_group(0)`: its id is the child's pid.
        let group = i32::try_from(pid).ok().and_then(Pid::from_raw);
        let signal = |s: Signal| group.map(|g| kill_process_group(g, s));
        let _ = signal(Signal::TERM);
        if tokio::time::timeout(std::time::Duration::from_secs(3), child.wait())
            .await
            .is_err()
        {
            let _ = signal(Signal::KILL);
        }
    }
    let _ = child.kill().await;
    let _ = child.wait().await;
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_low_priority_process_gives_way() {
        let mut child = spawn_low(command("sleep").arg("30")).unwrap();
        let pid = rustix::process::Pid::from_raw(child.id().unwrap() as i32);
        let nice = rustix::process::getpriority_process(pid).unwrap();
        kill_tree(&mut child).await;
        assert_eq!(nice, 10);
    }
}
