//! Whether somebody sings in the original of a song, out of the two tracks that the separator
//! leaves. One that is already a karaoke has no voice: there is nothing to compare who sings with.
//!
//! What tells it is how loud the track of the voice is next to that of the music. Its notes do not:
//! what is left there of a guitar has notes too, and somebody who raps has few.

use crate::separate::media::track_size;
use std::io::{self, Read};

/// Milliseconds of each moment.
const MOMENT: u64 = 200;
/// A voice is not quieter than the music by more than this: 15 decibels.
const QUIETER: f64 = 0.0316;
/// The share of the song in which there has to be one. A voice that comes in for a while is enough:
/// it is better to give points in a song with too little of it than to refuse them in one that has.
const ENOUGH: f64 = 0.05;

/// How loud each moment of a track is, as power. May block (disk).
pub fn loudness(track: impl Read) -> io::Result<Vec<f64>> {
    let long = track_size(1000) * MOMENT / 1000;
    let mut track = io::BufReader::new(track);
    let mut moments = Vec::new();
    let mut moment = Vec::new();
    loop {
        moment.clear();
        track.by_ref().take(long).read_to_end(&mut moment)?;
        let (samples, _) = moment.as_chunks();
        if samples.is_empty() {
            return Ok(moments);
        }
        let power = |sample: &[u8; 2]| (f64::from(i16::from_le_bytes(*sample)) / 32768.0).powi(2);
        let sum: f64 = samples.iter().map(power).sum();
        moments.push(sum / samples.len() as f64);
    }
}

/// Whether somebody sings, out of how loud each moment of the two tracks is.
pub fn has_voice(voice: &[f64], music: &[f64]) -> bool {
    let usual = music.iter().sum::<f64>() / music.len().max(1) as f64;
    let sung = voice.iter().filter(|power| **power > usual * QUIETER);
    sung.count() as f64 > voice.len() as f64 * ENOUGH
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    /// A track of moments that sound as much as each of `parts`, in decibels under the loudest.
    fn moments(parts: &[(usize, f64)]) -> Vec<f64> {
        let part = |(count, under): &(usize, f64)| vec![10f64.powf(-under / 10.0); *count];
        parts.iter().flat_map(part).collect()
    }

    /// Those numbers are of real songs: `docs/specs/karaoke.md`.
    #[test]
    fn a_karaoke_is_told_by_how_quiet_its_voice_is() {
        let music = moments(&[(1000, 12.0)]);
        for (voice, sung) in [
            // The quietest one with a voice, and one who only sings in a few lines.
            (moments(&[(350, 20.0), (650, 60.0)]), true),
            (moments(&[(60, 20.0), (940, 60.0)]), true),
            // What is left of the music, all the time and now and then.
            (moments(&[(1000, 32.0)]), false),
            (moments(&[(40, 20.0), (960, 60.0)]), false),
        ] {
            assert_eq!(has_voice(&voice, &music), sung);
        }
    }

    /// Who sings alone has a voice, and a file where nothing sounds does not.
    #[test]
    fn a_track_can_have_nothing() {
        let (sound, silence) = (moments(&[(10, 12.0)]), vec![0.0; 10]);
        assert!(has_voice(&sound, &silence));
        assert!(!has_voice(&silence, &sound) && !has_voice(&silence, &silence));
        assert!(!has_voice(&[], &[]));
    }

    #[test]
    fn each_moment_of_a_track_has_its_loudness() {
        let long = track_size(MOMENT * 5) as usize / 5;
        assert_eq!(long, 35_280);
        let half = i16::MIN / 2;
        let loud = half.to_le_bytes().repeat(long / 2);
        let track = [loud.clone(), vec![0; long], loud[..100].to_vec()].concat();
        assert_eq!(loudness(track.as_slice()).unwrap(), [0.25, 0.0, 0.25]);
        assert_eq!(loudness(&[][..]).unwrap(), [0.0; 0]);
    }
}
