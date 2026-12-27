//! What FFmpeg says of a downloaded file.

use crate::deps::Tools;
use crate::model::{CmdResult, CommandError, ErrorCode};
use crate::ytdlp::run;
use std::future::Future;
use std::path::Path;
use std::time::Duration;

/// A file on a sleeping or network drive takes a while to answer.
const LIMIT: Duration = Duration::from_secs(30);

/// How long `file` is, in milliseconds.
pub async fn duration(
    file: &Path,
    tools: &Tools,
    cancel: impl Future<Output = ()>,
) -> CmdResult<u64> {
    let missing = || CommandError::new(ErrorCode::FfmpegMissing, "FFmpeg is not installed");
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
