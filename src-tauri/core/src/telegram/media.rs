//! How a file of the catalog goes to Telegram: as what, with which details, and in how many parts.
//!
//! What FFmpeg says of the file only makes it look better in the chat. Without it the file goes
//! all the same; only cutting it needs FFmpeg.

use super::parcel::{Parcel, What};
use crate::addon::files::fits;
use crate::addon::media::{ask, source, LIMIT};
use crate::addon::Stop;
use crate::deps::Tools;
use crate::model::{CommandError, ErrorCode, MediaKind};
use serde::Deserialize;
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How much a file can take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub file: u64,
    /// The parts of an audio last the same, and with a variable rate one can be larger than another.
    pub part: u64,
}

/// What Telegram takes from a bot: "50 MB", which it doesn't say how it counts.
pub const BOT: Limits = Limits {
    file: 50_000_000,
    part: 48_000_000,
};
/// What it takes straight from an app: 4000 parts of 512 KiB, rounded down.
pub const DIRECT: Limits = Limits {
    file: 2_000_000_000,
    part: 1_900_000_000,
};
/// How many times it cuts them again, one more each time, when one is still too large.
const TRIES: u32 = 4;
/// The largest picture Telegram takes with a file.
const PICTURE_MAX: usize = 200_000;
/// Characters of a title. Telegram takes 1024 below a file.
const TITLE_CHARS: usize = 256;

/// What FFprobe knows of a file.
#[derive(Debug, Default, PartialEq)]
pub struct About {
    pub title: Option<String>,
    pub artist: Option<String>,
    /// In seconds.
    pub duration: Option<f64>,
    /// Width and height of the video.
    pub frame: Option<(u32, u32)>,
}

#[derive(Deserialize)]
struct Probe {
    #[serde(default)]
    streams: Vec<Stream>,
    format: Option<Format>,
}

#[derive(Deserialize)]
struct Stream {
    codec_type: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    #[serde(default)]
    disposition: HashMap<String, i64>,
}

#[derive(Deserialize)]
struct Format {
    duration: Option<String>,
    #[serde(default)]
    tags: HashMap<String, String>,
}

/// `file:` keeps a name with a colon from being read as another protocol.
fn of(file: &Path) -> String {
    format!("file:{}", file.to_string_lossy())
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| (*arg).to_owned()).collect()
}

/// Nothing when FFprobe can't tell. Only being canceled stops it.
pub async fn look(
    file: &Path,
    tools: &Tools,
    cancel: impl Future<Output = ()>,
) -> Result<About, Stop> {
    let entries = "format=duration:format_tags=title,artist\
                   :stream=codec_type,width,height:stream_disposition=attached_pic";
    let mut args = args(&["-v", "error", "-show_entries", entries, "-of", "json"]);
    args.extend(source(file));
    match ask("ffprobe", &args, LIMIT, tools, cancel).await {
        Ok(done) => Ok(about(&done.stdout)),
        Err(Stop::Canceled) => Err(Stop::Canceled),
        Err(Stop::Failed(_)) => Ok(About::default()),
    }
}

fn about(json: &[u8]) -> About {
    let Ok(probe) = serde_json::from_slice::<Probe>(json) else {
        return About::default();
    };
    let is_picture = |s: &Stream| s.disposition.get("attached_pic").is_some_and(|on| *on != 0);
    let is_video = |s: &&Stream| s.codec_type.as_deref() == Some("video") && !is_picture(s);
    let video = probe.streams.iter().find(is_video);
    let frame = video.and_then(|s| s.width.zip(s.height));
    let mut about = About {
        frame,
        ..About::default()
    };
    if let Some(format) = probe.format {
        let secs = format.duration.and_then(|d| d.parse().ok());
        about.duration = secs.filter(|s: &f64| s.is_finite() && *s > 0.0);
        for (name, value) in format.tags {
            let value = Some(value.trim().to_owned()).filter(|v| !v.is_empty());
            match name.to_ascii_lowercase().as_str() {
                "title" => about.title = value,
                "artist" => about.artist = value,
                _ => {}
            }
        }
    }
    about
}

/// The cover of an audio or a frame of a video, small enough for Telegram. Many have none.
pub async fn picture(
    file: &Path,
    kind: MediaKind,
    about: &About,
    dir: &Path,
    tools: &Tools,
    cancel: impl Future<Output = ()>,
) -> Result<Option<Vec<u8>>, Stop> {
    let to = dir.join("cover.jpg");
    let target = of(&to);
    // The first frames of a video are often black. In an MP3, looking for a time, even the
    // beginning, goes past the cover, and FFmpeg makes an empty file without a word.
    let from = about.duration.map_or(0.0, |d| (d / 10.0).min(10.0));
    let from = format!("{from:.2}");
    let (seek, stream): (&[&str], _) = match kind {
        MediaKind::Video => (&["-ss", &from], "0:V:0"),
        MediaKind::Audio => (&[], "0:v:0"),
    };
    let small = "scale=w=320:h=320:force_original_aspect_ratio=decrease";
    let mut all = args(&["-nostdin", "-v", "error"]);
    all.extend(args(seek));
    all.extend(source(file));
    all.extend(args(&[
        "-map",
        stream,
        "-frames:v",
        "1",
        "-vf",
        small,
        "-pix_fmt",
        "yuvj420p",
        "-q:v",
        "4",
        "-f",
        "mjpeg",
        "-y",
        &target,
    ]));
    match ask("ffmpeg", &all, LIMIT, tools, cancel).await {
        Ok(done) if done.status.success() => {}
        Err(Stop::Canceled) => return Err(Stop::Canceled),
        _ => return Ok(None),
    }
    let made = tokio::fs::read(&to).await.ok();
    Ok(made.filter(|jpeg| !jpeg.is_empty() && jpeg.len() < PICTURE_MAX))
}

/// Cuts an audio in parts that fit, all of about the same length, in `dir`.
pub async fn cut<F: Future<Output = ()>>(
    file: &Path,
    size: u64,
    limits: Limits,
    duration: Option<f64>,
    dir: &Path,
    tools: &Tools,
    cancel: impl Fn() -> F,
) -> Result<Vec<PathBuf>, Stop> {
    let failed = |why: String| CommandError::new(ErrorCode::TelegramFailed, why);
    if tools.ffmpeg_dir.is_none() {
        let why = "FFmpeg is not installed";
        return Err(CommandError::new(ErrorCode::FfmpegMissing, why).into());
    }
    let Some(duration) = duration else {
        return Err(failed("FFprobe could not tell how long the file is".into()).into());
    };
    let folder = dir.to_owned();
    // On Windows it asks the disk by making a file.
    let room = tokio::task::spawn_blocking(move || fits(&folder, size)).await;
    if !room.unwrap_or(true) {
        let why = format!("it takes {} MB while it is sent", size / 1_000_000);
        return Err(CommandError::new(ErrorCode::DiskFull, why).into());
    }
    let extension = extension(file);
    let least = parts_of(size, limits);
    for count in least..least + TRIES {
        let mut parts = Vec::new();
        for n in 0..count {
            let part = dir.join(format!("part-{n}.{extension}"));
            let args = part_args(file, &part, &extension, duration, n, count);
            // Reading it all takes a moment, and compressing FLAC again a little longer.
            let limit = LIMIT + Duration::from_secs_f64(duration.min(86_400.0) / 10.0);
            let done = ask("ffmpeg", &args, limit, tools, cancel()).await?;
            if !done.status.success() {
                let last = done.stderr.lines().last().unwrap_or("no reason given");
                let code = match done.stderr.contains("No space left on device") {
                    true => ErrorCode::DiskFull,
                    false => ErrorCode::TelegramFailed,
                };
                return Err(CommandError::new(code, format!("FFmpeg: {last}")).into());
            }
            let made = tokio::fs::metadata(&part).await;
            let made = made.map_err(|e| failed(e.kind().to_string()))?.len();
            if made > limits.file {
                break;
            }
            parts.push(part);
        }
        if parts.len() == count as usize {
            return Ok(parts);
        }
    }
    Err(failed("its parts are still too large".into()).into())
}

/// In how many parts an audio goes.
fn parts_of(size: u64, limits: Limits) -> u32 {
    if size <= limits.file {
        return 1;
    }
    u32::try_from(size.div_ceil(limits.part)).unwrap_or(u32::MAX - TRIES)
}

fn part_args(
    file: &Path,
    part: &Path,
    extension: &str,
    duration: f64,
    n: u32,
    count: u32,
) -> Vec<String> {
    let each = duration / f64::from(count);
    let mut args = args(&["-nostdin", "-v", "error", "-ss"]);
    args.push(format!("{:.3}", each * f64::from(n)));
    args.extend(source(file));
    if n + 1 < count {
        args.extend(["-t".into(), format!("{each:.3}")]);
    }
    // The cover goes apart, so that it doesn't take room in every part.
    args.extend(["-map", "0:a:0", "-map_chapters", "-1", "-c:a"].map(String::from));
    // The header of a FLAC says how long it is, and copying keeps the one of the whole. It loses
    // nothing when it is compressed again.
    args.push(if extension == "flac" { "flac" } else { "copy" }.into());
    args.extend(["-y".into(), of(part)]);
    args
}

fn extension(file: &Path) -> String {
    let extension = file.extension().unwrap_or_default().to_string_lossy();
    extension.to_ascii_lowercase()
}

/// What goes for `file`, the part `part` of the ones there are.
pub fn parcel<'a>(
    file: &'a Path,
    original: &'a Original<'_>,
    part: Option<(usize, usize)>,
    chat: i64,
) -> Parcel<'a> {
    let about = &original.about;
    let which = part.map(|(n, of)| match original.english {
        true => format!(" (part {} of {of})", n + 1),
        false => format!(" (parte {} de {of})", n + 1),
    });
    let which = which.unwrap_or_default();
    let title = about.title.as_deref().unwrap_or(original.title);
    let title = title.chars().take(TITLE_CHARS).collect::<String>() + &which;
    let extension = extension(original.name);
    let parts = part.map_or(1, |(_, of)| of);
    let duration = about.duration.map(|whole| whole / parts as f64);
    let artist = about.artist.as_ref();
    let what = match (original.kind, extension.as_str()) {
        (Some(MediaKind::Audio), "mp3" | "m4a") => What::Song {
            title,
            performer: artist.map(|who| who.chars().take(TITLE_CHARS).collect()),
            duration,
        },
        (Some(MediaKind::Video), "mp4") => What::Video {
            caption: title,
            frame: about.frame,
            duration,
        },
        _ => What::Document,
    };
    let stem = original.name.file_stem().unwrap_or_default();
    let dot = if extension.is_empty() { "" } else { "." };
    let name = format!("{}{which}{dot}{extension}", stem.to_string_lossy());
    // They would end the name before its time.
    let name = name.replace(|c: char| c.is_control() || matches!(c, '"' | '\\'), "_");
    Parcel {
        chat,
        file,
        name,
        what,
        picture: original.picture.as_deref(),
        buttons: Vec::new(),
    }
}

/// The file that is being sent.
pub struct Original<'a> {
    pub path: &'a Path,
    /// What its name is taken from.
    pub name: &'a Path,
    pub title: &'a str,
    /// Nothing if it is neither a song nor a video.
    pub kind: Option<MediaKind>,
    pub about: About,
    pub picture: Option<Vec<u8>>,
    pub english: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn what_ffprobe_says() {
        let json = br#"{"streams":[
            {"codec_type":"video","width":600,"height":600,"disposition":{"attached_pic":1}},
            {"codec_type":"audio","disposition":{"attached_pic":0}},
            {"codec_type":"video","width":1920,"height":1080,"disposition":{"attached_pic":0}}],
            "format":{"duration":"61.500000","tags":{"TITLE":" Una ","artist":"Ana","x":"y"}}}"#;
        let expected = About {
            title: Some("Una".into()),
            artist: Some("Ana".into()),
            duration: Some(61.5),
            frame: Some((1920, 1080)),
        };
        assert_eq!(about(json), expected);
        assert_eq!(about(b"nothing it understands"), About::default());
        let silent = br#"{"streams":[],"format":{"duration":"N/A","tags":{"title":"  "}}}"#;
        assert_eq!(about(silent), About::default());
    }

    #[test]
    fn parts_fit() {
        for limits in [BOT, DIRECT] {
            assert_eq!(parts_of(0, limits), 1);
            assert_eq!(parts_of(limits.file, limits), 1);
            assert_eq!(parts_of(limits.file + 1, limits), 2);
            assert_eq!(parts_of(limits.part * 2, limits), 2);
            assert_eq!(parts_of(limits.part * 2 + 1, limits), 3);
        }
    }

    #[test]
    fn the_last_part_goes_to_the_end() {
        let (from, to) = (Path::new("a:b.flac"), Path::new("p.flac"));
        let first = part_args(from, to, "flac", 100.0, 0, 2).join(" ");
        let read = source(from).join(" ");
        assert!(read.ends_with(" -i file:a:b.flac"), "{read}");
        assert_eq!(
            first,
            format!(
                "-nostdin -v error -ss 0.000 {read} -t 50.000 -map 0:a:0 -map_chapters -1 \
                 -c:a flac -y file:p.flac"
            )
        );
        let last = part_args(from, to, "mp3", 100.0, 1, 2).join(" ");
        assert!(
            last.contains("-ss 50.000") && !last.contains(" -t "),
            "{last}"
        );
        assert!(last.contains("-c:a copy"), "{last}");
    }

    fn original(name: &str, kind: MediaKind) -> Original<'_> {
        Original {
            path: Path::new("/tmp/x"),
            name: Path::new(name),
            title: "Del Catálogo",
            kind: Some(kind),
            about: About {
                duration: Some(100.0),
                ..About::default()
            },
            picture: None,
            english: false,
        }
    }

    #[test]
    fn each_kind_goes_its_way() {
        let sent = |name: &str, kind| {
            let original = original(name, kind);
            let parcel = parcel(Path::new("x"), &original, None, 7);
            parcel.what
        };
        let audio = |name| sent(name, MediaKind::Audio);
        let as_song = What::Song {
            title: "Del Catálogo".into(),
            performer: None,
            duration: Some(100.0),
        };
        assert_eq!(audio("a.MP3"), as_song);
        assert_eq!(audio("a.m4a"), as_song);
        assert_eq!(audio("a.flac"), What::Document);
        let video = |name| sent(name, MediaKind::Video);
        let as_video = What::Video {
            caption: "Del Catálogo".into(),
            frame: None,
            duration: Some(100.0),
        };
        assert_eq!(video("a.mp4"), as_video);
        assert_eq!(video("a.mkv"), What::Document);
    }

    #[test]
    fn a_part_says_which_one_it_is() {
        let mut song = original("mi \"mezcla\".mp3", MediaKind::Audio);
        song.about.title = Some("Mezcla".into());
        let part = parcel(Path::new("x"), &song, Some((1, 4)), 7);
        assert_eq!(part.name, "mi _mezcla_ (parte 2 de 4).mp3");
        let expected = What::Song {
            title: "Mezcla (parte 2 de 4)".into(),
            performer: None,
            duration: Some(25.0),
        };
        assert_eq!(part.what, expected);
        song.english = true;
        let part = parcel(Path::new("x"), &song, Some((0, 2)), 7);
        assert_eq!(part.name, "mi _mezcla_ (part 1 of 2).mp3");
    }

    /// Neither the folder nor the name of the user goes with it.
    #[test]
    fn only_the_name_of_the_file_goes() {
        let song = original("/home/ana/Música/a.opus", MediaKind::Audio);
        assert_eq!(parcel(Path::new("x"), &song, None, 7).name, "a.opus");
    }
}
