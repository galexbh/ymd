//! What FFmpeg says of a file of the catalog, and its audio.

use super::Stop;
use crate::deps::Tools;
use crate::model::{CommandError, ErrorCode, MediaKind};
use crate::process::run;
use serde::Deserialize;
use std::collections::HashMap;
use std::future::Future;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A file on a sleeping or network drive takes a while to answer.
pub const LIMIT: Duration = Duration::from_secs(30);

/// How the names of the sounds and videos that FFmpeg reads end. Not SWF: it can be one, but what
/// opens it runs it.
pub const EXTENSIONS: [&str; 47] = [
    "3g2", "3gp", "aac", "ac3", "aif", "aiff", "amr", "ape", "asf", "au", "avi", "caf", "dts",
    "eac3", "f4v", "flac", "flv", "m2ts", "m4a", "m4b", "m4v", "mka", "mkv", "mov", "mp2", "mp3",
    "mp4", "mpeg", "mpg", "mts", "mxf", "oga", "ogg", "ogv", "opus", "rm", "rmvb", "shn", "ts",
    "tta", "vob", "wav", "weba", "webm", "wma", "wmv", "wv",
];

/// What a file of the catalog may be, whatever its name says. None of these is a list of other files:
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

pub fn missing() -> CommandError {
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

/// What FFprobe knows of a file.
#[derive(Debug, Default, PartialEq)]
pub struct About {
    pub title: Option<String>,
    pub artist: Option<String>,
    /// In seconds.
    pub duration: Option<f64>,
    /// Width and height of the video.
    pub frame: Option<(u32, u32)>,
    /// Whether it has any.
    pub sound: bool,
}

impl About {
    /// `None` if there is nothing to see nor to hear in it.
    pub fn kind(&self) -> Option<MediaKind> {
        let heard = self.sound.then_some(MediaKind::Audio);
        self.frame.map(|_| MediaKind::Video).or(heard)
    }
}

#[derive(Deserialize)]
struct Probe {
    #[serde(default)]
    streams: Vec<Stream>,
    format: Option<Format>,
}

type Tags = HashMap<String, String>;

#[derive(Deserialize)]
struct Stream {
    codec_type: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    #[serde(default)]
    disposition: HashMap<String, i64>,
    #[serde(default)]
    tags: Tags,
}

impl Stream {
    fn is(&self, kind: &str) -> bool {
        self.codec_type.as_deref() == Some(kind)
    }

    fn is_cover(&self) -> bool {
        self.disposition
            .get("attached_pic")
            .is_some_and(|on| *on != 0)
    }
}

#[derive(Deserialize)]
struct Format {
    format_name: Option<String>,
    duration: Option<String>,
    probe_score: Option<i64>,
    #[serde(default)]
    tags: Tags,
}

/// How sure FFmpeg is of a file that it only knows by its name: anything can be called `.mp3`, and it
/// finds a second of noise in most of it.
const ONLY_THE_NAME: i64 = 1;

/// Asks what `file` is, for at most `limit`. An error if it is nothing to see nor to hear.
pub async fn look(
    file: &Path,
    limit: Duration,
    tools: &Tools,
    cancel: impl Future<Output = ()>,
) -> Result<About, Stop> {
    let entries = "format=format_name,duration,probe_score:format_tags=title,artist\
                   :stream=codec_type,width,height:stream_disposition=attached_pic\
                   :stream_tags=title,artist";
    let args = ["-v", "error", "-show_entries", entries, "-of", "json"];
    let mut args = args.map(String::from).to_vec();
    args.extend(source(file));
    let exe = exe_of("ffprobe", tools)?;
    let done = run::output(&exe, &args, Vec::new(), limit, cancel).await;
    let done = done.map_err(|failure| match failure {
        run::Failure::Slow(..) => no_answer(&failure.to_string()).into(),
        failure => why(failure),
    })?;
    Ok(about(&done.stdout, &done.stderr)?)
}

pub fn no_answer(why: &str) -> CommandError {
    CommandError::new(ErrorCode::DiskUnreachable, why)
}

fn about(json: &[u8], said: &str) -> Result<About, CommandError> {
    let refused = |code| {
        let last = said.lines().last().unwrap_or("no reason given");
        CommandError::new(code, format!("FFprobe: {last}"))
    };
    let probe = serde_json::from_slice::<Probe>(json).ok();
    let (streams, format) = match probe {
        Some(Probe {
            streams,
            format: Some(format),
        }) => (streams, format),
        // It knows what it is, and it is not one of `FORMATS`.
        _ if said.contains("not on whitelist") => return Err(refused(ErrorCode::NotMedia)),
        _ => return Err(refused(ErrorCode::FileDamaged)),
    };
    if format
        .probe_score
        .is_some_and(|score| score <= ONLY_THE_NAME)
    {
        return Err(refused(ErrorCode::NotMedia));
    }
    let film = streams.iter().find(|s| s.is("video") && !s.is_cover());
    let sound = streams.iter().find(|s| s.is("audio"));
    // Ogg keeps the tags in the sound. In others, those are the name of a track.
    let is_ogg = format.format_name.as_deref() == Some("ogg");
    let of_the_sound = sound.filter(|_| is_ogg).map(|s| &s.tags);
    let tag = |name| {
        let found = tag_in(&format.tags, name);
        found.or_else(|| tag_in(of_the_sound?, name))
    };
    let secs = format.duration.as_deref().and_then(|d| d.parse().ok());
    Ok(About {
        title: tag("title"),
        artist: tag("artist"),
        duration: secs.filter(|s: &f64| s.is_finite() && *s > 0.0),
        frame: film.and_then(|s| s.width.zip(s.height)),
        sound: sound.is_some(),
    })
}

/// Each format writes the names of the tags its way.
fn tag_in(tags: &Tags, name: &str) -> Option<String> {
    let mut named = tags
        .iter()
        .filter(|(key, _)| key.eq_ignore_ascii_case(name));
    let (_, value) = named.next()?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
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
    use pretty_assertions::assert_eq;

    fn said(json: &str) -> About {
        about(json.as_bytes(), "").unwrap()
    }

    #[test]
    fn what_ffprobe_says() {
        let found = said(
            r#"{"streams":[
            {"codec_type":"video","width":600,"height":600,"disposition":{"attached_pic":1}},
            {"codec_type":"audio","disposition":{"attached_pic":0},"tags":{"title":"Estéreo"}},
            {"codec_type":"video","width":1920,"height":1080,"disposition":{"attached_pic":0}}],
            "format":{"format_name":"mov,mp4,m4a","duration":"61.500000","probe_score":100,
            "tags":{"TITLE":" Una ","artist":"Ana","x":"y"}}}"#,
        );
        let expected = About {
            title: Some("Una".into()),
            artist: Some("Ana".into()),
            duration: Some(61.5),
            frame: Some((1920, 1080)),
            sound: true,
        };
        assert_eq!(found, expected);
        let silent = r#"{"streams":[],"format":{"duration":"N/A","tags":{"title":"  "}}}"#;
        assert_eq!(said(silent), About::default());
        assert_eq!(said(silent).kind(), None);
    }

    #[test]
    fn only_ogg_keeps_the_title_in_the_sound() {
        let of = |format: &str| {
            let json = format!(
                r#"{{"streams":[{{"codec_type":"audio","tags":{{"TITLE":"Una","ARTIST":"Ana"}}}}],
                "format":{{"format_name":"{format}","duration":"3"}}}}"#
            );
            let found = said(&json);
            (found.title, found.artist)
        };
        assert_eq!(of("ogg"), (Some("Una".into()), Some("Ana".into())));
        assert_eq!(of("matroska,webm"), (None, None));
    }

    #[test]
    fn a_cover_is_not_a_video() {
        let of = |cover: u8| {
            let json = format!(
                r#"{{"streams":[{{"codec_type":"audio"}},{{"codec_type":"video","width":600,
                "height":600,"disposition":{{"attached_pic":{cover}}}}}],"format":{{}}}}"#
            );
            said(&json).kind()
        };
        assert_eq!(of(1), Some(MediaKind::Audio));
        assert_eq!(of(0), Some(MediaKind::Video));
        let only = r#"{"streams":[{"codec_type":"video","width":6,"height":6,
            "disposition":{"attached_pic":1}},{"codec_type":"subtitle"}],"format":{}}"#;
        assert_eq!(said(only).kind(), None);
    }

    #[test]
    fn why_a_file_is_refused() {
        let why = |json: &str, said: &str| about(json.as_bytes(), said).unwrap_err().code;
        let list = "[hls @ 0] Format not on whitelist 'mov,mp3'\nfile:a.mp3: Invalid argument";
        assert_eq!(why("{}", list), ErrorCode::NotMedia);
        assert_eq!(why("{}", "moov atom not found"), ErrorCode::FileDamaged);
        assert_eq!(why("", ""), ErrorCode::FileDamaged);
        let noise = r#"{"streams":[{"codec_type":"audio"}],
            "format":{"duration":"21","probe_score":1}}"#;
        assert_eq!(why(noise, "Header missing"), ErrorCode::NotMedia);
    }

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
            let about = look(&file, LIMIT, &tools, never()).await;
            let about = about.unwrap_or_else(|why| panic!("{kind}: {why:?}"));
            assert!(about.sound, "{kind}: {about:?}");
            assert_eq!(
                about.frame.is_some(),
                args.contains(&"0:v".into()),
                "{kind}"
            );
            assert!(EXTENSIONS.contains(&kind) || kind == "swf", "{kind}");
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
                let look = look(&file, LIMIT, &tools, never()).await;
                assert!(look.is_err(), "{name}.{ext} was opened");
                let to = place("samples");
                let read = samples(&file, &to, 1000, &kind, &tools, never()).await;
                refused(read.unwrap_err());
                assert!(!to.exists(), "{name}.{ext} was read");
            }
        }
    }
}
