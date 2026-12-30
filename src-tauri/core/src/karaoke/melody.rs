//! What the original voice sings, and what of it is asked of whoever sings now.
//!
//! What a line asks for are its words. Where nobody knows when each word is sung, they are the notes
//! of the line, and the whole line if it has none. A part without a clear note only asks for a voice.
//! The points are counted with these parts ([`super::score`]), and what is drawn comes from them too.

use crate::model::{KaraokeNote, LyricLine, LyricsMarks};
use std::ops::RangeInclusive;

/// The milliseconds of a moment.
pub const STEP: i64 = 10;
/// The notes that there can be, in semitones: from under what can be heard to over any voice.
pub const NOTES: RangeInclusive<f32> = 0.0..=150.0;
/// A moment this sure has a clear note, and a part needs this share of them to have one.
const SURE: f32 = 0.7;
const CLEAR: f32 = 0.5;
/// What is left between two notes and is shorter than this is not drawn, in milliseconds.
const SLIVER: i64 = 80;

/// A moment of the melody. There is one for each [`STEP`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// In semitones.
    pub pitch: Option<f32>,
    /// How sure the pitch is, from 0 to 1.
    pub sure: f32,
}

impl Moment {
    pub fn is_clear(&self) -> bool {
        self.sure >= SURE && self.pitch.is_some()
    }
}

/// A note of the melody, in milliseconds and semitones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    pub start: i64,
    pub end: i64,
    pub pitch: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Melody {
    pub moments: Vec<Moment>,
    /// In order, and none over another.
    pub notes: Vec<Note>,
}

/// A part of a line that has to be sung, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub start: i64,
    pub end: i64,
}

fn ms(time: u64) -> i64 {
    i64::try_from(time).unwrap_or(i64::MAX)
}

/// Whether the times of the words of a line are known.
fn by_words(line: &LyricLine, marks: LyricsMarks) -> bool {
    marks == LyricsMarks::Words && line.sure
}

impl Melody {
    /// The notes with their middle in a line.
    fn of_line(&self, line: &LyricLine) -> &[Note] {
        let (start, end) = (ms(line.start), ms(line.end));
        let middle = |note: &Note| note.start + (note.end - note.start) / 2;
        let from = self.notes.partition_point(|note| middle(note) < start);
        let to = self.notes.partition_point(|note| middle(note) < end);
        self.notes.get(from..to).unwrap_or_default()
    }

    /// The notes that have something of what goes from one place to another.
    fn within(&self, from: i64, to: i64) -> &[Note] {
        let first = self.notes.partition_point(|note| note.end <= from);
        let last = self.notes.partition_point(|note| note.start < to);
        self.notes.get(first..last).unwrap_or_default()
    }

    /// What each line asks for, in order.
    pub fn asked(&self, lines: &[LyricLine], marks: LyricsMarks) -> Vec<Vec<Part>> {
        let part = |start: u64, end: u64| Part {
            start: ms(start),
            end: ms(end),
        };
        let asked = lines.iter().map(|line| {
            if by_words(line, marks) {
                let words = line.words.iter();
                return words.map(|word| part(word.start, word.end)).collect();
            }
            let notes = self.of_line(line).iter().map(|note| Part {
                start: note.start,
                end: note.end,
            });
            let notes: Vec<_> = notes.collect();
            if notes.is_empty() {
                vec![part(line.start, line.end)]
            } else {
                notes
            }
        });
        asked.collect()
    }

    /// What there is to draw of what is asked for, in order and with nothing over another.
    pub fn drawn(&self, lines: &[LyricLine], marks: LyricsMarks) -> Vec<KaraokeNote> {
        let mut notes: Vec<Note> = Vec::new();
        for line in lines {
            notes.extend(if by_words(line, marks) {
                self.within(ms(line.start), ms(line.end))
            } else {
                self.of_line(line)
            });
        }
        // Two lines that are sung at once can ask for the same one.
        notes.sort_by_key(|note| note.start);
        notes.dedup_by_key(|note| note.start);
        let mut parts = self.asked(lines, marks).concat();
        parts.retain(|part| clear(&self.moments, *part).is_none());
        parts.sort_by_key(|part| part.start);

        let mut bars: Vec<(i64, i64, Option<f32>)> = Vec::new();
        let mut from = 0;
        for Part { start, end } in parts {
            let taken = notes.partition_point(|note| note.end <= start);
            let taken = notes.iter().skip(taken);
            let taken = taken.take_while(|note| note.start < end);
            from = start.max(from);
            for (next, after) in taken.map(|note| (note.start, note.end)).chain([(end, end)]) {
                // A part can be as short as what is not worth drawing.
                if next - from >= SLIVER.min(end - start) && next > from {
                    bars.push((from, next, None));
                }
                from = from.max(after);
            }
        }
        bars.extend(notes.iter().map(|n| (n.start, n.end, Some(n.pitch))));
        bars.sort_by_key(|(start, ..)| *start);
        let bars = bars.into_iter().filter_map(|(start, end, pitch)| {
            Some(KaraokeNote {
                start: start.try_into().ok()?,
                end: end.try_into().ok()?,
                pitch: pitch.map(f64::from),
            })
        });
        bars.collect()
    }
}

/// The places of a part in the melody: its first moment, and the one after the last.
pub fn places(part: Part) -> (i64, i64) {
    let start = part.start.max(0) / STEP;
    (start, (part.end / STEP).max(start + 1))
}

/// How many moments of a part have a clear note. Nothing if they are few: it only asks for a voice.
pub fn clear(moments: &[Moment], part: Part) -> Option<f32> {
    let (start, end) = places(part);
    let clear = between(moments, start, end).filter(|moment| moment.is_clear());
    let clear = clear.count() as f32;
    (clear >= CLEAR * (end - start) as f32).then_some(clear)
}

/// The moments from one place to another, those that there are.
pub fn between(moments: &[Moment], from: i64, to: i64) -> impl Iterator<Item = &Moment> {
    let place = |place: i64| usize::try_from(place).unwrap_or(0).min(moments.len());
    moments
        .get(place(from)..place(to))
        .unwrap_or_default()
        .iter()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LyricWord;
    use pretty_assertions::assert_eq;

    fn line(words: &[(u64, u64)], sure: bool) -> LyricLine {
        let words: Vec<_> = words
            .iter()
            .map(|(start, end)| LyricWord {
                text: "la".into(),
                start: *start,
                end: *end,
            })
            .collect();
        LyricLine {
            start: words[0].start,
            end: words[words.len() - 1].end,
            words,
            sure,
        }
    }

    /// A melody with only those notes.
    fn melody(notes: &[(i64, i64, f32)]) -> Melody {
        let silence = Moment {
            pitch: None,
            sure: 0.0,
        };
        let mut moments = vec![silence; 1000];
        for (start, end, pitch) in notes {
            let (from, to) = ((start / STEP) as usize, (end / STEP) as usize);
            moments[from..to].fill(Moment {
                pitch: Some(*pitch),
                sure: 0.9,
            });
        }
        let note = |(start, end, pitch): &(i64, i64, f32)| Note {
            start: *start,
            end: *end,
            pitch: *pitch,
        };
        Melody {
            moments,
            notes: notes.iter().map(note).collect(),
        }
    }

    fn parts(parts: &[(i64, i64)]) -> Vec<Part> {
        let part = |(start, end): &(i64, i64)| Part {
            start: *start,
            end: *end,
        };
        parts.iter().map(part).collect()
    }

    fn bars(melody: &Melody, lines: &[LyricLine], marks: LyricsMarks) -> Vec<(u64, u64, bool)> {
        let drawn = melody.drawn(lines, marks).into_iter();
        drawn.map(|n| (n.start, n.end, n.pitch.is_some())).collect()
    }

    #[test]
    fn a_line_asks_for_its_words_or_for_its_notes() {
        let song = melody(&[
            (1000, 1400, 60.0),
            (1500, 1900, 62.0),
            (2300, 2700, 64.0),
            (4000, 4500, 65.0),
        ]);
        let lines = [
            line(&[(1000, 1450), (1450, 2000)], true),
            // A guess: the last word is of the next line.
            line(&[(2200, 2300), (2300, 3000)], false),
            line(&[(5000, 5500), (5500, 6000)], false),
        ];
        assert_eq!(
            song.asked(&lines, LyricsMarks::Words),
            [
                parts(&[(1000, 1450), (1450, 2000)]),
                parts(&[(2300, 2700)]),
                parts(&[(5000, 6000)]),
            ]
        );
        assert_eq!(
            song.asked(&lines, LyricsMarks::Lines)[0],
            parts(&[(1000, 1400), (1500, 1900)])
        );
    }

    #[test]
    fn what_is_drawn_is_what_is_asked_for() {
        let song = melody(&[
            // The choir.
            (200, 700, 70.0),
            (1000, 1400, 60.0),
            (3500, 3600, 62.0),
            (6000, 6400, 64.0),
        ]);
        let lines = [
            line(&[(1000, 1500), (1500, 2000)], true),
            // Spoken, with something of a note in the middle.
            line(&[(3000, 4000)], true),
            line(&[(5000, 5500)], false),
        ];
        assert_eq!(
            bars(&song, &lines, LyricsMarks::Words),
            [
                (1000, 1400, true),
                (1500, 2000, false),
                (3000, 3500, false),
                (3500, 3600, true),
                (3600, 4000, false),
                (5000, 5500, false),
            ]
        );
        // By notes, the line with one doesn't ask for more.
        assert_eq!(
            bars(&song, &lines[..1], LyricsMarks::Lines),
            [(1000, 1400, true)]
        );
    }

    #[test]
    fn two_lines_at_once_are_drawn_once() {
        let song = melody(&[(1000, 1400, 60.0)]);
        let lines = [
            line(&[(1000, 1400), (1450, 1900)], true),
            line(&[(1100, 1400), (1600, 2100)], true),
            // Shorter than what is not worth drawing.
            line(&[(3000, 3040)], true),
        ];
        assert_eq!(
            bars(&song, &lines, LyricsMarks::Words),
            [
                (1000, 1400, true),
                (1450, 1900, false),
                (1900, 2100, false),
                (3000, 3040, false),
            ]
        );
    }
}
