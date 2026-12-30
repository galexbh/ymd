//! What goes out of a song that is sung here for others, ten times a second, and what comes in of one
//! that is sung somewhere else ([`crate::rooms`]). Nothing here knows how it travels.

use crate::model::{LineVerdict, SingScore};
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use base64::engine::DecodePaddingMode;
use base64::{alphabet, Engine};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::VecDeque;
use std::fmt;

/// The packets of sound that there are in a beat, and the moments of who sings that fit in it.
pub const PACKETS: usize = 5;
pub const NOTES: usize = 4;
/// Each beat tells the last lines that are over again, so that one that gets lost takes none with it.
pub const LINES: usize = 4;
/// The beats that can wait to be heard: a minute.
const WAITING: usize = 600;
/// The largest packet that Opus has, in bytes.
const PACKET_MAX: usize = 1275;

/// With or without what fills the last letters.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// 20 ms of a voice, compressed with Opus. It goes in base64 to the program and from it.
#[derive(Clone, PartialEq, Eq)]
pub struct Packet(pub Vec<u8>);

/// It is what somebody said: no log can have it.
impl fmt::Debug for Packet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Packet({} bytes)", self.0.len())
    }
}

impl Serialize for Packet {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&BASE64.encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for Packet {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = std::borrow::Cow::<'de, str>::deserialize(deserializer)?;
        let bytes = BASE64.decode(text.as_bytes()).ok();
        let packet = bytes.filter(|bytes| (1..=PACKET_MAX).contains(&bytes.len()));
        // The error says nothing of what it was.
        let wrong = || serde::de::Error::custom("that is not a packet of sound");
        packet.map(Self).ok_or_else(wrong)
    }
}

/// A moment of who sings, as [`crate::model::SingVoice`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Voice {
    pub ms: u64,
    pub note: Option<f64>,
    pub level: f64,
    pub heard: bool,
}

/// A tenth of a second of somebody who sings.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Beat {
    /// The place of the song where its sound begins.
    pub ms: u64,
    pub paused: bool,
    /// The song got to its end.
    pub over: bool,
    pub points: u32,
    pub hits: u32,
    pub best: Option<u32>,
    /// The last ones that are over, up to [`LINES`].
    pub lines: Vec<LineVerdict>,
    /// Up to [`NOTES`].
    pub notes: Vec<Voice>,
    /// Up to [`PACKETS`]. Nothing if who sings does not want to be heard.
    pub opus: Vec<Packet>,
}

/// Makes the beats of who sings here.
#[derive(Default)]
pub struct Maker {
    notes: VecDeque<Voice>,
    lines: VecDeque<LineVerdict>,
}

fn keep<T>(list: &mut VecDeque<T>, one: T, most: usize) {
    if list.len() >= most {
        list.pop_front();
    }
    list.push_back(one);
}

impl Maker {
    pub fn voice(&mut self, voice: Voice) {
        keep(&mut self.notes, voice, NOTES);
    }

    pub fn line(&mut self, line: LineVerdict) {
        keep(&mut self.lines, line, LINES);
    }

    /// The points start again, from another place.
    pub fn restart(&mut self) {
        self.notes.clear();
        self.lines.clear();
    }

    pub fn beat(&mut self, ms: u64, score: Option<&SingScore>, mut opus: Vec<Packet>) -> Beat {
        opus.truncate(PACKETS);
        Beat {
            ms,
            paused: false,
            over: false,
            points: score.map_or(0, |score| score.points),
            hits: score.map_or(0, |score| score.hits),
            best: score.and_then(|score| score.best),
            lines: self.lines.iter().copied().collect(),
            notes: self.notes.drain(..).collect(),
            opus,
        }
    }
}

/// The beats of somebody else that did not sound here yet: what is seen has to go with what is
/// heard, and not with what has just come.
#[derive(Default)]
pub struct Coming {
    beats: VecDeque<Beat>,
    /// The last line that was told.
    line: Option<LineVerdict>,
}

impl Coming {
    pub fn push(&mut self, beat: Beat) {
        keep(&mut self.beats, beat, WAITING);
    }

    /// What was sung until this place, in order.
    pub fn until(&mut self, ms: u64) -> Vec<Beat> {
        let sung = self.beats.iter().take_while(|beat| beat.ms <= ms).count();
        self.beats.drain(..sung).collect()
    }

    /// The lines of a beat that were not told yet, in order.
    pub fn new_lines(&mut self, beat: &Beat) -> Vec<LineVerdict> {
        let told = self.line.and_then(|line| {
            let told = beat.lines.iter().rposition(|other| *other == line)?;
            Some(told + 1)
        });
        let lines = beat.lines.get(told.unwrap_or(0)..).unwrap_or_default();
        self.line = lines.last().copied().or(self.line);
        lines.to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SingVerdict;
    use pretty_assertions::assert_eq;

    #[test]
    fn a_packet_goes_in_base64_and_is_never_shown() {
        let packet = Packet(b"foob".to_vec());
        assert_eq!(serde_json::to_string(&packet).unwrap(), r#""Zm9vYg==""#);
        for text in [r#""Zm9vYg==""#, r#""Zm9vYg""#] {
            assert_eq!(serde_json::from_str::<Packet>(text).unwrap(), packet);
        }
        assert_eq!(format!("{packet:?}"), "Packet(4 bytes)");
        let long = serde_json::to_string(&Packet(vec![0; PACKET_MAX + 1])).unwrap();
        for text in [r#""""#, r#""secret!""#, "7", &long] {
            let e = serde_json::from_str::<Packet>(text).unwrap_err();
            assert!(!e.to_string().contains("secret"), "{e}");
        }
    }

    fn line(line: u32) -> LineVerdict {
        let verdict = SingVerdict::Good;
        LineVerdict { line, verdict }
    }

    fn voice(ms: u64) -> Voice {
        Voice {
            ms,
            note: Some(60.0),
            level: 0.5,
            heard: true,
        }
    }

    #[test]
    fn a_beat_has_what_was_sung_since_the_last_one() {
        let mut maker = Maker::default();
        for ms in 0..6 {
            maker.voice(voice(ms));
            maker.line(line(ms as u32));
        }
        let score = SingScore {
            points: 700,
            hits: 9,
            last: Some(line(5)),
            best: Some(1),
            record: false,
        };
        let packet = Packet(vec![1; 60]);
        let beat = maker.beat(100, Some(&score), vec![packet; 9]);
        assert_eq!((beat.points, beat.hits, beat.best), (700, 9, Some(1)));
        assert_eq!(beat.notes, [2, 3, 4, 5].map(voice));
        assert_eq!(beat.lines, [2, 3, 4, 5].map(line));
        assert_eq!(beat.opus.len(), PACKETS);
        let next = maker.beat(200, None, vec![]);
        assert_eq!((next.notes.len(), next.lines.len()), (0, 4));
        maker.restart();
        assert_eq!(maker.beat(0, None, vec![]), Beat::default());
    }

    /// Of what comes in, nothing is seen before it is heard, and each line is told once although
    /// some beats got lost.
    #[test]
    fn what_comes_waits_for_its_place() {
        let mut coming = Coming::default();
        let beat = |ms, lines: &[u32]| Beat {
            ms,
            lines: lines.iter().copied().map(line).collect(),
            ..Beat::default()
        };
        for (ms, lines) in [(0, &[][..]), (100, &[0]), (200, &[0, 1]), (500, &[1, 2, 3])] {
            coming.push(beat(ms, lines));
        }
        let mut told = |until: u64| -> Vec<(u64, Vec<u32>)> {
            let beats = coming.until(until);
            let told = beats.iter().map(|beat| {
                let lines = coming.new_lines(beat);
                (beat.ms, lines.iter().map(|line| line.line).collect())
            });
            told.collect()
        };
        assert_eq!(told(50), [(0, vec![])]);
        assert_eq!(told(99), []);
        assert_eq!(told(250), [(100, vec![0]), (200, vec![1])]);
        assert_eq!(told(5000), [(500, vec![2, 3])]);
        // Nobody can fill the memory of this computer.
        for ms in 0..10_000 {
            coming.push(beat(ms, &[]));
        }
        assert_eq!(coming.until(u64::MAX).len(), WAITING);
    }
}
