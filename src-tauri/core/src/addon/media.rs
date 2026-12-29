//! What FFmpeg says of a downloaded file, and its audio.

use super::Stop;
use crate::deps::Tools;
use crate::model::{CommandError, ErrorCode};
use crate::process::run;
use std::future::Future;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A file on a sleeping or network drive takes a while to answer.
pub const LIMIT: Duration = Duration::from_secs(30);

/// Runs one of the programs that come with FFmpeg.
pub async fn ask(
    program: &str,
    args: &[String],
    limit: Duration,
    tools: &Tools,
    cancel: impl Future<Output = ()>,
) -> Result<run::Output, Stop> {
    let exe = exe_of(program, tools)?;
    let done = run::output(&exe, args, Vec::new(), limit, cancel);
    done.await.map_err(why)
}

/// Makes a video with FFmpeg, which looks in `dir` for the files that `args` only gives a name to.
/// It takes minutes, so it leaves everything else go first. `progress` gets how much of it is made,
/// in seconds.
pub async fn make(
    args: &[String],
    dir: &Path,
    limit: Duration,
    tools: &Tools,
    mut progress: impl FnMut(f64),
    cancel: impl Future<Output = ()>,
) -> Result<run::Output, Stop> {
    let exe = exe_of("ffmpeg", tools)?;
    let mut all: Vec<String> = ["-nostdin", "-v", "error", "-progress", "pipe:1"]
        .map(String::from)
        .to_vec();
    all.extend_from_slice(args);
    let done = run::work(&exe, &all, dir, limit, cancel, |said| {
        if let Some(seconds) = made_in(said) {
            progress(seconds);
        }
    });
    done.await.map_err(why)
}

/// The last time that FFmpeg said it got to, in seconds.
fn made_in(said: &[u8]) -> Option<f64> {
    // Each time it says a dozen of short lines.
    let last = said.get(said.len().saturating_sub(1024)..)?;
    let last = String::from_utf8_lossy(last);
    let mut lines = last.lines().rev();
    let time = lines.find_map(|line| line.strip_prefix("out_time_us="))?;
    let time: f64 = time.trim().parse().ok()?;
    (time > 0.0).then_some(time / 1_000_000.0)
}

fn missing() -> CommandError {
    CommandError::new(ErrorCode::FfmpegMissing, "FFmpeg is not installed")
}

fn exe_of(program: &str, tools: &Tools) -> Result<PathBuf, CommandError> {
    let dir = tools.ffmpeg_dir.as_deref().ok_or_else(missing)?;
    Ok(dir.join(crate::paths::exe_name(program)))
}

fn why(failure: run::Failure) -> Stop {
    match failure {
        run::Failure::Canceled => Stop::Canceled,
        run::Failure::Start(_, e) if e.kind() == ErrorKind::NotFound => missing().into(),
        // No site has anything to do with it.
        run::Failure::Slow(..) => CommandError::unknown(failure).into(),
        e => CommandError::from(e).into(),
    }
}

/// How long `file` is, in milliseconds.
pub async fn duration(
    file: &Path,
    tools: &Tools,
    cancel: impl Future<Output = ()>,
) -> Result<u64, Stop> {
    let args = [
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "default=noprint_wrappers=1:nokey=1",
    ];
    let mut args: Vec<String> = args.map(String::from).to_vec();
    // `file:` keeps a name with a colon from being read as another protocol.
    args.extend(["-i".into(), format!("file:{}", file.to_string_lossy())]);
    let done = ask("ffprobe", &args, LIMIT, tools, cancel).await?;
    let answer = String::from_utf8_lossy(&done.stdout);
    let secs: Option<f64> = answer.trim().parse().ok();
    match secs.filter(|s| s.is_finite() && *s > 0.0) {
        Some(secs) => Ok((secs * 1000.0).round() as u64),
        None => {
            let why = done.stderr.lines().last().unwrap_or("no duration");
            Err(CommandError::unknown(format!("FFprobe could not read the file: {why}")).into())
        }
    }
}

/// The audio a program takes: samples of 16 bits without a header.
pub struct Samples {
    pub channels: u8,
    /// In a second.
    pub rate: u32,
    /// The error of a file without sound, and any other.
    pub silent: ErrorCode,
    pub failed: ErrorCode,
}

/// Writes the audio of `file` to `to`. `total`, in milliseconds, keeps it from being more than the
/// file said.
pub async fn samples(
    file: &Path,
    to: &Path,
    total: u64,
    kind: &Samples,
    tools: &Tools,
    cancel: impl Future<Output = ()>,
) -> Result<(), Stop> {
    let seconds = total.div_ceil(1000);
    let args: Vec<String> = vec![
        "-nostdin".into(),
        "-v".into(),
        "error".into(),
        "-i".into(),
        format!("file:{}", file.to_string_lossy()),
        "-map".into(),
        "0:a:0".into(),
        // Silence where there is no sound yet, or no more for a while: samples have no times, and
        // without it everything after would come early.
        "-af".into(),
        "aresample=async=1:first_pts=0".into(),
        "-t".into(),
        seconds.to_string(),
        "-ac".into(),
        kind.channels.to_string(),
        "-ar".into(),
        kind.rate.to_string(),
        "-f".into(),
        "s16le".into(),
        "-y".into(),
        format!("file:{}", to.to_string_lossy()),
    ];
    // A disk that takes longer than playing the video isn't working.
    let limit = LIMIT + Duration::from_secs(seconds);
    let done = ask("ffmpeg", &args, limit, tools, cancel).await?;
    if done.status.success() {
        return Ok(());
    }
    let said = |what: &str| done.stderr.contains(what);
    let code = if said("matches no streams") {
        kind.silent
    } else if said("No space left on device") {
        ErrorCode::DiskFull
    } else {
        kind.failed
    };
    let last = done.stderr.lines().last().unwrap_or("no reason given");
    Err(CommandError::new(code, format!("FFmpeg: {last}")).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ffmpeg_says_of_how_far_it_got() {
        let said = |text: &str| made_in(text.as_bytes());
        let first = "frame=0\nout_time_us=N/A\nout_time=N/A\nprogress=continue\n";
        assert_eq!(said(first), None);
        let more = format!("{first}frame=9\nout_time_us=1500000\nout_time=00:00:01.500000\n");
        assert_eq!(said(&more), Some(1.5));
        let long = format!(
            "{more}{}\nout_time_us=62000000\nprogress=end\n",
            "x".repeat(5000)
        );
        assert_eq!(said(&long), Some(62.0));
        assert_eq!(said(""), None);
    }
}
