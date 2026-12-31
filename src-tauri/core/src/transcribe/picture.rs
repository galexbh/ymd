//! Captions in the picture of a video: that way a television or a phone shows them, whatever plays
//! it.
//!
//! FFmpeg works in a folder of its own, and what it reads the captions from has a name that never
//! changes. ymd writes it out of what [`cues`] understood of the text: neither the title nor what
//! the video says reach the filter as orders.
//!
//! [`put_in`] is also what the bot of Telegram uses, with a size and a rate of its own. For the
//! catalog there is no limit of size: [`Film`] keeps the picture as large and as smooth as it is.

use super::cues::{self, Cue};
use crate::addon::files::{beside, fits, last_of};
use crate::addon::media::{ask, make, LIMIT};
use crate::addon::{blocking, Stop};
use crate::deps::Tools;
use crate::model::{CommandError, ErrorCode};
use serde::Deserialize;
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// As tall as the letters are, of a picture that is 288 tall.
const LETTERS: f64 = 18.0;
const TEXT: &str = "captions.srt";
/// What [`Work::args`] have to write.
pub const VIDEO: &str = "video.mp4";

/// How many times what the video lasts an old computer can take with a large picture. Somebody is
/// looking at it and can cancel it: this is only for the turn to be free again some day.
const SLOWEST: f64 = 20.0;
/// Bits a second of the sound that has to be made again.
const SOUND: &str = "192k";

/// What there is to put together.
pub struct Work<'a> {
    pub cues: Vec<Cue>,
    /// In seconds.
    pub duration: f64,
    /// For FFmpeg, from `-i` to [`VIDEO`]. One of its filters is [`filter`].
    pub args: &'a [String],
    /// Bytes it takes.
    pub needed: u64,
    pub limit: Duration,
    /// The code of a failure that has none.
    pub failed: ErrorCode,
    /// A folder of its own, that is there.
    pub dir: &'a Path,
}

/// Makes the video, and returns where it is. `progress` gets how much is done, from 0 to 1.
pub async fn put_in(
    work: Work<'_>,
    tools: &Tools,
    mut progress: impl FnMut(f64),
    cancel: impl Future<Output = ()>,
) -> Result<PathBuf, Stop> {
    let (duration, needed) = (work.duration, work.needed);
    let (dir, cues) = (work.dir.to_path_buf(), work.cues);
    let written = blocking(move || {
        room(&dir, needed)?;
        std::fs::write(dir.join(TEXT), cues::srt(&cues)).map_err(CommandError::unknown)
    });
    written.await?;
    let share = |made: f64| progress((made / duration).clamp(0.0, 1.0));
    let done = make(work.args, work.dir, work.limit, tools, share, cancel).await?;
    if done.status.success() {
        return Ok(work.dir.join(VIDEO));
    }
    let last = done.stderr.lines().last().unwrap_or("no reason given");
    let code = match done.stderr.contains("No space left on device") {
        true => ErrorCode::DiskFull,
        false => work.failed,
    };
    Err(CommandError::new(code, format!("FFmpeg: {last}")).into())
}

/// An error when `needed` bytes don't fit in the disk of `dir`. May block (disk).
pub fn room(dir: &Path, needed: u64) -> Result<(), CommandError> {
    if fits(dir, needed) {
        return Ok(());
    }
    let why = format!("it takes about {} MB", needed / 1_000_000);
    Err(CommandError::new(ErrorCode::DiskFull, why))
}

/// Puts the captions in a picture of that width and height.
pub fn filter((width, height): (u32, u32)) -> String {
    // In a tall video the letters would be as tall as in a screen of that height.
    let letters = LETTERS * f64::from(width.min(height)) / f64::from(height.max(1));
    format!("subtitles={TEXT}:force_style='FontSize={letters:.1}'")
}

/// `video.mp4` → `video (subtítulos es).mp4`. A name such as `video.es.mp4` would make players put
/// `video.es.srt` on top of what is in the picture already.
pub fn place(media: &Path, language: Option<&str>, english: bool) -> PathBuf {
    let word = if english { "captions" } else { "subtítulos" };
    let language = language.map_or_else(String::new, |language| format!(" {language}"));
    beside(media, &format!(" ({word}{language}).mp4"))
}

/// The last video made of `media` with the captions in `language`, whatever language ymd was in.
/// May block (disk).
pub fn made(media: &Path, language: Option<&str>) -> Option<PathBuf> {
    last_of([false, true].map(|english| place(media, language, english)))
}

/// A video of the catalog, to make it again with its captions.
#[derive(Debug, PartialEq)]
pub struct Film {
    /// In seconds.
    pub duration: f64,
    /// Width and height, as it is seen.
    frame: (u32, u32),
    /// Its sound can go as it is, or there is none.
    keeps_sound: bool,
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
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    #[serde(default)]
    disposition: HashMap<String, i64>,
    #[serde(default)]
    side_data_list: Vec<Side>,
}

#[derive(Deserialize)]
struct Side {
    rotation: Option<f64>,
}

#[derive(Deserialize)]
struct Format {
    duration: Option<String>,
}

impl Stream {
    fn is(&self, kind: &str) -> bool {
        self.codec_type.as_deref() == Some(kind)
    }

    /// Not the image that some files carry.
    fn is_video(&self) -> bool {
        let is_cover = self.disposition.get("attached_pic") == Some(&1);
        self.is("video") && !is_cover
    }

    /// As it is seen: a phone writes down which way it was held.
    fn frame(&self) -> Option<(u32, u32)> {
        let (width, height) = self.width.zip(self.height)?;
        let mut turns = self.side_data_list.iter().filter_map(|side| side.rotation);
        let lies = turns.any(|turn| (turn.abs() % 180.0 - 90.0).abs() < 45.0);
        Some(if lies {
            (height, width)
        } else {
            (width, height)
        })
    }
}

impl Film {
    pub async fn look(
        file: &Path,
        tools: &Tools,
        cancel: impl Future<Output = ()>,
    ) -> Result<Self, Stop> {
        let entries = "format=duration:stream=codec_type,codec_name,width,height\
                       :stream_disposition=attached_pic:stream_side_data=rotation";
        let mut args: Vec<String> = ["-v", "error", "-show_entries", entries, "-of", "json"]
            .map(String::from)
            .to_vec();
        args.extend(["-i".into(), format!("file:{}", file.to_string_lossy())]);
        let done = ask("ffprobe", &args, LIMIT, tools, cancel).await?;
        Self::of(&done.stdout).ok_or_else(|| {
            let why = done.stderr.lines().last().unwrap_or("it has no video");
            let why = format!("FFprobe could not read the file: {why}");
            CommandError::new(ErrorCode::VideoFailed, why).into()
        })
    }

    fn of(json: &[u8]) -> Option<Self> {
        let probe: Probe = serde_json::from_slice(json).ok()?;
        let duration = probe.format?.duration?.parse().ok();
        let sound = probe.streams.iter().find(|stream| stream.is("audio"));
        // MP4 can hold more than what a television or a phone understands in it, such as Opus.
        let known = |codec: &str| matches!(codec, "aac" | "mp3");
        Some(Self {
            duration: duration.filter(|s: &f64| s.is_finite() && *s > 0.0)?,
            frame: probe.streams.iter().find(|s| s.is_video())?.frame()?,
            keeps_sound: sound.is_none_or(|s| s.codec_name.as_deref().is_some_and(known)),
        })
    }

    /// In milliseconds.
    pub fn length(&self) -> u64 {
        (self.duration * 1000.0).round() as u64
    }

    pub fn limit(&self) -> Duration {
        let slowest = Duration::try_from_secs_f64(self.duration * SLOWEST);
        LIMIT.saturating_add(slowest.unwrap_or(Duration::MAX))
    }

    /// Bytes the new one takes, more or less, when this one takes `size`. An encoder that is told
    /// how good it has to look does not say it before, and what a site has is often in a codec that
    /// takes half. If it is more, FFmpeg says that the disk is full.
    pub fn needed(size: u64) -> u64 {
        size.saturating_mul(2)
    }

    /// The same picture, as large and with the same frames. The chapters and the tags go too: it is
    /// what FFmpeg does when nobody says otherwise.
    pub fn args(&self, video: &Path) -> Vec<String> {
        let video = format!("file:{}", video.to_string_lossy());
        // This format has its colors in pairs of pixels, and there are videos with an odd side.
        let filter = format!("crop=trunc(iw/2)*2:trunc(ih/2)*2,{}", filter(self.frame));
        let picture = [
            "-i", &video, "-map", "0:V:0", "-map", "0:a:0?", "-vf", &filter, "-c:v", "libx264",
            "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p",
        ];
        let sound: &[&str] = if self.keeps_sound {
            &["-c:a", "copy"]
        } else {
            &["-c:a", "aac", "-b:a", SOUND, "-ac", "2"]
        };
        let end = ["-movflags", "+faststart", "-y", VIDEO];
        let all = picture.iter().chain(sound).chain(&end);
        all.map(|arg| (*arg).to_owned()).collect()
    }
}

#[cfg(test)]
mod tests;
