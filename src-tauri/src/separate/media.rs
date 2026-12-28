//! What FFmpeg does for a separation: it says what a file has, takes its sound out, and turns the
//! two tracks into the files a person gets.

use super::names::{label, Format};
use crate::addon::media::{ask, Samples, LIMIT};
use crate::addon::{blocking, Stop};
use crate::deps::Tools;
use crate::model::{CommandError, ErrorCode, SeparationOutput as Output};
use serde::Deserialize;
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

const CHANNELS: u8 = 2;
const RATE: u32 = 44_100;

/// The audio the separator takes, and the tracks it leaves: 10 MB a minute each.
pub const AUDIO: Samples = Samples {
    channels: CHANNELS,
    rate: RATE,
    silent: ErrorCode::NoAudio,
    failed: ErrorCode::SeparateFailed,
};

/// Bytes of a track of `ms` milliseconds.
pub fn track_size(ms: u64) -> u64 {
    let second = u64::from(RATE) * u64::from(CHANNELS) * 2;
    ms.div_ceil(1000).saturating_mul(second)
}

/// The largest cover that is kept. It goes to a file as text, a third larger.
const COVER_MAX: u64 = 16 * 1024 * 1024;

const PNG: &str = "image/png";

/// What a file has.
#[derive(Debug, PartialEq, Eq)]
pub struct About {
    /// In milliseconds.
    pub duration: u64,
    pub title: Option<String>,
    pub cover: Option<Cover>,
    /// It has an image FFmpeg makes nothing of, and any file it copies it to would fail.
    damaged: bool,
    /// How many files it carries, such as the fonts of its subtitles. The cover is not one.
    attachments: usize,
}

/// The image of a song, or of a video that has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cover {
    /// Which of the streams of the file it is.
    stream: usize,
    mime: &'static str,
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    streams: Vec<Stream>,
    format: Whole,
}

type Tags = HashMap<String, String>;

#[derive(Deserialize)]
struct Whole {
    duration: Option<String>,
    #[serde(default)]
    tags: Tags,
}

#[derive(Deserialize)]
struct Stream {
    index: usize,
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<i64>,
    height: Option<i64>,
    #[serde(default)]
    disposition: HashMap<String, i64>,
    #[serde(default)]
    tags: Tags,
}

fn title_in(tags: &Tags) -> Option<String> {
    let (_, title) = tags
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("title"))?;
    Some(title.trim())
        .filter(|title| !title.is_empty())
        .map(String::from)
}

impl Stream {
    fn cover(&self) -> Option<Cover> {
        let mime = match self.codec_name.as_deref() {
            Some("mjpeg") => "image/jpeg",
            Some("png") => PNG,
            _ => return None,
        };
        (self.is_attached() && !self.is_damaged()).then_some(Cover {
            stream: self.index,
            mime,
        })
    }

    fn is_attached(&self) -> bool {
        self.disposition.get("attached_pic") == Some(&1)
    }

    /// FFmpeg gives no size to an image it cannot read.
    fn is_damaged(&self) -> bool {
        self.is_attached() && (self.width == Some(0) || self.height == Some(0))
    }
}

/// Asks what `file` has. One without sound is an error.
pub async fn look(
    file: &Path,
    tools: &Tools,
    cancel: impl Future<Output = ()>,
) -> Result<About, Stop> {
    let entries = "format=duration:format_tags:stream=index,codec_type,codec_name,width,height\
                   :stream_disposition=attached_pic:stream_tags";
    let args = [
        "-v",
        "error",
        "-show_entries",
        entries,
        "-of",
        "json",
        "-i",
        &path(file),
    ];
    let done = ask("ffprobe", &args.map(String::from), LIMIT, tools, cancel).await?;
    let failed = |why: String| CommandError::new(ErrorCode::SeparateFailed, why);
    let answer = serde_json::from_slice(&done.stdout);
    let answer: Answer = answer.map_err(|_| {
        let why = done.stderr.lines().last().unwrap_or("no reason given");
        failed(format!("FFprobe could not read the file: {why}"))
    })?;
    let of = |kind| move |s: &&Stream| s.codec_type.as_deref() == Some(kind);
    let Some(sound) = answer.streams.iter().find(of("audio")) else {
        // The code says it all.
        return Err(CommandError::new(ErrorCode::NoAudio, "").into());
    };
    let secs = answer.format.duration.as_deref().map(str::parse::<f64>);
    let secs = secs.and_then(Result::ok).filter(|s| s.is_finite());
    let secs = secs.filter(|s| *s > 0.0);
    let secs = secs.ok_or_else(|| failed("FFprobe does not say how long the file is".into()))?;
    Ok(About {
        duration: (secs * 1000.0).round() as u64,
        // Ogg keeps the tags in the sound.
        title: title_in(&answer.format.tags).or_else(|| title_in(&sound.tags)),
        cover: answer.streams.iter().find_map(Stream::cover),
        damaged: answer.streams.iter().any(Stream::is_damaged),
        attachments: answer.streams.iter().filter(of("attachment")).count(),
    })
}

/// `file:` keeps a name with a colon from being read as another protocol.
fn path(file: &Path) -> String {
    format!("file:{}", file.to_string_lossy())
}

/// The files to make a person's file from.
pub struct Sources<'a> {
    pub original: &'a Path,
    pub about: &'a About,
    pub voice: &'a Path,
    pub music: &'a Path,
    /// A folder for what it leaves on the way.
    pub dir: &'a Path,
    pub english: bool,
}

/// Makes `output` of a file, with the tags, the cover and the chapters of the original. Returns
/// where it is.
pub async fn make<F>(
    output: Output,
    from: &Sources<'_>,
    tools: &Tools,
    cancel: impl Fn() -> F,
) -> Result<PathBuf, Stop>
where
    F: Future<Output = ()>,
{
    let format = Format::of(from.original, output);
    let name = match output {
        Output::Instrumental => "instrumental",
        Output::Vocals => "vocals",
        Output::Karaoke => "karaoke",
    };
    let to = from.dir.join(format!("{name}.{}", format.ext()));
    let picture = match (format, from.about.cover) {
        // Ogg has no place for an image but the tags, and FFmpeg doesn't put it there.
        (Format::Opus, Some(cover)) => picture(cover, from, tools, cancel()).await,
        // Matroska has it as a file, and FFmpeg would make a second video of it.
        (Format::Mkv, Some(cover)) => image(cover, from, tools, cancel()).await.map(Some),
        _ => Ok(None),
    };
    let picture = match picture {
        Err(Stop::Canceled) => return Err(Stop::Canceled),
        // It is an extra, and nobody asked for it: the sound goes on without.
        Err(Stop::Failed(_)) => {
            log::warn!("separation: going on without the cover, which could not be taken out");
            None
        }
        Ok(picture) => picture,
    };
    let args = match output {
        Output::Karaoke => karaoke(from, format, picture.as_deref(), &to),
        Output::Instrumental => track(from, from.music, output, format, picture.as_deref(), &to),
        Output::Vocals => track(from, from.voice, output, format, picture.as_deref(), &to),
    };
    run(&args, from.about.duration, tools, cancel()).await?;
    Ok(to)
}

async fn run(
    args: &[String],
    ms: u64,
    tools: &Tools,
    cancel: impl Future<Output = ()>,
) -> Result<(), Stop> {
    // A disk that takes longer than playing the video isn't working.
    let limit = LIMIT + Duration::from_millis(ms);
    let done = ask("ffmpeg", args, limit, tools, cancel).await?;
    if done.status.success() {
        return Ok(());
    }
    let full = done.stderr.contains("No space left on device");
    let code = if full {
        ErrorCode::DiskFull
    } else {
        ErrorCode::SeparateFailed
    };
    let last = done.stderr.lines().last().unwrap_or("no reason given");
    Err(CommandError::new(code, format!("FFmpeg: {last}")).into())
}

fn list<const N: usize>(args: [&str; N]) -> Vec<String> {
    args.map(String::from).to_vec()
}

/// How to read a track.
fn samples(track: &Path) -> Vec<String> {
    let (rate, channels) = (RATE.to_string(), CHANNELS.to_string());
    let track = path(track);
    list(["-f", "s16le", "-ar", &rate, "-ac", &channels, "-i", &track])
}

fn title(from: &Sources<'_>, output: Output) -> Option<String> {
    let title = from.about.title.as_deref()?;
    Some(format!("title={title} {}", label(output, from.english)))
}

/// Turns a track into a song. `picture` is a file with the cover as text, for a format that has it
/// in its tags.
fn track(
    from: &Sources<'_>,
    samples_in: &Path,
    output: Output,
    format: Format,
    picture: Option<&Path>,
    to: &Path,
) -> Vec<String> {
    let mut args = list(["-nostdin", "-v", "error"]);
    args.extend(samples(samples_in));
    args.extend(["-i".into(), path(from.original)]);
    if let Some(picture) = picture {
        args.extend(list(["-f", "ffmetadata", "-i", &path(picture)]));
    }
    args.extend(list(["-map", "0:a:0"]));
    let ogg = format == Format::Opus;
    if let Some(cover) = from.about.cover.filter(|_| !ogg) {
        args.extend(["-map".into(), format!("1:{}", cover.stream)]);
        args.extend(list(["-c:v", "copy", "-disposition:v:0", "attached_pic"]));
    }
    let ext = from.original.extension().unwrap_or_default();
    let in_sound = ["opus", "ogg", "oga"]
        .iter()
        .any(|e| ext.eq_ignore_ascii_case(e));
    let tags = if in_sound { "1:s:a:0" } else { "1" };
    if ogg {
        if picture.is_some() {
            args.extend(list(["-map_metadata:s:a:0", "2"]));
        }
        args.extend(list(["-map_metadata:s:a:0", tags]));
    } else {
        args.extend(list(["-map_metadata", tags]));
    }
    if let Some(title) = title(from, output) {
        let option = if ogg { "-metadata:s:a:0" } else { "-metadata" };
        args.extend([option.into(), title]);
    }
    args.extend(match format {
        Format::Mp3 => list([
            "-c:a",
            "libmp3lame",
            "-q:a",
            "0",
            "-id3v2_version",
            "3",
            "-f",
            "mp3",
        ]),
        Format::Opus => list(["-c:a", "libopus", "-b:a", "192k", "-f", "opus"]),
        Format::Flac => list(["-c:a", "flac", "-f", "flac"]),
        _ => list(["-c:a", "aac", "-b:a", "256k", "-f", "ipod"]),
    });
    args.extend(["-y".into(), path(to)]);
    args
}

/// Puts the music in the place of the sound of a video. Everything else is copied as it is.
/// `cover` is a file with the image, for a format that has it as one.
fn karaoke(from: &Sources<'_>, format: Format, cover: Option<&Path>, to: &Path) -> Vec<String> {
    let mut args = list(["-nostdin", "-v", "error", "-i", &path(from.original)]);
    args.extend(samples(from.music));
    // `V` leaves the cover out: one that goes as a file, and one that can't be copied.
    let apart = format == Format::Mkv && from.about.cover.is_some();
    let video = if apart || from.about.damaged {
        "0:V"
    } else {
        "0:v"
    };
    args.extend(list([
        "-map", video, "-map", "1:a:0", "-map", "0:s?", "-map", "0:t?",
    ]));
    args.extend(list([
        "-map_metadata",
        "0",
        "-map_chapters",
        "0",
        "-c",
        "copy",
    ]));
    if let Some(title) = title(from, Output::Karaoke) {
        args.extend(["-metadata".into(), title]);
    }
    if let (Some(file), Some(Cover { mime, .. })) = (cover, from.about.cover) {
        // It goes after the files that are copied.
        let about_it = format!("-metadata:s:t:{}", from.about.attachments);
        let name = if mime == PNG {
            "cover.png"
        } else {
            "cover.jpg"
        };
        args.extend(["-attach".into(), path(file)]);
        args.extend([about_it.clone(), format!("mimetype={mime}")]);
        args.extend([about_it, format!("filename={name}")]);
    }
    args.extend(match format {
        Format::Webm => list(["-c:a:0", "libopus", "-b:a", "192k", "-f", "webm"]),
        Format::Mkv => list(["-c:a:0", "aac", "-b:a", "256k", "-f", "matroska"]),
        Format::Mov => list(["-c:a:0", "aac", "-b:a", "256k", "-f", "mov"]),
        _ => list(["-c:a:0", "aac", "-b:a", "256k", "-f", "mp4"]),
    });
    args.extend(["-y".into(), path(to)]);
    args
}

/// Takes the cover out to a file.
async fn image(
    cover: Cover,
    from: &Sources<'_>,
    tools: &Tools,
    cancel: impl Future<Output = ()>,
) -> Result<PathBuf, Stop> {
    let image = from.dir.join("cover");
    let mut args = list(["-nostdin", "-v", "error", "-i", &path(from.original)]);
    args.extend(["-map".into(), format!("0:{}", cover.stream)]);
    args.extend(list(["-c", "copy", "-frames:v", "1"]));
    args.extend(list(["-f", "image2", "-update", "1", "-y", &path(&image)]));
    run(&args, from.about.duration, tools, cancel).await?;
    Ok(image)
}

/// Writes the cover the way Ogg has it, in a file of tags for FFmpeg. None when it is too large.
async fn picture(
    cover: Cover,
    from: &Sources<'_>,
    tools: &Tools,
    cancel: impl Future<Output = ()>,
) -> Result<Option<PathBuf>, Stop> {
    let image = image(cover, from, tools, cancel).await?;
    let tags = from.dir.join("cover.txt");
    let written = tags.clone();
    let kept = blocking(move || {
        let size = std::fs::metadata(&image).map_err(CommandError::unknown)?;
        if size.len() > COVER_MAX {
            return Ok(false);
        }
        let image = std::fs::read(&image).map_err(CommandError::unknown)?;
        // `=` begins a value.
        let picture = base64(&block(cover.mime, &image)).replace('=', "\\=");
        let tags = format!(";FFMETADATA1\nMETADATA_BLOCK_PICTURE={picture}\n");
        std::fs::write(&written, tags).map_err(CommandError::unknown)?;
        Ok(true)
    });
    Ok(kept.await?.then_some(tags))
}

/// The picture block of FLAC, which is the one Ogg uses. A size of 0 leaves it to the image.
fn block(mime: &str, image: &[u8]) -> Vec<u8> {
    const FRONT_COVER: u32 = 3;
    let len = |bytes: usize| u32::try_from(bytes).unwrap_or_default().to_be_bytes();
    let mut block = FRONT_COVER.to_be_bytes().to_vec();
    block.extend(len(mime.len()));
    block.extend(mime.as_bytes());
    // Description, width, height, depth and colors.
    block.extend([0; 5 * 4]);
    block.extend(len(image.len()));
    block.extend(image);
    block
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let bits = (0..3).fold(0, |bits: u32, i| {
            bits << 8 | u32::from(three.get(i).copied().unwrap_or_default())
        });
        for i in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * i) & 63) as usize];
            text.push(if i <= three.len() { letter.into() } else { '=' });
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use pretty_assertions::assert_eq;

    #[test]
    fn base64_is_the_one_everybody_uses() {
        let bytes: Vec<u8> = (0..=255).rev().collect();
        for len in [0, 1, 2, 3, 4, 5, 255, 256] {
            let expected = base64::engine::general_purpose::STANDARD.encode(&bytes[..len]);
            assert_eq!(super::base64(&bytes[..len]), expected);
        }
    }

    #[test]
    fn a_track_knows_its_size() {
        assert_eq!(track_size(1000), 176_400);
        assert_eq!(track_size(1001), 352_800);
        assert_eq!(track_size(u64::MAX), u64::MAX);
    }
}
