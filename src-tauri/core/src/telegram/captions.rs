//! A video with its captions in the picture, as large as it can be to fit in a chat. [`picture`]
//! puts them there.

use super::media::Limits;
use crate::addon::media::{source, LIMIT};
use crate::addon::Stop;
use crate::deps::Tools;
use crate::model::ErrorCode;
use crate::transcribe::cues::Cue;
use crate::transcribe::picture::{self, VIDEO};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// In seconds. A longer one takes more than anybody waits for with a phone in the hand.
const LONGEST: f64 = 2.0 * 60.0 * 60.0;
/// The sizes a video can have, and the bits a second of it needs to look well. The first one that
/// fits is the one it gets.
const SIZES: [(u32, u64); 2] = [(720, 700_000), (480, 150_000)];
/// The most a second gets, however much room there is.
const RATE_MAX: u64 = 4_000_000;
const SOUND: u64 = 128_000;
/// Of what a part may take: the file has more than the video and the sound.
const ROOM: f64 = 0.97;
/// How many seconds the encoder may borrow from the ones that come after.
const AHEAD: f64 = 2.0;

/// How a video goes with its captions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    /// The shorter side, at most: the one that gives a quality its name.
    side: u32,
    /// Bits of video in a second, at most.
    rate: u64,
}

/// Why the captions don't go in the picture.
#[derive(Debug, PartialEq, Eq)]
pub enum Unfit {
    Long,
    /// It would not fit, not even the smallest.
    Large,
}

impl Shape {
    /// The best one for a video of so many seconds.
    pub fn of(seconds: f64, limits: Limits) -> Result<Self, Unfit> {
        if seconds > LONGEST {
            return Err(Unfit::Long);
        }
        let bits = limits.part as f64 * 8.0 * ROOM;
        let rate = bits / (seconds + AHEAD) - SOUND as f64;
        // What is below zero is zero.
        let rate = (rate as u64).min(RATE_MAX);
        let fits = SIZES.into_iter().find(|(_, least)| rate >= *least);
        let (side, _) = fits.ok_or(Unfit::Large)?;
        Ok(Self { side, rate })
    }

    /// Bytes, at most.
    fn size(self, seconds: f64) -> u64 {
        ((self.rate + SOUND) as f64 / 8.0 * (seconds + AHEAD) / ROOM) as u64
    }
}

/// What there is to put together.
pub struct Work<'a> {
    pub video: &'a Path,
    /// In seconds.
    pub duration: f64,
    /// Width and height.
    pub frame: (u32, u32),
    pub cues: Vec<Cue>,
    pub shape: Shape,
    /// A folder of its own, that is there.
    pub dir: &'a Path,
}

/// Makes the video, and returns where it is. `progress` gets how much is done, from 0 to 1.
pub async fn put_in(
    work: Work<'_>,
    tools: &Tools,
    progress: impl FnMut(f64),
    cancel: impl Future<Output = ()>,
) -> Result<PathBuf, Stop> {
    let args = args(&work);
    let work = picture::Work {
        duration: work.duration,
        args: &args,
        needed: work.shape.size(work.duration),
        // Even an old computer takes less than what the video lasts, and the others wait for this.
        limit: LIMIT + Duration::from_secs_f64(work.duration.clamp(0.0, LONGEST)),
        failed: ErrorCode::TelegramFailed,
        cues: work.cues,
        dir: work.dir,
    };
    picture::put_in(work, tools, progress, cancel).await
}

fn args(work: &Work<'_>) -> Vec<String> {
    let Shape { side, rate } = work.shape;
    // Twice as many frames take twice as long, and nobody misses them in a chat. The first thing,
    // so that nothing is done with the ones that go.
    let frames = "fps='if(gt(source_fps,0),min(30,source_fps),30)'";
    let small =
        format!("scale=w='if(gte(iw,ih),-2,min({side},iw))':h='if(gte(iw,ih),min({side},ih),-2)'");
    let filter = format!("{frames},{small},{}", picture::filter(work.frame));
    let (most, ahead) = (rate.to_string(), ((rate as f64 * AHEAD) as u64).to_string());
    let sound = SOUND.to_string();
    let args = [
        "-map",
        "0:V:0",
        "-map",
        "0:a:0?",
        "-map_chapters",
        "-1",
        "-vf",
        &filter,
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-crf",
        "23",
        "-maxrate",
        &most,
        "-bufsize",
        &ahead,
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-b:a",
        &sound,
        "-ac",
        "2",
        "-movflags",
        "+faststart",
        "-y",
        VIDEO,
    ];
    let mut all = source(work.video).to_vec();
    all.extend(args.map(String::from));
    all
}

#[cfg(test)]
mod tests {
    use super::super::media::{BOT, DIRECT};
    use super::*;
    use crate::transcribe::cues;
    use pretty_assertions::assert_eq;

    #[test]
    fn a_video_gets_the_best_size_that_fits() {
        let minutes = |minutes: f64, limits| {
            let shape = Shape::of(minutes * 60.0, limits)?;
            assert!(shape.size(minutes * 60.0) <= limits.file, "{shape:?}");
            Ok(shape.side)
        };
        assert_eq!(minutes(4.0, BOT), Ok(720));
        assert_eq!(minutes(12.0, BOT), Ok(480));
        assert_eq!(minutes(20.0, BOT), Ok(480));
        assert_eq!(minutes(40.0, BOT), Err(Unfit::Large));
        assert_eq!(minutes(119.0, DIRECT), Ok(720));
        assert_eq!(minutes(121.0, DIRECT), Err(Unfit::Long));
        // Of a short one, no more than it needs.
        let short = Shape::of(10.0, BOT).unwrap();
        assert_eq!((short.side, short.rate), (720, RATE_MAX));
    }

    /// They are in the picture, and only while they are said. Run with `YMD_TEST_FFMPEG`, the folder
    /// it is in.
    #[tokio::test]
    #[ignore = "needs YMD_TEST_FFMPEG"]
    async fn real_ffmpeg_puts_them_in_the_picture() {
        let Some(ffmpeg) = std::env::var_os("YMD_TEST_FFMPEG").map(PathBuf::from) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let run = |args: &[&str]| {
            let out = std::process::Command::new(ffmpeg.join(crate::paths::exe_name("ffmpeg")))
                .current_dir(dir.path())
                .args(["-v", "error"])
                .args(args)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{args:?}: {said}");
            out.stdout
        };
        let tools = Tools {
            ffmpeg_dir: Some(ffmpeg.clone()),
            ..Tools::default()
        };
        for (frame, small) in [((1920, 1080), (1280, 720)), ((1080, 1920), (720, 1280))] {
            let name = "it's, [a]; b=c (1) %d.mp4";
            let black = format!("color=black:s={}x{}:r=60:d=4", frame.0, frame.1);
            let source = ["-f", "lavfi", "-i", &black, "-f", "lavfi", "-i", "sine=d=4"];
            run(&[&source[..], &["-c:v", "libx264", "-y", name]].concat());
            let text = "1\n00:00:01,000 --> 00:00:02,000\n{\\an8}¿Qué, 'no': [a]?\n";
            let video = dir.path().join(name);
            let work = Work {
                video: &video,
                duration: 4.0,
                frame,
                cues: cues::parse("srt", text, 4000).unwrap(),
                shape: Shape::of(4.0, BOT).unwrap(),
                dir: dir.path(),
            };
            let mut heard = Vec::new();
            let never = std::future::pending();
            let made = put_in(work, &tools, |share| heard.push(share), never).await;
            let made = made.map_err(|_| "FFmpeg failed").unwrap();
            assert_eq!(heard.last(), Some(&1.0), "{heard:?}");
            let made = made.to_string_lossy();
            let light = |at: &str| {
                // The lower half: what the text says of where to be is not heard.
                let half = "crop=iw:ih/2:0:ih/2,format=gray";
                let shot = ["-ss", at, "-i", &made, "-frames:v", "1", "-vf", half];
                let pixels = run(&[&shot[..], &["-f", "rawvideo", "-"]].concat());
                assert_eq!(pixels.len(), small.0 * small.1 / 2);
                pixels.iter().filter(|pixel| **pixel > 200).count()
            };
            assert!(light("1.5") > 500, "{}", light("1.5"));
            assert_eq!((light("0.5"), light("3")), (0, 0));
        }
    }

    #[test]
    fn nothing_of_the_video_is_in_the_filter() {
        let work = |frame| Work {
            video: Path::new("/v/it's, [a]; b:c=d (1).mp4"),
            duration: 60.0,
            frame,
            cues: Vec::new(),
            shape: Shape {
                side: 720,
                rate: 900_000,
            },
            dir: Path::new("/tmp/x"),
        };
        let filter = |frame| {
            let args = args(&work(frame));
            let at = args.iter().position(|arg| arg == "-vf").unwrap();
            args[at + 1].clone()
        };
        assert_eq!(
            filter((1920, 1080)),
            "fps='if(gt(source_fps,0),min(30,source_fps),30)',\
             scale=w='if(gte(iw,ih),-2,min(720,iw))':h='if(gte(iw,ih),min(720,ih),-2)',\
             subtitles=captions.srt:force_style='FontSize=18.0'"
        );
        assert!(filter((1080, 1920)).ends_with("force_style='FontSize=10.1'"));
        let args = args(&work((1920, 1080)));
        assert!(args.starts_with(&source(Path::new("/v/it's, [a]; b:c=d (1).mp4"))));
        assert_eq!(args.last().unwrap(), "video.mp4");
    }
}
