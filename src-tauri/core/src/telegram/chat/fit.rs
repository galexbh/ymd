//! The qualities of a video, and which ones a bot can send.

use crate::model::{FormatInfo, ProbeResult};
use crate::settings::FIT_HEIGHTS;

/// Of the limit: the site rounds what it says, and joining video and audio adds a little.
const ROOM: f64 = 0.94;

/// A quality of a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    /// The one to ask for: its name.
    pub height: u32,
    /// The one of the video. It is lower in the ones that are wider than a screen.
    pub real: u32,
    /// Bytes, more or less. Nothing if the site doesn't say it.
    pub size: Option<u64>,
    /// The ones of the lightest it could be in any format.
    pub least: Option<u64>,
}

impl Fit {
    /// Whether a bot that sends up to `limit` can send it, as far as anybody knows.
    pub fn goes_in(&self, limit: u64) -> bool {
        let most = limit as f64 * ROOM;
        self.size.is_none_or(|size| size as f64 <= most)
    }
}

/// The ones there are, the best one first.
pub fn all(probe: &ProbeResult) -> Vec<Fit> {
    let heights = FIT_HEIGHTS.into_iter();
    let fits = heights.filter_map(|height| {
        let fit = match sized(&probe.formats, height) {
            Some(fit) => fit,
            None => Fit {
                height,
                real: tallest(&probe.formats, height)?,
                size: None,
                least: None,
            },
        };
        // The next one is the same video, and says better what it is.
        let next = FIT_HEIGHTS.into_iter().find(|h| *h < height);
        let same = next.is_some_and(|next| fit.real <= next);
        (!same).then_some(fit)
    });
    fits.collect()
}

/// Whether a preset of the person's, for videos of up to `most`, gets one of these that a bot that
/// sends up to `limit` can send, as far as anybody knows. It takes whatever format it says, so only
/// the lightest one counts.
pub fn gives(fits: &[Fit], most: Option<u32>, limit: u64) -> bool {
    let mut fits = fits.iter();
    let fit = fits.find(|fit| most.is_none_or(|most| fit.real <= most));
    fit.is_some_and(|fit| fit.least.is_none_or(|least| least <= limit))
}

/// The best one that takes less than `limit`, lower than `below`, and what it takes. Nothing if the
/// site doesn't say how large they are.
pub fn best(probe: &ProbeResult, below: Option<u32>, limit: u64) -> Option<(u32, u64)> {
    let lower = |fit: &Fit| below.is_none_or(|below| fit.height < below);
    let mut fits = all(probe).into_iter().filter(lower);
    fits.find_map(|fit| {
        fit.size
            .filter(|_| fit.goes_in(limit))
            .map(|size| (fit.height, size))
    })
}

/// The tallest video that is not taller than `height`.
fn tallest(formats: &[FormatInfo], height: u32) -> Option<u32> {
    let videos = formats.iter().filter(|f| f.vcodec.is_some());
    videos
        .filter_map(|f| f.height)
        .filter(|h| *h <= height)
        .max()
}

/// What yt-dlp downloads for a copy of `height` (`ytdlp::args`): of what says its size, the
/// tallest video that is not taller, in MP4 if there is one, and the best sound in stereo. Of the
/// ones it could choose, the largest.
fn sized(formats: &[FormatInfo], height: u32) -> Option<Fit> {
    let sized = || formats.iter().filter_map(|f| Some((f, f.filesize?)));
    let videos = || sized().filter(|(f, _)| f.vcodec.is_some());
    let tallest = videos().filter_map(|(f, _)| f.height);
    let real = tallest.filter(|h| *h <= height).max()?;

    let is_sound = |f: &FormatInfo| f.vcodec.is_none() && f.acodec.is_some();
    let sounds = || sized().filter(|(f, _)| is_sound(f));
    let stereo = sounds().filter(|(f, _)| f.channels.is_none_or(|c| c <= 2));
    let sound = match formats.iter().any(is_sound) {
        true => largest(stereo.map(|(f, size)| (&*f.ext, size)), "m4a"),
        false => Some(0),
    };
    let videos = || videos().filter(|(f, _)| f.height == Some(real));
    let whole = videos().filter_map(|(f, size)| match f.acodec {
        Some(_) => Some((&*f.ext, size)),
        None => Some((&*f.ext, size.saturating_add(sound?))),
    });
    let lightest = sounds().map(|(_, size)| size).min().unwrap_or(0);
    let least = videos().map(|(f, size)| match f.acodec {
        Some(_) => size,
        None => size.saturating_add(lightest),
    });
    Some(Fit {
        height,
        real,
        size: Some(largest(whole, "mp4")?),
        least: least.min(),
    })
}

/// The size of the largest one with that extension, or of all of them if there is none.
fn largest<'a>(files: impl Iterator<Item = (&'a str, u64)>, extension: &str) -> Option<u64> {
    let largest = files.max_by_key(|(ext, size)| (*ext == extension, *size));
    largest.map(|(_, size)| size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const MB: u64 = 1_000_000;

    fn probe(formats: &[Value]) -> ProbeResult {
        serde_json::from_value(json!({
            "kind": "video", "url": "https://example.com/a", "id": "a", "site": null,
            "title": "Una", "uploader": null, "duration": 100.0, "thumbnail": null,
            "extractor": null, "formats": formats, "maxHeight": 1080, "entries": [],
        }))
        .unwrap()
    }

    fn video(height: u32, ext: &str, size: Option<u64>) -> Value {
        json!({
            "formatId": "v", "ext": ext, "height": height, "fps": null, "vcodec": "avc1",
            "acodec": null, "abr": null, "filesize": size, "note": null,
        })
    }

    fn audio(ext: &str, size: u64) -> Value {
        json!({
            "formatId": "a", "ext": ext, "height": null, "fps": null, "vcodec": null,
            "acodec": "mp4a", "abr": 128.0, "filesize": size, "note": null,
        })
    }

    #[test]
    fn it_offers_the_best_one_that_fits() {
        let formats = [
            audio("m4a", 4 * MB),
            audio("webm", 9 * MB),
            video(1080, "mp4", Some(200 * MB)),
            video(720, "mp4", Some(60 * MB)),
            video(480, "mp4", Some(27 * MB)),
            // yt-dlp would take the MP4.
            video(480, "webm", Some(48 * MB)),
            video(360, "mp4", Some(12 * MB)),
        ];
        let probe = probe(&formats);
        let fit = |below| best(&probe, below, 50 * MB).map(|(h, size)| (h, size / MB));
        assert_eq!(fit(None), Some((480, 31)));
        assert_eq!(fit(Some(480)), Some((360, 16)));
        assert_eq!(fit(Some(144)), None);
        assert_eq!(best(&probe, None, 10 * MB), None);
    }

    #[test]
    fn it_leaves_some_room() {
        let near = probe(&[
            video(720, "mp4", Some(49 * MB)),
            video(360, "mp4", Some(20 * MB)),
        ]);
        assert_eq!(best(&near, None, 50 * MB).map(|(h, _)| h), Some(360));
    }

    #[test]
    fn a_video_with_its_sound_adds_nothing() {
        let mut whole = video(406, "mp4", Some(30 * MB));
        whole["acodec"] = json!("mp4a");
        let found = best(&probe(&[whole, audio("m4a", 40 * MB)]), None, 50 * MB);
        // The name is the one of the quality, and not all the videos have its height.
        assert_eq!(found, Some((480, 30 * MB)));
    }

    /// As YouTube has them: with its sound or without it, and in stereo or not.
    #[test]
    fn it_counts_the_largest_it_could_be() {
        let mut whole = video(360, "mp4", Some(20 * MB));
        whole["acodec"] = json!("mp4a");
        let silent = video(360, "mp4", Some(15 * MB));
        let unknown = video(360, "mp4", None);
        let formats = [whole, silent, unknown, audio("m4a", 10 * MB)];
        let mut found = probe(&formats);
        let size = |probe: &ProbeResult| best(probe, None, 50 * MB).map(|(_, size)| size / MB);
        assert_eq!(size(&found), Some(25));

        let mut surround = found.formats[3].clone();
        (surround.channels, surround.filesize) = (Some(6), Some(29 * MB));
        found.formats.push(surround);
        assert_eq!(size(&found), Some(25));
        found.formats[3].filesize = Some(u64::MAX);
        assert_eq!(size(&found), None);
    }

    #[test]
    fn it_finds_the_qualities_there_are() {
        let seen = |formats: &[Value]| {
            let all = all(&probe(formats)).into_iter();
            all.map(|f| (f.height, f.real, f.size.map(|size| size / MB)))
                .collect::<Vec<_>>()
        };
        let sized = [
            audio("m4a", 4 * MB),
            video(2160, "webm", Some(900 * MB)),
            // Wider than a screen.
            video(816, "mp4", Some(90 * MB)),
            video(360, "mp4", Some(12 * MB)),
        ];
        assert_eq!(
            seen(&sized),
            [
                (2160, 2160, Some(904)),
                (1080, 816, Some(94)),
                (360, 360, Some(16))
            ]
        );
        let unknown = [video(1080, "mp4", None), video(720, "mp4", None)];
        assert_eq!(seen(&unknown), [(1080, 1080, None), (720, 720, None)]);
        assert_eq!(seen(&[audio("m4a", 4 * MB)]), []);
    }

    #[test]
    fn what_does_not_say_its_size_may_fit() {
        let fit = |size| Fit {
            height: 480,
            real: 480,
            size,
            least: size,
        };
        assert!(fit(None).goes_in(50 * MB) && fit(Some(47 * MB)).goes_in(50 * MB));
        assert!(!fit(Some(48 * MB)).goes_in(50 * MB));
    }

    /// The preset says which one it takes, and here only the site is known.
    #[test]
    fn a_preset_is_left_out_when_not_even_the_lightest_fits() {
        let formats = [
            audio("m4a", 4 * MB),
            audio("webm", 2 * MB),
            video(1080, "mp4", Some(90 * MB)),
            video(1080, "webm", Some(60 * MB)),
            video(720, "mp4", Some(70 * MB)),
            video(720, "webm", Some(48 * MB)),
            video(360, "mp4", Some(12 * MB)),
        ];
        let fits = all(&probe(&formats));
        let gives = |most, limit| gives(&fits, most, limit * MB);
        // The MP4 of 720p does not fit, and the WebM does.
        assert_eq!(fits[1].size, Some(74 * MB));
        assert!(gives(Some(720), 50) && !gives(Some(720), 49));
        assert!(!gives(Some(1080), 50) && !gives(None, 50) && gives(None, 62));
        // Between two qualities it gets the lower one, and below all of them, none.
        assert!(gives(Some(480), 14) && !gives(Some(480), 13));
        assert!(!gives(Some(240), 2000));
    }

    #[test]
    fn a_preset_may_fit_when_nobody_knows() {
        let unknown = all(&probe(&[video(720, "mp4", None), audio("m4a", MB)]));
        assert!(gives(&unknown, None, MB) && gives(&unknown, Some(720), MB));
        assert!(!gives(&[], None, 50 * MB));
        // Of the sound it is not known: the video alone is too large, or not.
        let mut silent = audio("m4a", 0);
        silent["filesize"] = json!(null);
        let formats = [video(720, "mp4", Some(48 * MB)), silent];
        let fits = all(&probe(&formats));
        assert!(gives(&fits, None, 50 * MB));
    }

    #[test]
    fn without_sizes_there_is_nothing_to_offer() {
        let unknown = probe(&[video(720, "mp4", None), audio("m4a", MB)]);
        assert_eq!(best(&unknown, None, 50 * MB), None);
        assert_eq!(best(&probe(&[]), None, 50 * MB), None);
    }
}
