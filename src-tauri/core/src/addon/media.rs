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

/// What a downloaded file may be, whatever its name says. None of these is a list of other files:
/// FFmpeg opens the ones that a list names, and any file can be one inside.
const FORMATS: &str = "mov,matroska,avi,asf,flv,mpegts,mpeg,mpegvideo,mxf,rm,swf,\
                       mp3,flac,ogg,wav,aiff,aac,ac3,eac3,dts,amr,caf,au,ape,wv,tta,shn";

/// The arguments with which FFmpeg and FFprobe read `file` and none that it names. They are only for
/// the input that they come with.
pub fn source(file: &Path) -> [String; 6] {
    // `file:` keeps a name with a colon from being read as another protocol.
    let name = format!("file:{}", file.to_string_lossy());
    let (protocols, formats) = ("-protocol_whitelist", "-format_whitelist");
    [protocols, "file", formats, FORMATS, "-i", &name].map(String::from)
}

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
    args.extend(source(file));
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
    let mut args: Vec<String> = ["-nostdin", "-v", "error"].map(String::from).to_vec();
    args.extend(source(file));
    args.extend([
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
    ]);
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

    /// With the real FFmpeg, which nothing in ymd can stand for: what a file is, only it says. Run
    /// with `YMD_TEST_FFMPEG`, the folder it is in.
    #[tokio::test]
    #[ignore = "needs YMD_TEST_FFMPEG"]
    async fn a_list_in_disguise_is_not_opened() {
        let ffmpeg = std::env::var_os("YMD_TEST_FFMPEG").map(PathBuf::from);
        let tools = Tools {
            ffmpeg_dir: Some(ffmpeg.expect("YMD_TEST_FFMPEG: the folder of FFmpeg")),
            ..Tools::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let place = |name: &str| dir.path().join(name);
        let never = std::future::pending::<()>;
        // The arguments of each kind of file, after a picture and a sound of a second.
        let sound = |codec: &'static str| vec!["-map", "1:a", "-c:a", codec];
        let film = |video: &'static str, codec: &'static str| {
            vec!["-map", "0:v", "-map", "1:a", "-c:v", video, "-c:a", codec]
        };
        let kinds = [
            ("mp4", film("libx264", "aac")),
            ("mov", film("libx264", "aac")),
            ("m4v", film("libx264", "aac")),
            ("3gp", film("libx264", "aac")),
            ("mkv", film("libx264", "aac")),
            ("webm", film("libvpx", "libopus")),
            ("avi", film("mpeg4", "libmp3lame")),
            ("wmv", film("wmv2", "wmav2")),
            ("ts", film("libx264", "aac")),
            ("mpg", film("mpeg2video", "mp2")),
            ("vob", film("mpeg2video", "mp2")),
            ("flv", film("flv", "libmp3lame")),
            // It takes no more than 44,100 samples in a second.
            (
                "swf",
                [film("flv", "libmp3lame"), vec!["-ar", "44100"]].concat(),
            ),
            ("mxf", film("mpeg2video", "pcm_s16le")),
            ("rm", film("rv20", "ac3_fixed")),
            ("m4a", sound("aac")),
            ("m4b", sound("alac")),
            ("mka", sound("flac")),
            ("mp3", sound("libmp3lame")),
            ("mp2", sound("mp2")),
            ("flac", sound("flac")),
            ("ogg", sound("libvorbis")),
            ("opus", sound("libopus")),
            ("wav", sound("pcm_s16le")),
            ("aac", sound("aac")),
            ("wma", sound("wmav2")),
            ("aiff", sound("pcm_s16be")),
            ("ac3", sound("ac3")),
            ("eac3", sound("eac3")),
            ("dts", sound("dca")),
            ("caf", sound("pcm_s16le")),
            ("au", sound("pcm_s16be")),
            ("wv", sound("wavpack")),
            ("tta", sound("tta")),
        ];
        for (kind, codecs) in kinds {
            let file = place(&format!("one.{kind}"));
            let from =
                "-v error -f lavfi -i testsrc=d=1:s=352x288:r=25 -f lavfi -i sine=d=1:r=48000";
            let mut args: Vec<String> = from.split(' ').map(String::from).collect();
            args.extend(codecs.into_iter().map(String::from));
            args.extend(["-ac", "2", "-strict", "-2"].map(String::from));
            args.push(file.to_string_lossy().into_owned());
            let made = ask("ffmpeg", &args, LIMIT, &tools, never()).await.unwrap();
            assert!(made.status.success(), "{kind}: {}", made.stderr);
            let mut args = ["-v", "error", "-show_entries", "stream=codec_type"]
                .map(String::from)
                .to_vec();
            args.extend(source(&file));
            let read = ask("ffprobe", &args, LIMIT, &tools, never()).await.unwrap();
            let said = String::from_utf8_lossy(&read.stdout);
            assert!(said.contains("codec_type=audio"), "{kind}: {}", read.stderr);
        }
        let lists = [
            ("ffconcat", "ffconcat version 1.0\nfile one.wav\n"),
            (
                "hls",
                "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\none.ts\n#EXT-X-ENDLIST\n",
            ),
        ];
        let kind = Samples {
            channels: 1,
            rate: 16_000,
            silent: ErrorCode::NoAudio,
            failed: ErrorCode::TranscribeFailed,
        };
        for (name, list) in lists {
            for ext in ["mp3", "m3u8"] {
                let file = place(&format!("{name}.{ext}"));
                std::fs::write(&file, list).unwrap();
                let refused = |stop: Stop| match stop {
                    Stop::Failed(e) => e.detail,
                    Stop::Canceled => unreachable!("nobody cancels it"),
                };
                let why = refused(duration(&file, &tools, never()).await.unwrap_err());
                assert!(!why.contains("no duration"), "{name}.{ext} was opened");
                let to = place("samples");
                let read = samples(&file, &to, 1000, &kind, &tools, never()).await;
                refused(read.unwrap_err());
                assert!(!to.exists(), "{name}.{ext} was read");
            }
        }
    }
}
