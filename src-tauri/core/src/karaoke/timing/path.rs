//! The way through the song: where each word begins and ends, so that all of them together cost the
//! least.
//!
//! For every step of the song it knows the cheapest way in which the words so far end there. It goes
//! over the song once for each word, and once more to go back; what it remembers grows with the
//! square root of the words.

/// What a second of a word costs where there is no voice, and one of voice without a word.
const SILENT: f64 = 6.0;
const WORDLESS: f64 = 1.92;
/// A second of pause inside a line.
const PAUSE: f64 = 1.5;
/// An attack where a word begins, which is a saving.
const ATTACK: f64 = 0.6;
/// A word that is half as long as its letters ask, or twice as long; and an "oh", which can be.
const SHORT: f64 = 0.8;
const LONG: f64 = 0.21;
const HELD: f64 = 0.16;
/// The longest a word lasts, in steps.
const LONGEST: usize = 100;

const STEP: f64 = super::FRAME as f64 / 1000.0;

/// A word on the way. In seconds, from where the way begins.
pub struct Word {
    pub length: f64,
    pub vocable: bool,
    /// It goes after another one of its line.
    pub joined: bool,
    /// It begins with the way.
    pub pinned: bool,
    /// The places it was heard at, and what it costs to be far from each.
    pub pulls: Vec<(f64, f64)>,
    /// Out of those two, the further the dearer.
    pub room: Option<(f64, f64)>,
}

struct Song<'a> {
    attacks: &'a [f64],
    /// What it costs, from the beginning to each step, to have sung all of it and none of it.
    singing: Vec<f64>,
    resting: Vec<f64>,
}

/// The first of the cheapest ones.
fn cheapest(costs: impl Iterator<Item = f64>) -> (usize, f64) {
    costs
        .enumerate()
        .fold((0, f64::INFINITY), |least, (at, cost)| {
            if cost < least.1 {
                (at, cost)
            } else {
                least
            }
        })
}

impl Word {
    /// What it costs to pause for a step before it.
    fn pause(&self) -> f64 {
        if self.joined {
            PAUSE * STEP
        } else {
            0.0
        }
    }

    /// What it costs to last each number of steps, from one.
    fn lasting(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        let long = if self.vocable { HELD } else { LONG };
        (1..=LONGEST).map(move |steps| {
            let much = (steps as f64 * STEP / self.length).ln();
            (
                steps,
                if much > 0.0 {
                    long * much
                } else {
                    -SHORT * much
                },
            )
        })
    }

    /// What it costs to begin at a step, besides what came before.
    fn beginning(&self, step: usize) -> f64 {
        let at = step as f64 * STEP;
        let far = |distance: f64| distance / super::WIDTH;
        let pulls = self.pulls.iter();
        let pulls: f64 = pulls
            .map(|(place, much)| much * far((at - place).abs()).min(1.0))
            .sum();
        let out = self.room.map_or(0.0, |(from, to)| {
            super::ANCHOR * far((from - at).max(at - to).max(0.0))
        });
        pulls + out
    }
}

impl<'a> Song<'a> {
    fn new(voice: &[f64], attacks: &'a [f64]) -> Self {
        let sum = |cost: &dyn Fn(f64) -> f64| {
            let mut sum = 0.0;
            let rest = voice.iter().map(|voice| {
                sum += cost(*voice);
                sum
            });
            std::iter::once(0.0).chain(rest).collect::<Vec<f64>>()
        };
        Self {
            attacks,
            singing: sum(&|voice| (1.0 - voice) * SILENT * STEP),
            resting: sum(&|voice| voice * WORDLESS * STEP),
        }
    }

    /// The cost of the word beginning at each step. `before` is that of the one before it ending
    /// there.
    fn beginnings(&self, word: &Word, before: &[f64]) -> Vec<f64> {
        let mut least = f64::INFINITY;
        let costs = before.iter().zip(&self.resting).zip(self.attacks);
        let costs = costs
            .enumerate()
            .map(|(step, ((before, resting), attack))| {
                let paused = resting + word.pause() * step as f64;
                least = least.min(before - paused);
                if word.pinned && step > 0 {
                    return f64::INFINITY;
                }
                least + paused + word.beginning(step) - ATTACK * attack
            });
        costs.collect()
    }

    /// The cost of the word ending at each step.
    fn endings(&self, word: &Word, before: &[f64]) -> Vec<f64> {
        let mut begins = self.beginnings(word, before);
        for (cost, singing) in begins.iter_mut().zip(&self.singing) {
            *cost -= singing;
        }
        let mut ends = vec![f64::INFINITY; begins.len()];
        for (steps, lasting) in word.lasting() {
            let Some(later) = ends.get_mut(steps..) else {
                break;
            };
            for (end, begin) in later.iter_mut().zip(&begins) {
                let cost = begin + lasting;
                if cost < *end {
                    *end = cost;
                }
            }
        }
        for (cost, singing) in ends.iter_mut().zip(&self.singing) {
            *cost += singing;
        }
        ends
    }

    /// Where a word that ends at `end` begins, and where the one before it ends.
    fn back(&self, word: &Word, before: &[f64], end: usize) -> (usize, usize) {
        let begins = self.beginnings(word, before);
        let costs = word.lasting().map(|(steps, lasting)| {
            let begin = end.checked_sub(steps);
            let cost = begin.and_then(|at| Some(begins.get(at)? - self.singing.get(at)?));
            cost.map_or(f64::INFINITY, |cost| cost + lasting)
        });
        let begin = end.saturating_sub(cheapest(costs).0 + 1);
        let costs = before.iter().zip(&self.resting).enumerate();
        let costs =
            costs.map(|(step, (before, resting))| before - (resting + word.pause() * step as f64));
        (begin, cheapest(costs.take(begin + 1)).0)
    }
}

/// The steps in which each word begins and ends. `voice` is how much there is in each step, from 0
/// to 1, and `attacks` has one more. There has to be a step for each word at least. Nothing if it is
/// no longer `wanted`.
pub fn find(
    words: &[Word],
    voice: &[f64],
    attacks: &[f64],
    wanted: &dyn Fn() -> bool,
) -> Option<Vec<(usize, usize)>> {
    let song = Song::new(voice, attacks);
    let part = words.len().isqrt().max(1);
    let mut starts = Vec::with_capacity(words.len().div_ceil(part));
    let mut ends = song.resting.clone();
    for words in words.chunks(part) {
        starts.push(ends.clone());
        for word in words {
            if !wanted() {
                return None;
            }
            ends = song.endings(word, &ends);
        }
    }
    let whole = song.resting.last().copied().unwrap_or_default();
    let costs = ends.iter().zip(&song.resting);
    let mut end = cheapest(costs.map(|(cost, resting)| cost + whole - resting)).0;
    // From the last one.
    let mut way = Vec::with_capacity(words.len());
    for (words, start) in words.chunks(part).zip(starts).rev() {
        let mut befores = Vec::with_capacity(words.len());
        let mut ends = start;
        for word in words {
            if !wanted() {
                return None;
            }
            let next = song.endings(word, &ends);
            befores.push(std::mem::replace(&mut ends, next));
        }
        for (word, before) in words.iter().zip(&befores).rev() {
            let (begin, last) = song.back(word, before, end);
            way.push((begin, end));
            end = last;
        }
    }
    way.reverse();
    Some(way)
}
