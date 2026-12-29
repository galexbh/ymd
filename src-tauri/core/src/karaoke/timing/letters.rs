//! The words that somebody heard, looked for in the lyrics letter by letter: "ya no quiero" and
//! "yano quier" have almost the same ones.
//!
//! It is the alignment of Gotoh: the way of putting both lists together, in order, that is worth the
//! most, where what is missing costs more to begin than to go on. It goes over every pair of
//! letters twice and only remembers a few rows, so the longest lyrics take 40 MB and not 400.

use crate::model::LyricWord;

/// What a pair of letters is worth, in hundredths of what two equal ones are times four: all are
/// whole numbers, so nothing depends on how they are rounded.
const SAME: i32 = 25;
const OTHER: i32 = -12;
/// Both are the first of their word.
const FIRST: i32 = 15;
/// A letter without its pair, the first one of several and each of the rest.
const ALONE: i32 = -15;
const MORE: i32 = -6;
/// There is no way there.
const NEVER: i32 = i32::MIN / 2;

/// The share of the letters of a word that have to be there to say that it was heard.
const ENOUGH: f64 = 0.5;

/// Who listens says that a word begins a little late after a short pause, and early after a long
/// one. In seconds.
const PAUSE: f64 = 0.1;
const LONG_PAUSE: f64 = 0.8;
const LATE: f64 = 0.07;
const EARLY: f64 = 0.08;

/// How long a letter takes, at least, at most and when there is only one.
const LETTER: (f64, f64, f64) = (0.02, 0.15, 0.06);

/// The letters and digits of a word, small and without accents: what two ways of writing it share.
pub fn of(word: &str) -> Vec<char> {
    word.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .map(plain)
        .collect()
}

/// A letter without its accent, for the languages that write with these.
fn plain(letter: char) -> char {
    match letter {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ț' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}

/// Words that look like an "oh" and are not.
const WORDS: [&str; 21] = [
    "a", "e", "i", "o", "u", "he", "we", "do", "no", "de", "la", "le", "lo", "ha", "da", "one",
    "ale", "done", "alone", "nada", "dale",
];

/// Whether it is an "oh", a "la la" or a "mmm": sung for as long as the song wants.
pub fn is_vocable(letters: &[char]) -> bool {
    let word: String = letters.iter().collect();
    !WORDS.contains(&word.as_str()) && (is_vowels(&word) || is_hum(&word) || is_syllables(&word))
}

/// `ah`, `uuuh`, `heeh`.
fn is_vowels(word: &str) -> bool {
    let vowels = word.trim_matches('h');
    !vowels.is_empty() && vowels.chars().all(|c| "aeiou".contains(c))
}

/// `mmm`, `mhm`.
fn is_hum(word: &str) -> bool {
    let rest = word.trim_start_matches('m');
    rest.len() < word.len()
        && rest
            .trim_start_matches('h')
            .trim_start_matches('m')
            .is_empty()
}

/// `lalala`, `nana`, `woah`, `dadeo`.
fn is_syllables(word: &str) -> bool {
    let mut rest = word;
    while !rest.is_empty() {
        let vowels = rest.strip_prefix(['n', 'd', 'l', 'w']).unwrap_or(rest);
        let after = vowels.trim_start_matches(['a', 'e', 'o']);
        if after.len() == vowels.len() {
            return false;
        }
        rest = after.strip_prefix('h').unwrap_or(after);
    }
    !word.is_empty()
}

/// A word of the lyrics.
pub struct Known<'a> {
    pub letters: &'a [char],
    /// It can only be one that was heard between those two, in seconds.
    pub room: Option<(f64, f64)>,
}

/// Where a word was heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    /// In seconds.
    pub at: f64,
    /// Of its letters, from 0 to 1.
    pub share: f64,
}

/// What somebody heard, letter by letter.
pub struct Ear {
    letters: Vec<Said>,
    /// When each word was heard, and its first letter.
    words: Vec<(f64, usize)>,
}

#[derive(Clone, Copy)]
struct Said {
    letter: char,
    first: bool,
    at: f64,
}

/// A letter of the lyrics.
struct Letter {
    letter: char,
    /// Its place in its word.
    place: usize,
    /// The letters that were heard it can be, from the first to the one before the second.
    room: (usize, usize),
}

impl Ear {
    pub fn new(heard: &[LyricWord]) -> Self {
        let (mut letters, mut words) = (Vec::new(), Vec::with_capacity(heard.len()));
        let mut last = None;
        for word in heard {
            let (start, end) = (word.start as f64 / 1000.0, word.end as f64 / 1000.0);
            let pause = last.map_or(f64::INFINITY, |last| start - last);
            last = Some(end);
            let begins = if pause > LONG_PAUSE {
                start + EARLY
            } else if pause >= PAUSE {
                start - LATE
            } else {
                start
            };
            let its = of(&word.text);
            words.push((start, letters.len()));
            letters.extend(its.iter().enumerate().map(|(n, letter)| Said {
                letter: *letter,
                first: n == 0,
                at: begins + (end - begins) * n as f64 / its.len() as f64,
            }));
        }
        Self { letters, words }
    }

    /// The first letter heard from there on.
    fn from(&self, time: f64) -> usize {
        let word = self.words.partition_point(|(start, _)| *start < time);
        self.words
            .get(word)
            .map_or(self.letters.len(), |(_, letter)| *letter)
    }

    /// Looks for the words that were heard between those two, in seconds. Nothing if they are no
    /// longer `wanted`.
    pub fn find(
        &self,
        words: &[Known<'_>],
        (from, to): (f64, f64),
        wanted: &dyn Fn() -> bool,
    ) -> Option<Vec<Option<Found>>> {
        let first = self.from(from);
        let said = self.letters.get(first..self.from(to)).unwrap_or_default();
        let letters: Vec<Letter> = words
            .iter()
            .flat_map(|word| {
                let inside = |time| self.from(time).saturating_sub(first).min(said.len());
                let room = word
                    .room
                    .map_or((0, said.len()), |(from, to)| (inside(from), inside(to)));
                word.letters
                    .iter()
                    .enumerate()
                    .map(move |(place, letter)| Letter {
                        letter: *letter,
                        place,
                        room,
                    })
            })
            .collect();
        let mut pairs = pair_up(&letters, said, wanted)?.into_iter();
        let mut letters = letters.iter();
        let found = words.iter().map(|word| {
            let count = word.letters.len();
            let its = letters.by_ref().take(count).zip(pairs.by_ref().take(count));
            let its: Vec<(usize, f64)> = its
                .filter_map(|(letter, at)| Some((letter.place, said.get(at?)?.at)))
                .collect();
            let (first, last) = (its.first()?, its.last()?);
            let share = its.len() as f64 / count as f64;
            let (least, most, alone) = LETTER;
            let pace = match last.0 - first.0 {
                0 => alone,
                letters => ((last.1 - first.1) / letters as f64).clamp(least, most),
            };
            let at = first.1 - first.0 as f64 * pace;
            (share >= ENOUGH).then_some(Found { at, share })
        });
        Some(found.collect())
    }
}

/// What the last step of a way was.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Both,
    /// A letter of the lyrics alone, or one that was heard.
    Known,
    Said,
}

/// The best of the three, and which one it is. The first ones go before the last, if they are worth
/// the same.
fn best(ways: [(i32, Step); 3]) -> (i32, Step) {
    let [first, second, third] = ways;
    let best = if second.0 > first.0 { second } else { first };
    if third.0 > best.0 {
        third
    } else {
        best
    }
}

/// The last step before each of the three.
type Back = [Step; 3];

/// What the best way is worth to each letter that was heard, by its last step.
#[derive(Clone)]
struct Row(Vec<[i32; 3]>);

impl Row {
    /// Before any letter of the lyrics.
    fn new(said: &[Said]) -> Self {
        let mut alone = 0;
        let rest = said.iter().map(|_| {
            alone += MORE;
            [NEVER, NEVER, alone]
        });
        Self(std::iter::once([0, NEVER, NEVER]).chain(rest).collect())
    }

    /// With one more letter of the lyrics. `note` gets where each way came from, in order and
    /// without the first column, that only has one.
    fn next(&mut self, letter: &Letter, said: &[Said], mut note: impl FnMut(Back)) {
        let Some((edge, row)) = self.0.split_first_mut() else {
            return;
        };
        let mut corner = *edge;
        let first = edge[0].max(edge[1]).max(NEVER);
        *edge = [NEVER, first + MORE, NEVER];
        let mut left = *edge;
        for ((n, said), above) in said.iter().enumerate().zip(row) {
            let worth = if letter.is(n, said) {
                SAME + if said.first && letter.place == 0 {
                    FIRST
                } else {
                    0
                }
            } else {
                OTHER
            };
            let (both, from_both) = best([
                (corner[0], Step::Both),
                (corner[1], Step::Known),
                (corner[2], Step::Said),
            ]);
            let (known, from_known) = best([
                (above[0] + ALONE, Step::Both),
                (above[1] + MORE, Step::Known),
                (above[2] + ALONE, Step::Said),
            ]);
            let (alone, from_said) = best([
                (left[0] + ALONE, Step::Both),
                (left[2] + MORE, Step::Said),
                (left[1] + ALONE, Step::Known),
            ]);
            corner = *above;
            left = [both + worth, known, alone];
            *above = left;
            note([from_both, from_known, from_said]);
        }
    }

    /// The last step of the best way to the end.
    fn end(&self) -> Step {
        let [both, known, said] = self.0.last().copied().unwrap_or([0, NEVER, NEVER]);
        best([(both, Step::Both), (known, Step::Known), (said, Step::Said)]).1
    }
}

impl Letter {
    /// Whether it can be the one that was heard, which is the `n`th.
    fn is(&self, n: usize, said: &Said) -> bool {
        self.letter == said.letter && self.room.0 <= n && n < self.room.1
    }
}

/// Each letter of the lyrics with the one that was heard, if it was.
fn pair_up(
    known: &[Letter],
    said: &[Said],
    wanted: &dyn Fn() -> bool,
) -> Option<Vec<Option<usize>>> {
    // The rows of a part are only remembered while it is gone back over.
    let part = known.len().isqrt().max(1);
    let mut row = Row::new(said);
    let mut starts = Vec::with_capacity(known.len().div_ceil(part));
    for letters in known.chunks(part) {
        if !wanted() {
            return None;
        }
        starts.push(row.clone());
        for letter in letters {
            row.next(letter, said, |_| {});
        }
    }
    let mut last = row.end();
    let mut heard = said.len();
    // From the last one.
    let mut pairs = Vec::with_capacity(known.len());
    let mut steps: Vec<Back> = Vec::with_capacity(part * said.len());
    for (letters, mut row) in known.chunks(part).zip(starts).rev() {
        if !wanted() {
            return None;
        }
        steps.clear();
        for letter in letters {
            row.next(letter, said, |back| steps.push(back));
        }
        for (n, letter) in letters.iter().enumerate().rev() {
            let mut pair = None;
            // Those that were heard and are not in the lyrics.
            while let Some(at) = heard.checked_sub(1) {
                let Some([both, known, alone]) = steps.get(n * said.len() + at) else {
                    break;
                };
                match last {
                    Step::Both => {
                        pair = said.get(at).filter(|said| letter.is(at, said)).map(|_| at);
                        (last, heard) = (*both, at);
                        break;
                    }
                    Step::Known => {
                        last = *known;
                        break;
                    }
                    Step::Said => (last, heard) = (*alone, at),
                }
            }
            pairs.push(pair);
        }
    }
    pairs.reverse();
    Some(pairs)
}
