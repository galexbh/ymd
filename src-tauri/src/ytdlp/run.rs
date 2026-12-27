//! Runs yt-dlp, or FFprobe, to its end and hands back what it printed. For the short questions;
//! a download is read line by line as it goes (`jobs::run`).

use crate::model::{CmdResult, CommandError, ErrorCode};
use std::ffi::OsString;
use std::future::Future;
use std::path::Path;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::task::JoinHandle;

pub struct Output {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

/// Runs `exe` for at most `limit`, or until `cancel` ends. Either way whatever it started goes
/// down with it.
pub async fn output(
    exe: &Path,
    args: &[String],
    env: Vec<(OsString, OsString)>,
    limit: Duration,
    cancel: impl Future<Output = ()>,
) -> CmdResult<Output> {
    let mut child = crate::process::command(exe)
        .args(args)
        .envs(env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            let code = match e.kind() {
                std::io::ErrorKind::NotFound => ErrorCode::BinaryMissing,
                std::io::ErrorKind::PermissionDenied => ErrorCode::PermissionDenied,
                _ => return CommandError::unknown(e),
            };
            CommandError::new(code, format!("{}: {e}", exe.display()))
        })?;
    let out_reader = read_all(child.stdout.take());
    let err_reader = read_all(child.stderr.take());
    let ended = tokio::select! {
        ended = tokio::time::timeout(limit, child.wait()) => ended.map_err(|_| {
            let name = exe.file_stem().unwrap_or(exe.as_os_str()).to_string_lossy();
            let detail = format!("{name} did not answer within {}s", limit.as_secs());
            CommandError::new(ErrorCode::Network, detail)
        }),
        () = cancel => Err(CommandError::unknown("canceled")),
    };
    let status = match ended {
        Ok(status) => status.map_err(CommandError::unknown)?,
        Err(e) => {
            // Take down the tool and whatever it started (a dropped handle alone would leave
            // its children running).
            crate::process::kill_tree(&mut child).await;
            out_reader.abort();
            err_reader.abort();
            return Err(e);
        }
    };
    let (stdout, stderr) = tokio::join!(collect(out_reader), collect(err_reader));
    Ok(Output {
        status,
        stdout,
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    })
}

fn read_all(pipe: Option<impl AsyncRead + Send + Unpin + 'static>) -> JoinHandle<Vec<u8>> {
    tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(mut p) = pipe {
            let _ = p.read_to_end(&mut buf).await;
        }
        buf
    })
}

/// The process is gone; a grandchild holding the pipes open must not stall whoever asked.
async fn collect(reader: JoinHandle<Vec<u8>>) -> Vec<u8> {
    match tokio::time::timeout(crate::process::PIPE_GRACE, reader).await {
        Ok(Ok(buf)) => buf,
        _ => Vec::new(),
    }
}
