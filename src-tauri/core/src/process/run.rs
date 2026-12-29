//! Runs yt-dlp, or one of FFmpeg's programs, to its end and hands back what it printed. A download
//! is read line by line as it goes (`jobs::run`).

use crate::model::{CommandError, ErrorCode};
use std::ffi::OsString;
use std::future::Future;
use std::io;
use std::path::Path;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};

/// The most ymd keeps of what a program prints, on each of its two outputs. A playlist with tens
/// of thousands of videos takes some tens of megabytes; without a limit, one that never stops
/// printing would take all the memory.
const OUTPUT_MAX: usize = 128 * 1024 * 1024;

pub struct Output {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

/// Why there is no output. As a [`CommandError`], it speaks of yt-dlp.
#[derive(Debug, thiserror::Error)]
pub enum Failure {
    #[error("{0}: {1}")]
    Start(String, #[source] io::Error),
    #[error("{0} did not answer within {secs}s", secs = .1.as_secs())]
    Slow(String, Duration),
    #[error("{0} printed too much")]
    TooMuch(String),
    #[error("canceled")]
    Canceled,
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl From<Failure> for CommandError {
    fn from(failure: Failure) -> Self {
        let code = match &failure {
            Failure::Start(_, e) => match e.kind() {
                io::ErrorKind::NotFound => ErrorCode::BinaryMissing,
                io::ErrorKind::PermissionDenied => ErrorCode::PermissionDenied,
                _ => ErrorCode::Unknown,
            },
            // What it waits for is the site.
            Failure::Slow(..) => ErrorCode::Network,
            Failure::TooMuch(_) | Failure::Canceled | Failure::Io(_) => ErrorCode::Unknown,
        };
        Self::new(code, failure.to_string())
    }
}

/// Runs `exe` for at most `limit`, or until `cancel` ends. When it does not get to its end,
/// whatever it started goes down with it.
pub async fn output(
    exe: &Path,
    args: &[String],
    env: Vec<(OsString, OsString)>,
    limit: Duration,
    cancel: impl Future<Output = ()>,
) -> Result<Output, Failure> {
    let mut command = crate::process::command(exe);
    let child = piped(command.args(args).envs(env)).spawn();
    end_of(exe, child, limit, cancel, |_| {}).await
}

/// The same in `dir` for a work of minutes, which leaves everything else on the computer go first.
/// `heard` gets all it has printed so far, each time there is more.
pub async fn work(
    exe: &Path,
    args: &[String],
    dir: &Path,
    limit: Duration,
    cancel: impl Future<Output = ()>,
    heard: impl FnMut(&[u8]),
) -> Result<Output, Failure> {
    let mut command = crate::process::command(exe);
    let child = crate::process::spawn_low(piped(command.args(args).current_dir(dir)));
    end_of(exe, child, limit, cancel, heard).await
}

fn piped(command: &mut Command) -> &mut Command {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
}

async fn end_of(
    exe: &Path,
    child: io::Result<Child>,
    limit: Duration,
    cancel: impl Future<Output = ()>,
    heard: impl FnMut(&[u8]),
) -> Result<Output, Failure> {
    let name = || {
        let name = exe.file_stem().unwrap_or(exe.as_os_str());
        name.to_string_lossy().into_owned()
    };
    let mut child = child.map_err(|e| Failure::Start(exe.display().to_string(), e))?;
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let ended = {
        let reading = async {
            tokio::try_join!(
                read_all(out, &mut stdout, OUTPUT_MAX, heard),
                read_all(err, &mut stderr, OUTPUT_MAX, |_| {})
            )
        };
        tokio::pin!(reading);
        let mut read = false;
        let running = async {
            loop {
                tokio::select! {
                    status = child.wait() => return Ok(status?),
                    done = &mut reading, if !read => {
                        done.map_err(|e| e.of(name()))?;
                        read = true;
                    }
                }
            }
        };
        let ended = tokio::select! {
            ended = tokio::time::timeout(limit, running) => {
                ended.unwrap_or_else(|_| Err(Failure::Slow(name(), limit)))
            }
            () = cancel => Err(Failure::Canceled),
        };
        // The program is gone and what it printed is here or on its way. Something it started
        // can still hold its outputs open, and must not stall whoever asked.
        match ended {
            Ok(status) if !read => {
                match tokio::time::timeout(crate::process::PIPE_GRACE, reading).await {
                    Ok(Err(e)) => Err(e.of(name())),
                    Ok(Ok(_)) | Err(_) => Ok(status),
                }
            }
            ended => ended,
        }
    };
    match ended {
        Ok(status) => Ok(Output {
            status,
            stdout,
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        }),
        Err(e) => {
            // A dropped handle alone would leave its children running.
            crate::process::kill_tree(&mut child).await;
            Err(e)
        }
    }
}

/// Why an output could not be read.
#[derive(Debug)]
enum Unread {
    TooMuch,
    Io(io::Error),
}

impl Unread {
    fn of(self, program: String) -> Failure {
        match self {
            Self::TooMuch => Failure::TooMuch(program),
            Self::Io(e) => Failure::Io(e),
        }
    }
}

/// Reads `pipe` to its end. Left halfway, `buf` has everything that came until then. `heard` gets it
/// each time there is more.
async fn read_all(
    pipe: Option<impl AsyncRead + Unpin>,
    buf: &mut Vec<u8>,
    most: usize,
    mut heard: impl FnMut(&[u8]),
) -> Result<(), Unread> {
    let Some(mut pipe) = pipe else {
        return Ok(());
    };
    while pipe.read_buf(buf).await.map_err(Unread::Io)? > 0 {
        if buf.len() > most {
            return Err(Unread::TooMuch);
        }
        heard(buf);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_output_without_end_is_left() {
        let mut buf = Vec::new();
        let read = read_all(Some(tokio::io::repeat(b'x')), &mut buf, 100_000, |_| {}).await;
        assert!(matches!(read, Err(Unread::TooMuch)));
        assert!(buf.len() < 1_000_000, "{}", buf.len());

        let (mut buf, mut heard) = (Vec::new(), Vec::new());
        let pipe = (&b"exa"[..]).chain(&b"ctly"[..]);
        let read = read_all(Some(pipe), &mut buf, 7, |so_far| {
            heard.push(so_far.to_vec())
        });
        read.await.unwrap();
        assert_eq!(buf, b"exactly");
        assert_eq!(heard, [&b"exa"[..], b"exactly"]);
    }

    #[test]
    fn each_failure_says_what_it_is() {
        let start = |kind: io::ErrorKind| Failure::Start("yt-dlp".into(), kind.into());
        for (failure, code) in [
            (start(io::ErrorKind::NotFound), ErrorCode::BinaryMissing),
            (
                start(io::ErrorKind::PermissionDenied),
                ErrorCode::PermissionDenied,
            ),
            (
                Failure::Slow("yt-dlp".into(), Duration::from_secs(60)),
                ErrorCode::Network,
            ),
            (Failure::TooMuch("yt-dlp".into()), ErrorCode::Unknown),
            (Failure::Canceled, ErrorCode::Unknown),
        ] {
            let detail = failure.to_string();
            let error = CommandError::from(failure);
            assert_eq!((error.code, &error.detail), (code, &detail));
        }
        let slow = Failure::Slow("ffprobe".into(), Duration::from_secs(30));
        assert_eq!(slow.to_string(), "ffprobe did not answer within 30s");
    }
}
