//! What everybody in a room sings the song of the host with: its lyrics, its melody and how loud its
//! music is. The sound is not here: each one has their own copy of it.
//!
//! - It travels as JSON of whole numbers, compressed ([`super::parts`]). It loses nothing: the
//!   pitches come in tenths of a semitone and the rest in hundredths from `ymd-karaoke` itself.
//! - What comes is from somebody else, so it goes through the same checks as a song of this computer,
//!   and its words, through those of any text.
//! - A copy can begin later than that of the host: everything is moved as much ([`Sheet::moved`]).

use crate::karaoke::library;
use crate::karaoke::lyrics;
use crate::karaoke::melody::{Melody, Moment, Note, STEP};
use crate::model::{LyricLine, LyricWord, LyricsMarks};
use serde::{Deserialize, Serialize};

const VERSION: u32 = 1;
/// How far out of the song a line can end, in milliseconds: compressing it changes its length.
const ROUNDING: u64 = 1000;

/// No `Debug`: it has the lyrics.
#[derive(Clone, PartialEq)]
pub struct Sheet {
    /// How long the song is.
    pub ms: u64,
    pub marks: LyricsMarks,
    pub lines: Vec<LyricLine>,
    pub melody: Melody,
    /// Ten values a second, from 0 to 1.
    pub loudness: Vec<f64>,
}

/// How it travels.
#[derive(Serialize, Deserialize)]
struct Written {
    version: u32,
    ms: u64,
    marks: LyricsMarks,
    lines: Vec<Line>,
    /// In tenths.
    pitch: Vec<Option<u16>>,
    /// In hundredths.
    sure: Vec<u8>,
    notes: Vec<(u64, u64, u16)>,
    loudness: Vec<u8>,
}

/// When it begins and ends, whether that is sure, and its words with their times.
type Line = (u64, u64, bool, Vec<(String, u64, u64)>);

fn whole(value: f64, parts: f64) -> f64 {
    (value * parts).round()
}

impl Sheet {
    pub fn write(&self) -> serde_json::Result<Vec<u8>> {
        // What it has was checked: every value fits.
        let tenths = |pitch: f32| whole(pitch.into(), 10.0) as u16;
        let hundredths = |value: f64| whole(value, 100.0) as u8;
        let lines = self.lines.iter().map(|line| {
            let words = line.words.iter();
            let words = words.map(|word| (word.text.clone(), word.start, word.end));
            (line.start, line.end, line.sure, words.collect())
        });
        let Melody { moments, notes } = &self.melody;
        let notes = notes.iter().filter_map(|note| {
            let (start, end) = (note.start.try_into().ok()?, note.end.try_into().ok()?);
            Some((start, end, tenths(note.pitch)))
        });
        serde_json::to_vec(&Written {
            version: VERSION,
            ms: self.ms,
            marks: self.marks,
            lines: lines.collect(),
            pitch: moments.iter().map(|m| m.pitch.map(tenths)).collect(),
            sure: moments.iter().map(|m| hundredths(m.sure.into())).collect(),
            notes: notes.collect(),
            loudness: self.loudness.iter().map(|l| hundredths(*l)).collect(),
        })
    }

    /// Nothing if it is not of a song that lasts `ms`, or that nobody could sing.
    pub fn read(text: &[u8], ms: u64) -> Option<Self> {
        let written: Written = serde_json::from_slice(text).ok()?;
        if written.version != VERSION || written.ms != ms {
            return None;
        }
        let tenths = |pitch: u16| f32::from(pitch) / 10.0;
        let pitch = written.pitch.into_iter().map(|p| p.map(tenths));
        let sure = written.sure.into_iter().map(f32::from);
        let notes = written.notes.into_iter();
        let notes = notes.map(|(start, end, pitch)| (start, end, tenths(pitch)));
        let (pitch, sure, notes) = (pitch.collect(), sure.collect(), notes.collect());
        let loudness = written.loudness.into_iter().map(|l| f64::from(l) / 100.0);
        let loudness: Vec<_> = loudness.collect();
        let sheet = Self {
            ms,
            marks: written.marks,
            lines: lines(written.lines, ms.checked_add(ROUNDING)?)?,
            melody: library::melody_of(ms, pitch, sure, notes).ok()?,
            loudness,
        };
        library::is_loudness(ms, &sheet.loudness).then_some(sheet)
    }

    /// For a copy that begins `later` than that of the host, in milliseconds, and lasts `total`. What
    /// is left out of it stays at its edge, so that each line keeps its place in the list.
    pub fn moved(&self, later: i64, total: u64) -> (Vec<LyricLine>, Melody) {
        let at = |ms: u64| ms.saturating_add_signed(later).min(total);
        let lines = self.lines.iter().map(|line| LyricLine {
            start: at(line.start),
            end: at(line.end),
            words: line
                .words
                .iter()
                .map(|word| LyricWord {
                    text: word.text.clone(),
                    start: at(word.start),
                    end: at(word.end),
                })
                .collect(),
            sure: line.sure,
        });
        let steps = later.div_euclid(STEP) + i64::from(later.rem_euclid(STEP) >= STEP / 2);
        let many = usize::try_from(steps.unsigned_abs()).unwrap_or(usize::MAX);
        let nobody = Moment {
            pitch: None,
            sure: 0.0,
        };
        let long = usize::try_from(total / STEP.unsigned_abs()).unwrap_or(usize::MAX);
        let moments = self.melody.moments.iter().copied();
        let moments: Vec<_> = if steps < 0 {
            moments.skip(many).take(long).collect()
        } else {
            let before = std::iter::repeat_n(nobody, many);
            before.chain(moments).take(long).collect()
        };
        let end = i64::try_from(total).unwrap_or(i64::MAX);
        let notes = self.melody.notes.iter().filter_map(|note| {
            let (start, end) = (note.start + later, (note.end + later).min(end));
            let start = start.max(0);
            (start < end).then_some(Note {
                start,
                end,
                ..*note
            })
        });
        let notes = notes.collect();
        (lines.collect(), Melody { moments, notes })
    }
}

/// The lines, if they are a text that ymd would take from anybody, in order and inside the song.
fn lines(written: Vec<Line>, total: u64) -> Option<Vec<LyricLine>> {
    let good = |(start, end): (u64, u64)| start <= end && end <= total;
    let lines = written.into_iter().map(|(start, end, sure, words)| {
        let words = words.into_iter().map(|(text, start, end)| {
            let clean = lyrics::plain(&text);
            (good((start, end)) && clean == text && !text.is_empty()).then_some(LyricWord {
                text,
                start,
                end,
            })
        });
        let words = words.collect::<Option<Vec<_>>>()?;
        (good((start, end)) && !words.is_empty()).then_some(LyricLine {
            start,
            end,
            words,
            sure,
        })
    });
    let lines = lines.collect::<Option<Vec<_>>>()?;
    let words = lines.iter().flat_map(|line| &line.words);
    lyrics::check(words.map(|word| word.text.as_str())).ok()?;
    let in_order = lines.is_sorted_by_key(|line| line.start);
    in_order.then_some(lines)
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::parts::{cut, Parts};
    use super::*;
    use crate::karaoke::LONGEST;

    pub fn line(words: &[(&str, u64, u64)]) -> LyricLine {
        let of = |(text, start, end): &(&str, u64, u64)| LyricWord {
            text: (*text).into(),
            start: *start,
            end: *end,
        };
        LyricLine {
            start: words[0].1,
            end: words[words.len() - 1].2,
            words: words.iter().map(of).collect(),
            sure: true,
        }
    }

    /// A song of `ms` that somebody sings from its first second to the last one.
    pub fn sheet(ms: u64) -> Sheet {
        let moments = (0..ms / 10).map(|n| {
            let sung = n >= 100 && n % 50 < 40;
            Moment {
                pitch: sung.then(|| (571 + (n * 7919) % 90) as f32 / 10.0),
                sure: if sung {
                    (70 + n % 30) as f32 / 100.0
                } else {
                    0.0
                },
            }
        });
        let notes = (1000..ms - 500).step_by(500).map(|start| Note {
            start: start as i64,
            end: start as i64 + 400,
            pitch: 57.1,
        });
        let lines = (1000..ms - 2000).step_by(2000).map(|start| {
            line(&[
                ("Ya", start, start + 400),
                ("no", start + 500, start + 900),
                ("quiero", start + 1000, start + 1400),
            ])
        });
        Sheet {
            ms,
            marks: LyricsMarks::Words,
            lines: lines.collect(),
            melody: Melody {
                moments: moments.collect(),
                notes: notes.collect(),
            },
            loudness: (0..ms / 100)
                .map(|n| (n * 37 % 101) as f64 / 100.0)
                .collect(),
        }
    }

    #[test]
    fn everybody_has_the_very_same_song() {
        let song = sheet(30_000);
        assert!(Sheet::read(&song.write().unwrap(), 30_000).unwrap() == song);
        assert!(Sheet::read(&song.write().unwrap(), 30_001).is_none());
    }

    /// The longest song there is goes in the parts that there can be.
    #[test]
    fn the_longest_song_fits() {
        let song = sheet(LONGEST);
        let parts = cut(&song.write().unwrap()).expect("it fits");
        let mut together = Parts::new(u16::try_from(parts.len()).unwrap()).unwrap();
        for (n, part) in (0..).zip(&parts) {
            assert!(together.add(n, part));
        }
        assert!(Sheet::read(&together.whole().unwrap(), LONGEST).unwrap() == song);
    }

    #[test]
    fn what_nobody_could_sing_is_not_read() {
        let text = String::from_utf8(sheet(10_000).write().unwrap()).unwrap();
        let read = |text: &str| Sheet::read(text.as_bytes(), 10_000);
        assert!(read(&text).is_some());
        for (from, to) in [
            (r#""version":1"#, r#""version":2"#),
            (r#"["Ya",1000,1400]"#, r#"["Y\u202ea",1000,1400]"#),
            (r#"["Ya",1000,1400]"#, r#"["",1000,1400]"#),
            (r#"["Ya",1000,1400]"#, r#"["Ya",1400,1000]"#),
            (r#"["Ya",1000,1400]"#, r#"["Ya",1000,99999]"#),
            ("[1000,2400,", "[9000,9000,"),
            ("[1000,1400,571]", "[1000,1400,9999]"),
            ("[1000,1400,571]", "[1000,800,571]"),
            (r#""sure":[0,"#, r#""sure":[101,"#),
            (r#""sure":[0,"#, r#""sure":["#),
            (r#""loudness":[0,"#, r#""loudness":[200,"#),
        ] {
            assert!(text.contains(from), "{from}");
            assert!(read(&text.replacen(from, to, 1)).is_none(), "{to}");
        }
        let long = "a".repeat(lyrics::CHARS_MAX + 1);
        assert!(read(&text.replacen("Ya", &long, 1)).is_none());
        for text in ["", "{}", "null"] {
            assert!(read(text).is_none());
        }
    }

    #[test]
    fn it_goes_with_a_copy_that_begins_later_or_sooner() {
        let song = sheet(10_000);
        let (lines, melody) = song.moved(1234, 20_000);
        assert_eq!((lines[0].start, lines[0].words[1].end), (2234, 3134));
        assert_eq!(melody.moments.len(), 1000 + 123);
        assert_eq!(melody.moments[123..], song.melody.moments);
        assert_eq!((melody.notes[0].start, melody.notes[0].end), (2234, 2634));

        let (lines, melody) = song.moved(-1200, 8_000);
        assert_eq!(lines.len(), song.lines.len());
        assert_eq!((lines[0].start, lines[0].words[0].end), (0, 200));
        assert_eq!(melody.moments[..], song.melody.moments[120..920]);
        assert_eq!((melody.notes[0].start, melody.notes[0].end), (0, 200));
        assert!(melody.notes.iter().all(|note| note.end <= 8_000));
        assert!(lines.iter().all(|line| line.end <= 8_000));

        assert!(song.moved(0, 10_000) == (song.lines.clone(), song.melody.clone()));
    }
}
