//! When each word of the lyrics is sung.
//!
//! The words are known, so there is no need to guess them: only to find them in the song.
//!
//! 1. Somebody listens to the song, twice: to the voice alone and to all of it. They get most words
//!    right and some wrong, so what they heard is looked for in the lyrics letter by letter
//!    ([`letters`]).
//! 2. One pass over the whole song gives each word its beginning and its end ([`path`]). It is dear
//!    to go far from where a word was heard, to sing where there is no voice, to leave voice without
//!    words and to last too much or too little ([`voice`] says where there is one).
//! 3. A word that was left where it was heard gets that exact time.
//!
//! What a person or the site already knows goes first: a line that nobody touched stays as it is,
//! one with a beginning keeps it, and one that comes from a caption stays around it, so that a
//! chorus is not taken for another one.
//!
//! Nothing here reads a file or runs a program, and all of it is work for the processor: call it
//! where it may block. A song of 4 minutes takes under a second. The longest one, of 20 minutes and
//! with 5 000 words, a minute and 60 MB: it can be stopped at any time.

pub mod letters;
mod path;
pub mod voice;

use crate::model::{LyricLine, LyricWord};
use letters::Ear;
use serde::{Deserialize, Serialize};

/// Milliseconds of each step of the song.
pub const FRAME: u64 = 40;

/// How sure it is of where a word was heard, how far it is the same place, and how far from it that
/// time is still taken. In seconds.
const ANCHOR: f64 = 9.6;
const WIDTH: f64 = 0.56;
const SNAP: f64 = 0.2;
/// Two times this close say the same.
const AGREE: f64 = 0.3;
/// Below this share of the words heard where they are, the times of a line are a guess.
const SURE: f64 = 0.5;
/// How far from its caption a word can be, in seconds: people write them a little early or late.
const SLACK: f64 = 1.0;
/// And what the caption says of its first word when nobody heard it, next to having heard it.
const CAPTION: f64 = 0.25;

/// Seconds that a word takes, and each of its letters. An "oh" has no measure of its own.
const WORD: f64 = 0.1;
const LETTER: f64 = 0.065;
const VOCABLE: f64 = 0.6;

/// What is known of the sound of a song. With it other lyrics are put in time without listening
/// again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Heard {
    /// The words, each time that somebody listened.
    pub ears: Vec<Vec<LyricWord>>,
    /// How much voice there is in each [`FRAME`], and how much of an attack: thousandths.
    pub voice: Vec<u16>,
    pub attacks: Vec<u16>,
}

/// Bytes of the longest word and of all of them, and the most words there are: what a program heard
/// has no limit of its own, and the memory to look for it grows with its letters.
const WORD_MAX: usize = 256;
const ALL_MAX: usize = 64 * 1024;
const WORDS_MAX: usize = 6_000;

/// The words a program says it heard, in order and inside the song. One without letters is none.
pub fn words(said: Vec<(u64, u64, String)>, total: u64) -> Vec<LyricWord> {
    let mut words: Vec<LyricWord> = said
        .into_iter()
        .filter(|(start, _, text)| {
            *start < total && text.len() <= WORD_MAX && text.contains(char::is_alphanumeric)
        })
        .map(|(start, end, text)| LyricWord {
            start,
            end: end.clamp(start, total),
            text: text.split_whitespace().collect(),
        })
        .collect();
    words.sort_by_key(|word| word.start);
    let mut bytes = 0;
    let fits = |word: &&LyricWord| {
        bytes += word.text.len();
        bytes <= ALL_MAX
    };
    let count = words.iter().take(WORDS_MAX).take_while(fits).count();
    words.truncate(count);
    words
}

/// A line of the lyrics, and what is known of its times.
pub enum Known<'a> {
    /// It stays as it is.
    Kept(&'a LyricLine),
    /// It begins there, says a person.
    From(&'a str, u64),
    /// It is sung more or less between those two, says a caption.
    Around(&'a str, u64, u64),
    Free(&'a str),
}

/// The lyrics with their times.
#[derive(Debug)]
pub struct Placed {
    pub lines: Vec<LyricLine>,
    /// The share of the words, of those that had to be placed, that were heard where they are.
    pub sure: f64,
}

/// A word to be placed, and where it ends up. In seconds.
struct Word<'a> {
    text: &'a str,
    letters: Vec<char>,
    /// It is not the first of its line.
    joined: bool,
    caption: Option<(f64, f64)>,
    start: f64,
    end: f64,
    /// The share of those who listened that heard it there.
    heard: f64,
}

impl Word<'_> {
    /// How long it takes to sing, as far as its letters tell.
    fn length(&self) -> f64 {
        if letters::is_vocable(&self.letters) {
            VOCABLE
        } else {
            WORD + LETTER * self.letters.len().max(1) as f64
        }
    }
}

/// Lines in a row without a time that nobody can move.
struct Stretch<'a, 'b> {
    lines: &'b [Known<'a>],
    from: u64,
    to: u64,
    /// The first word begins with it.
    pinned: bool,
}

/// Puts `lines` in time with what was `heard` of a song that lasts `total`. Nothing if they are no
/// longer `wanted`, which it asks now and then.
pub fn place(
    lines: &[Known<'_>],
    heard: &Heard,
    total: u64,
    wanted: &dyn Fn() -> bool,
) -> Option<Placed> {
    let ears: Vec<Ear> = heard.ears.iter().map(|ear| Ear::new(ear)).collect();
    let (mut placed, mut sure, mut all) = (Vec::with_capacity(lines.len()), 0.0, 0);
    let mut rest = lines;
    // Where the last word so far begins and ends.
    let (mut begun, mut before) = (0, 0);
    while let Some(first) = rest.first() {
        if let Known::Kept(line) = first {
            begun = line
                .words
                .last()
                .map_or(line.start, |word| word.start)
                .max(begun);
            before = line.end.max(before);
            placed.push((*line).clone());
            rest = rest.get(1..).unwrap_or_default();
            continue;
        }
        // Until the next one with a time of its own.
        let fixed = |line: &Known<'_>| match line {
            Known::Kept(line) => Some(line.start),
            Known::From(_, start) => Some(*start),
            Known::Around(..) | Known::Free(_) => None,
        };
        let more = rest.iter().skip(1).take_while(|line| fixed(line).is_none());
        let (now, later) = rest.split_at(1 + more.count());
        // What a person says goes before how long the last word was thought to be.
        let from = fixed(first).map_or(before, |start| start.max(begun));
        let from = from.min(total);
        let to = later.first().and_then(fixed).unwrap_or(total);
        let stretch = Stretch {
            lines: now,
            from,
            to: to.clamp(from, total),
            pinned: matches!(first, Known::From(..)),
        };
        for (line, words) in now.iter().zip(stretch.place(heard, &ears, wanted)?) {
            sure += words.iter().map(|word| word.heard).sum::<f64>();
            all += words.len();
            placed.extend(sung(line, words, !ears.is_empty(), &stretch));
        }
        let last = placed.last().and_then(|line: &LyricLine| line.words.last());
        (begun, before) = last.map_or((from, from), |word| (word.start, word.end));
        rest = later;
    }
    untangle(&mut placed, total);
    Some(Placed {
        lines: placed,
        sure: if all == 0 { 1.0 } else { sure / all as f64 },
    })
}

fn seconds(ms: u64) -> f64 {
    ms as f64 / 1000.0
}

fn ms(seconds: f64) -> u64 {
    // A cast stops at the ends of what the number holds.
    (seconds * 1000.0).round() as u64
}

/// One after another between those two, each one for as long as its letters ask.
fn spread(words: &mut [Word<'_>], from: f64, to: f64) {
    let need: f64 = words.iter().map(Word::length).sum();
    let mut at = from;
    for word in words {
        word.start = at;
        at += word.length() / need * (to - from);
        word.end = at;
    }
}

impl<'a> Stretch<'a, '_> {
    fn words(&self) -> Vec<Vec<Word<'a>>> {
        let words = |text: &'a str, caption| {
            let word = |(n, text)| Word {
                text,
                letters: letters::of(text),
                joined: n > 0,
                caption,
                start: 0.0,
                end: 0.0,
                heard: 0.0,
            };
            text.split_whitespace().enumerate().map(word).collect()
        };
        let line = |line: &Known<'a>| match line {
            Known::Kept(_) => Vec::new(),
            Known::Around(text, start, end) => words(text, Some((seconds(*start), seconds(*end)))),
            Known::From(text, _) | Known::Free(text) => words(text, None),
        };
        self.lines.iter().map(line).collect()
    }

    /// The words of each line, in their place.
    fn place(
        &self,
        heard: &Heard,
        ears: &[Ear],
        wanted: &dyn Fn() -> bool,
    ) -> Option<Vec<Vec<Word<'a>>>> {
        let mut lines = self.words();
        let mut words: Vec<&mut Word<'a>> = lines.iter_mut().flatten().collect();
        let (from, to) = (seconds(self.from), seconds(self.to));
        // The steps this stretch is in.
        let first = usize::try_from(self.from / FRAME).ok()?;
        let steps = usize::try_from(self.to.div_ceil(FRAME)).ok()? - first;
        if steps < words.len() {
            // Not even one for each word.
            let count = words.len().max(1) as f64;
            for (n, word) in words.iter_mut().enumerate() {
                word.start = from + (to - from) * n as f64 / count;
                word.end = from + (to - from) * (n + 1) as f64 / count;
            }
            return Some(lines);
        }
        let found = ears
            .iter()
            .map(|ear| {
                let known = words.iter().map(|word| letters::Known {
                    letters: &word.letters,
                    room: word
                        .caption
                        .map(|(start, end)| (start - SLACK, end + SLACK)),
                });
                ear.find(&known.collect::<Vec<_>>(), (from, to), wanted)
            })
            .collect::<Option<Vec<_>>>()?;
        let about = |n: usize| found.iter().filter_map(move |ear| ear.get(n).copied()?);

        let step = seconds(FRAME);
        let start = first as f64 * step;
        let on_the_way = words.iter().enumerate().map(|(n, word)| path::Word {
            length: word.length(),
            vocable: letters::is_vocable(&word.letters),
            joined: word.joined,
            pinned: self.pinned && n == 0,
            pulls: about(n)
                .map(|found| (found.at - start, ANCHOR * found.share))
                .chain(
                    word.caption
                        .filter(|_| !word.joined && about(n).next().is_none())
                        .map(|(begins, _)| (begins - start, ANCHOR * CAPTION)),
                )
                .collect(),
            room: word
                .caption
                .map(|(begins, ends)| (begins - SLACK - start, ends + SLACK - start)),
        });
        let on_the_way: Vec<path::Word> = on_the_way.collect();
        let part = |all: &[u16], count: usize| -> Vec<f64> {
            let all = all.iter().skip(first).map(|n| f64::from(*n) / 1000.0);
            all.chain(std::iter::repeat(0.0)).take(count).collect()
        };
        let (voice, attacks) = (part(&heard.voice, steps), part(&heard.attacks, steps + 1));
        let way = path::find(&on_the_way, &voice, &attacks, wanted)?;
        for (n, (word, (begins, ends))) in words.iter_mut().zip(way).enumerate() {
            let left = start + begins as f64 * step;
            let near = |limit: f64| about(n).filter(move |found| (found.at - left).abs() <= limit);
            let (at, weight) = near(SNAP).fold((0.0, 0.0), |(at, weight), found| {
                (at + found.at * found.share, weight + found.share)
            });
            let exact = if weight > 0.0 { at / weight } else { left };
            word.start = exact.clamp(from, to);
            word.end = (start + ends as f64 * step).clamp(word.start, to);
            let close = about(n).filter(|found| (found.at - exact).abs() < AGREE);
            word.heard = close.count() as f64 / ears.len().max(1) as f64;
        }
        if let Some(word) = words.first_mut().filter(|_| self.pinned) {
            word.start = from;
        }
        Some(lines)
    }
}

/// A line with its words. `listened` is whether anybody did: if not, a caption is all there is, and
/// it says when its line is sung.
fn sung(
    line: &Known<'_>,
    mut words: Vec<Word<'_>>,
    listened: bool,
    stretch: &Stretch<'_, '_>,
) -> Option<LyricLine> {
    let heard = words.iter().map(|word| word.heard).sum::<f64>() / words.len() as f64;
    let mut sure = heard >= SURE;
    match line {
        Known::Around(_, start, end) if !sure => {
            let inside = |ms: &u64| seconds((*ms).clamp(stretch.from, stretch.to));
            spread(&mut words, inside(start), inside(end));
            sure = !listened;
        }
        Known::From(..) => sure = true,
        Known::Kept(_) | Known::Around(..) | Known::Free(_) => {}
    }
    let words: Vec<LyricWord> = words
        .into_iter()
        .map(|word| LyricWord {
            text: word.text.to_owned(),
            start: ms(word.start),
            end: ms(word.end),
        })
        .collect();
    Some(LyricLine {
        start: words.first()?.start,
        end: words.last()?.end,
        words,
        sure,
    })
}

/// Everything in order, inside the song and without stepping on what comes next.
fn untangle(lines: &mut [LyricLine], total: u64) {
    let mut last = 0;
    for word in lines.iter_mut().flat_map(|line| &mut line.words) {
        word.start = word.start.max(last).min(total);
        last = word.start;
    }
    let mut next = total;
    for line in lines.iter_mut().rev() {
        for word in line.words.iter_mut().rev() {
            word.end = word.end.clamp(word.start, next.max(word.start));
            next = word.start;
        }
        if let (Some(first), Some(last)) = (line.words.first(), line.words.last()) {
            (line.start, line.end) = (first.start, last.end);
        }
    }
}

#[cfg(test)]
mod tests;
