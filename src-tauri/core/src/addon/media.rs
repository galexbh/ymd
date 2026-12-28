//! What FFmpeg says of a downloaded file, and its audio.

use super::Stop;
use crate::deps::Tools;
use crate::model::{CommandError, ErrorCode};
use crate::process::run;
use std::future::Future;
use std::io::ErrorKind;
use std::path::Path;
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
    let missing = || CommandError::new(ErrorCode::FfmpegMissing, "FFmpeg is not installed");
    let dir = tools.ffmpeg_dir.as_deref().ok_or_else(missing)?;
    let exe = dir.join(crate::paths::exe_name(program));
    run::output(&exe, args, Vec::new(), limit, cancel)
        .await
        .map_err(|e| match e {
            run::Failure::Canceled => Stop::Canceled,
            run::Failure::Start(_, e) if e.kind() == ErrorKind::NotFound => missing().into(),
            // No site has anything to do with it.
            run::Failure::Slow(..) => CommandError::unknown(e).into(),
            e => CommandError::from(e).into(),
        })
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
