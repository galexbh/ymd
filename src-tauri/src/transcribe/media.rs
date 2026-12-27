//! What FFmpeg says of a downloaded file, and its audio.

use crate::deps::Tools;
use crate::model::{CmdResult, CommandError, ErrorCode};
use crate::ytdlp::run;
use std::future::Future;
use std::path::Path;
use std::time::Duration;

/// A file on a sleeping or network drive takes a while to answer.
const LIMIT: Duration = Duration::from_secs(30);

fn missing() -> CommandError {
    CommandError::new(ErrorCode::FfmpegMissing, "FFmpeg is not installed")
}

/// How long `file` is, in milliseconds.
pub async fn duration(
    file: &Path,
    tools: &Tools,
    cancel: impl Future<Output = ()>,
) -> CmdResult<u64> {
    let dir = tools.ffmpeg_dir.as_deref().ok_or_else(missing)?;
    let ffprobe = dir.join(crate::paths::exe_name("ffprobe"));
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
    let done = run::output(&ffprobe, &args, Vec::new(), LIMIT, cancel)
        .await
        .map_err(|e| match e.code {
            ErrorCode::BinaryMissing => missing(),
            ErrorCode::Network => CommandError::unknown(e.detail),
            _ => e,
        })?;
    let answer = String::from_utf8_lossy(&done.stdout);
    let secs: Option<f64> = answer.trim().parse().ok();
    match secs.filter(|s| s.is_finite() && *s > 0.0) {
        Some(secs) => Ok((secs * 1000.0).round() as u64),
        None => Err(CommandError::unknown(format!(
            "FFprobe could not read the file: {}",
            done.stderr.lines().last().unwrap_or("no duration")
        ))),
    }
}

/// Writes the audio of `file` to `to` as the transcriber takes it: samples of 16 bits, mono, at
/// 16 kHz and without a header. That is 115 MB an hour, and `total` keeps it from being more
/// than the file said.
pub async fn samples(
    file: &Path,
    to: &Path,
    total: u64,
    tools: &Tools,
    cancel: impl Future<Output = ()>,
) -> CmdResult<()> {
    let dir = tools.ffmpeg_dir.as_deref().ok_or_else(missing)?;
    let ffmpeg = dir.join(crate::paths::exe_name("ffmpeg"));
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
        "1".into(),
        "-ar".into(),
        "16000".into(),
        "-f".into(),
        "s16le".into(),
        "-y".into(),
        format!("file:{}", to.to_string_lossy()),
    ];
    // A disk that takes longer than playing the video isn't working.
    let limit = LIMIT + Duration::from_secs(seconds);
    let done = run::output(&ffmpeg, &args, Vec::new(), limit, cancel)
        .await
        .map_err(|e| match e.code {
            ErrorCode::BinaryMissing => missing(),
            ErrorCode::Network => CommandError::unknown(e.detail),
            _ => e,
        })?;
    if done.status.success() {
        return Ok(());
    }
    let said = |what: &str| done.stderr.contains(what);
    let code = if said("matches no streams") {
        ErrorCode::NoSpeech
    } else if said("No space left on device") {
        ErrorCode::DiskFull
    } else {
        ErrorCode::TranscribeFailed
    };
    let last = done.stderr.lines().last().unwrap_or("no reason given");
    Err(CommandError::new(code, format!("FFmpeg: {last}")))
}
