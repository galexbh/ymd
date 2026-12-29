//! Which quality of a video a bot can send.

use crate::model::{FormatInfo, ProbeResult};
use crate::settings::FIT_HEIGHTS;

/// Of the limit: the site rounds what it says, and joining video and audio adds a little.
const ROOM: f64 = 0.94;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    pub height: u32,
    /// Bytes, more or less.
    pub size: u64,
}

/// The best one that takes less than `limit`, lower than `below`. Nothing if the site doesn't say
/// how large they are.
pub fn best(probe: &ProbeResult, below: Option<u32>, limit: u64) -> Option<Fit> {
    let most = limit as f64 * ROOM;
    let lower = |height: &u32| below.is_none_or(|below| *height < below);
    FIT_HEIGHTS.into_iter().filter(lower).find_map(|height| {
        let (tallest, size) = size_of(&probe.formats, height)?;
        // The next one is the same video, and says better what it is.
        let next = FIT_HEIGHTS.into_iter().find(|h| *h < height);
        let same = next.is_some_and(|next| tallest <= next);
        (!same && size as f64 <= most).then_some(Fit { height, size })
    })
}

/// What yt-dlp downloads for a smaller copy of `height` (`ytdlp::args`): of what says its size, the
/// tallest video that is not taller, in MP4 if there is one, and the best sound in stereo. Of the
/// ones it could choose, the largest. Returns its height too.
fn size_of(formats: &[FormatInfo], height: u32) -> Option<(u32, u64)> {
    let sized = || formats.iter().filter_map(|f| Some((f, f.filesize?)));
    let videos = || sized().filter(|(f, _)| f.vcodec.is_some());
    let tallest = videos().filter_map(|(f, _)| f.height);
    let tallest = tallest.filter(|h| *h <= height).max()?;

    let is_sound = |f: &FormatInfo| f.vcodec.is_none() && f.acodec.is_some();
    let sounds = sized().filter(|(f, _)| is_sound(f) && f.channels.is_none_or(|c| c <= 2));
    let sound = match formats.iter().any(is_sound) {
        true => largest(sounds.map(|(f, size)| (&*f.ext, size)), "m4a"),
        false => Some(0),
    };
    let videos = videos().filter(|(f, _)| f.height == Some(tallest));
    let whole = videos.filter_map(|(f, size)| match f.acodec {
        Some(_) => Some((&*f.ext, size)),
        None => Some((&*f.ext, size.saturating_add(sound?))),
    });
    Some((tallest, largest(whole, "mp4")?))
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
        let fit = |below| best(&probe, below, 50 * MB).map(|f| (f.height, f.size / MB));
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
        assert_eq!(best(&near, None, 50 * MB).map(|f| f.height), Some(360));
    }

    #[test]
    fn a_video_with_its_sound_adds_nothing() {
        let mut whole = video(406, "mp4", Some(30 * MB));
        whole["acodec"] = json!("mp4a");
        let found = best(&probe(&[whole, audio("m4a", 40 * MB)]), None, 50 * MB);
        // The name is the one of the quality, and not all the videos have its height.
        let expected = Fit {
            height: 480,
            size: 30 * MB,
        };
        assert_eq!(found, Some(expected));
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
        let size = |probe: &ProbeResult| best(probe, None, 50 * MB).map(|f| f.size / MB);
        assert_eq!(size(&found), Some(25));

        let mut surround = found.formats[3].clone();
        (surround.channels, surround.filesize) = (Some(6), Some(29 * MB));
        found.formats.push(surround);
        assert_eq!(size(&found), Some(25));
        found.formats[3].filesize = Some(u64::MAX);
        assert_eq!(size(&found), None);
    }

    #[test]
    fn without_sizes_there_is_nothing_to_offer() {
        let unknown = probe(&[video(720, "mp4", None), audio("m4a", MB)]);
        assert_eq!(best(&unknown, None, 50 * MB), None);
        assert_eq!(best(&probe(&[]), None, 50 * MB), None);
    }
}
