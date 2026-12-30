//! The points. Pure arithmetic, so that it can be tested with nobody singing. The same one is in
//! `ymd-karaoke`, where it is tested with sound: what changes here has to be fair there too.
//!
//! A song has 10 000 points: 9000 for its parts, each one for as long as it lasts, and 1000 for the
//! lines that are whole. The octave does not matter. A part without a clear note only asks for a
//! voice to be heard, and as anybody can do that, it is worth a third.

use super::melody::{self, between, Moment, Part, STEP};
use crate::model::{LineVerdict, SingDifficulty, SingVerdict};

/// A moment of who sings: what the program says as `voice`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    pub ms: i64,
    pub note: Option<f32>,
    /// From 0 to 1.
    pub level: f32,
}

/// How a song goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tally {
    pub points: u32,
    /// How much of the whole song was sung well, from 0 to 100.
    pub hits: u32,
    /// The line that went best of those that are over, if one went well.
    pub best: Option<u32>,
}

/// Up to how many semitones away everything counts, and from how many nothing does. In between it
/// falls little by little.
fn reach(difficulty: SingDifficulty) -> (f32, f32) {
    match difficulty {
        SingDifficulty::Easy => (1.25, 2.25),
        SingDifficulty::Normal => (1.0, 2.0),
        SingDifficulty::Hard => (0.5, 1.25),
    }
}

fn verdict(share: f32) -> SingVerdict {
    match share {
        0.9.. => SingVerdict::Perfect,
        WHOLE.. => SingVerdict::Good,
        0.4.. => SingVerdict::Almost,
        _ => SingVerdict::Missed,
    }
}

const FOR_PARTS: f32 = 9000.0;
const FOR_LINES: f32 = 1000.0;
/// The share of a line that makes it whole.
const WHOLE: f32 = 0.7;
/// The share of a part that was right from which it starts to count, and the one that is enough:
/// a voice takes some time to arrive, and by chance some of it is always right.
const NOTHING: f32 = 0.35;
const ENOUGH: f32 = 0.75;
/// The share of the melody of a part that has to be sung, at least.
const ASKED: f32 = 0.8;
/// How much of a part without a note has to have a voice, and what it is worth next to one with
/// a note.
const SPOKEN: f32 = 0.5;
const SPEECH: f32 = 1.0 / 3.0;
/// How early or late a moment can be, in moments of the melody.
const SLACK: i64 = 5;
/// How much quieter than the loud parts of who sings a voice can be: 18 decibels, since a level
/// is 60 of them.
const QUIETER: f32 = 0.3;
/// No voice is quieter than this.
const QUIETEST: f32 = 0.2;
/// How loud a voice is thought to be before it is heard, and how many moments that is worth:
/// two seconds.
pub const USUAL: f32 = 0.67;
pub const TRUST: u32 = 60;
/// With this it is a voice, even if nothing is known of who sings.
pub const CLEAR: f32 = USUAL - QUIETER;
/// The most moments of the melody that a moment of who sings can be. After a hole nothing was
/// heard in between.
const LONGEST: i64 = 6;
/// When a line is over, some of its moments are still on their way.
const LATE: i64 = 200;

/// A part, and how it is going. It counts in moments of the melody.
#[derive(Debug, Clone)]
struct Going {
    /// The place of its line in `lines`.
    line: usize,
    /// The first moment, and the one after the last.
    start: i64,
    end: i64,
    /// How many of its moments have a clear note. Nothing if it only asks for a voice.
    clear: Option<f32>,
    /// The moments with a voice, and how many of them were right.
    sung: f32,
    right: f32,
}

impl Going {
    fn long(&self) -> f32 {
        (self.end - self.start) as f32
    }

    /// How much of the song it is.
    fn worth(&self) -> f32 {
        let long = self.long();
        self.clear.map_or(long * SPEECH, |_| long)
    }

    /// How well it was sung, from 0 to 1.
    fn share(&self) -> f32 {
        match self.clear {
            Some(clear) => {
                let share = self.right / self.sung.max(clear * ASKED);
                ((share - NOTHING) / (ENOUGH - NOTHING)).clamp(0.0, 1.0)
            }
            None if self.sung >= self.long() * SPOKEN => 1.0,
            None => 0.0,
        }
    }
}

/// A line that asks for something.
#[derive(Debug, Clone, Copy)]
struct Line {
    /// Its place in the lyrics.
    place: u32,
    /// In milliseconds.
    end: i64,
}

/// What was won of something, and all that could be.
#[derive(Debug, Clone, Copy, Default)]
struct Won {
    won: f32,
    worth: f32,
}

impl Won {
    fn add(&mut self, part: &Going) {
        self.won += part.share() * part.worth();
        self.worth += part.worth();
    }

    fn share(self) -> f32 {
        if self.worth > 0.0 {
            self.won / self.worth
        } else {
            0.0
        }
    }
}

/// How loud who sings is.
#[derive(Debug, Clone)]
pub struct Loudness {
    /// How many moments had each level.
    counts: [u32; 101],
    all: u32,
}

impl Default for Loudness {
    fn default() -> Self {
        Self {
            counts: [0; 101],
            all: 0,
        }
    }
}

impl Loudness {
    pub fn add(&mut self, level: f32, moments: u32) {
        let place = (level.clamp(0.0, 1.0) * 100.0).round() as usize;
        if let Some(count) = self.counts.get_mut(place) {
            *count += moments;
            self.all += moments;
        }
    }

    /// Nine out of ten of their moments are quieter than this. Nothing before there are enough.
    pub fn usual(&self) -> Option<f32> {
        (self.all >= TRUST).then(|| self.loud())
    }

    fn loud(&self) -> f32 {
        let mut left = self.all / 10;
        let loud = self.counts.iter().rposition(|count| {
            let here = *count > left;
            left = left.saturating_sub(*count);
            here
        });
        loud.unwrap_or(0) as f32 / 100.0
    }

    /// The quietest that is still a voice, for somebody who is at least as loud as `usual`.
    fn gate(&self, usual: f32) -> f32 {
        (self.loud().max(usual) - QUIETER).max(QUIETEST)
    }
}

/// The points of somebody who sings a song.
#[derive(Debug)]
pub struct Score {
    difficulty: SingDifficulty,
    melody: Vec<Moment>,
    /// In the order in which they are sung.
    parts: Vec<Going>,
    /// In the order in which they end.
    lines: Vec<Line>,
    loudness: Loudness,
    /// The least that who sings can be. The song may show that they are louder, and never that they
    /// are quieter: with nobody singing, that would be the music of the speakers.
    usual: f32,
    /// The first part that can still be sung, and the first line without a verdict.
    part: usize,
    line: usize,
    /// The furthest moment that was heard.
    last: Option<i64>,
}

impl Score {
    /// `asked` are the parts of each line of the lyrics. `usual` is how loud who sings is thought to
    /// be before they start: [`USUAL`], or better, what was seen while they tried the microphone,
    /// with no music. Somebody louder than [`USUAL`] can still sing softly.
    pub fn new(
        asked: &[Vec<Part>],
        melody: Vec<Moment>,
        difficulty: SingDifficulty,
        usual: f32,
    ) -> Self {
        let asked = (0..).zip(asked).filter_map(|(place, parts)| {
            let parts = parts.iter().filter(|part| part.end > part.start.max(0));
            let end = parts.clone().map(|part| part.end).max()?;
            Some((Line { place, end }, parts))
        });
        let mut asked: Vec<_> = asked.collect();
        asked.sort_by_key(|(line, _)| line.end);
        let (mut lines, mut parts) = (Vec::with_capacity(asked.len()), Vec::new());
        for (line, its) in asked {
            parts.extend(its.map(|part| {
                let (start, end) = melody::places(*part);
                Going {
                    line: lines.len(),
                    start,
                    end,
                    clear: melody::clear(&melody, *part),
                    sung: 0.0,
                    right: 0.0,
                }
            }));
            lines.push(line);
        }
        parts.sort_by_key(|part| part.start);
        let usual = usual.min(USUAL);
        let mut loudness = Loudness::default();
        loudness.add(usual, TRUST);
        Self {
            difficulty,
            melody,
            parts,
            lines,
            loudness,
            usual,
            part: 0,
            line: 0,
            last: None,
        }
    }

    /// The points start again, from this place of the song. How loud who sings is stays known.
    pub fn restart(&mut self, ms: i64) {
        for part in &mut self.parts {
            (part.sung, part.right) = (0.0, 0.0);
        }
        (self.part, self.last) = (0, None);
        self.line = self.over(0, ms);
    }

    /// Takes what was heard, and says if it is loud enough to be who sings. It is worth all the
    /// moments since the last one. With a longer delay the voice goes back to where it already was,
    /// and no moment counts twice.
    pub fn hear(&mut self, heard: Heard) -> bool {
        let now = (heard.ms + STEP / 2).div_euclid(STEP);
        let from = self.last.map_or(now - 2, |last| last.max(now - LONGEST)) + 1;
        self.last = self.last.max(Some(now));
        if heard.note.is_some() && heard.level > 0.0 {
            self.loudness.add(heard.level, 1);
        }
        if heard.level < self.loudness.gate(self.usual) {
            return false;
        }
        let over = self.parts.iter().skip(self.part);
        self.part += over.take_while(|part| part.end <= from).count();
        for place in from..=now {
            let counts = self.counts(place, heard.note);
            let near = self.parts.iter_mut().skip(self.part);
            let near = near.take_while(|part| part.start <= place);
            for part in near.filter(|part| place < part.end) {
                match (part.clear, counts) {
                    (None, _) => part.sung += 1.0,
                    (Some(_), Some(counts)) => {
                        part.sung += 1.0;
                        part.right += counts;
                    }
                    (Some(_), None) => {}
                }
            }
        }
        true
    }

    /// How right a note is at a moment. Nothing if there is nothing to compare.
    fn counts(&self, place: i64, note: Option<f32>) -> Option<f32> {
        let note = note?;
        let now = between(&self.melody, place, place + 1).next()?;
        if !now.is_clear() {
            return None;
        }
        let near = between(&self.melody, place - SLACK, place + SLACK + 1);
        let apart = near.filter_map(|moment| Some(apart(moment.pitch?, note)));
        let apart = apart.fold(f32::MAX, f32::min);
        let (all, nothing) = reach(self.difficulty);
        Some(((nothing - apart) / (nothing - all)).clamp(0.0, 1.0))
    }

    /// How many lines are over at a place, from one that was not.
    fn over(&self, first: usize, ms: i64) -> usize {
        let lines = self.lines.iter().skip(first);
        first
            + lines
                .take_while(|line| line.end.saturating_add(LATE) < ms)
                .count()
    }

    /// The song goes by this place: gives the lines that are over, and how they went.
    pub fn passed(&mut self, ms: i64) -> Vec<LineVerdict> {
        let (first, over) = (self.line, self.over(self.line, ms));
        if first == over {
            return Vec::new();
        }
        self.line = over;
        let won = self.won();
        let over = self.lines.iter().zip(won).take(self.line).skip(first);
        over.map(|(line, won)| LineVerdict {
            line: line.place,
            verdict: verdict(won.share()),
        })
        .collect()
    }

    /// How each line goes.
    fn won(&self) -> Vec<Won> {
        let mut won = vec![Won::default(); self.lines.len()];
        for part in &self.parts {
            if let Some(line) = won.get_mut(part.line) {
                line.add(part);
            }
        }
        won
    }

    /// How it goes so far.
    pub fn tally(&self) -> Tally {
        let lines = self.won();
        let all = lines.iter().fold(Won::default(), |all, line| Won {
            won: all.won + line.won,
            worth: all.worth + line.worth,
        });
        let whole = lines.iter().filter(|line| line.share() >= WHOLE).count();
        let whole = whole as f32 / lines.len().max(1) as f32;
        let over = self.lines.iter().zip(&lines).take(self.line);
        let mut best: Option<(Won, u32)> = None;
        for (line, won) in over.filter(|(_, won)| won.share() >= WHOLE) {
            let better =
                best.is_none_or(|(best, _)| (won.share(), won.worth) > (best.share(), best.worth));
            if better {
                best = Some((*won, line.place));
            }
        }
        // It is never under zero nor over 10 000.
        Tally {
            points: (FOR_PARTS * all.share() + FOR_LINES * whole).round() as u32,
            hits: (100.0 * all.share()).round() as u32,
            best: best.map(|(_, line)| line),
        }
    }
}

/// How many semitones there are between two notes if the octave doesn't matter: 6 at most.
fn apart(a: f32, b: f32) -> f32 {
    let apart = (a - b).rem_euclid(12.0);
    apart.min(12.0 - apart)
}

#[cfg(test)]
mod tests;
