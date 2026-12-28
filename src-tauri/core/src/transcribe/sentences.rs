//! From captions, or from a text, to the sentences the translator takes, and back.
//!
//! A translator that gets half a sentence makes it up, so captions are never translated one by
//! one: their words are put together into whole sentences, each of which starts and ends with the
//! voice. The words of the translation are then spread over that same stretch.
//!
//! Automatic captions can come without any punctuation. Then a sentence ends with a pause, or when
//! it is long.

use super::cues::{self, Cue, Said};

/// Words of a sentence at most, with punctuation and without it.
const LONG: usize = 80;
const LONG_UNMARKED: usize = 40;
/// Bytes of a sentence at most; the translator takes 4 KiB.
const MAX_BYTES: usize = 2_000;
/// Silence that ends a sentence, with punctuation and without it, in milliseconds.
const PAUSE_MS: u64 = 2_000;
const PAUSE_UNMARKED_MS: u64 = 700;
/// With fewer marks than one for this many words, a text has no punctuation.
const WORDS_PER_MARK: usize = 60;

/// A sentence, and where it goes.
#[derive(Debug, PartialEq, Eq)]
pub struct Sentence {
    pub text: String,
    /// In milliseconds; zero in a text.
    start: u64,
    end: u64,
    /// The line it is in; zero in captions.
    line: usize,
}

/// A word, or a stretch without spaces, and when it is said.
struct Word<'a> {
    text: &'a str,
    start: u64,
    end: u64,
    /// Something before or after it separates it: a new speaker, a sound or a song.
    first: bool,
}

/// The sentences of `cues`.
pub fn of_cues(cues: &[Cue]) -> Vec<Sentence> {
    let mut words = Vec::new();
    // What comes after a sound or a line of a song is something else.
    let mut apart = false;
    for cue in cues {
        let mut said = Vec::new();
        for line in cue.text.lines() {
            let alone = is_alone(line);
            let first = apart || alone || starts_turn(line);
            let pieces = pieces(line).enumerate();
            said.extend(pieces.map(|(i, text)| (text, i == 0 && first)));
            apart = alone;
        }
        let texts: Vec<&str> = said.iter().map(|(text, _)| *text).collect();
        let times = spread(&texts, cue.start, cue.end);
        words.extend(
            said.iter()
                .zip(times)
                .map(|(&(text, first), (start, end))| Word {
                    text,
                    start,
                    end,
                    first,
                }),
        );
    }
    join(&words, 0)
}

/// The sentences of a text, line by line.
pub fn of_text(text: &str) -> Vec<Sentence> {
    let marked = has_punctuation(text.split_whitespace());
    let line = |(n, line): (usize, &str)| {
        let word = |text| Word {
            text,
            start: 0,
            end: 0,
            first: false,
        };
        let words: Vec<Word> = pieces(line).map(word).collect();
        join_as(&words, n, marked)
    };
    text.lines().enumerate().flat_map(line).collect()
}

/// Whether captions come with punctuation: a translation is much better with it.
pub fn are_punctuated(cues: &[Cue]) -> bool {
    has_punctuation(cues.iter().flat_map(|cue| cue.text.split_whitespace()))
}

fn has_punctuation<'a>(words: impl Iterator<Item = &'a str>) -> bool {
    let (mut all, mut marks) = (0, 0);
    for word in words {
        all += 1;
        marks += usize::from(word.contains(['.', '?', '!', '…', '。', '？', '！', '؟', '।']));
    }
    all < WORDS_PER_MARK || marks * WORDS_PER_MARK >= all
}

/// Captions with the translation of each sentence, in its stretch. `total` is how long the file
/// is.
pub fn captions(sentences: &[Sentence], translated: &[String], total: u64) -> Vec<Cue> {
    let mut words = Vec::new();
    for (sentence, text) in sentences.iter().zip(translated) {
        let whole = |word| wide_apart(word).into_iter().enumerate();
        let (goes_on, parts): (Vec<bool>, Vec<&str>) = pieces(text)
            .flat_map(whole)
            .map(|(n, part)| (n > 0, part))
            .unzip();
        let times = spread(&parts, sentence.start, sentence.end);
        let said = parts.iter().zip(goes_on).zip(times);
        words.extend(said.map(|((part, goes_on), (start, end))| Said {
            start,
            end,
            text: part.to_string(),
            goes_on,
        }));
    }
    cues::of_words(words, total)
}

/// The text with the translation of each sentence, in its line.
pub fn text(sentences: &[Sentence], translated: &[String]) -> String {
    let count = sentences.last().map_or(0, |last| last.line + 1);
    let mut lines = vec![String::new(); count];
    for (sentence, text) in sentences.iter().zip(translated) {
        let line = &mut lines[sentence.line];
        if !line.is_empty() && cues::spaced(line, text) {
            line.push(' ');
        }
        line.push_str(text);
    }
    lines.push(String::new());
    lines.join("\n")
}

/// When each piece is said between `start` and `end`, as if every letter took the same.
fn spread(pieces: &[&str], start: u64, end: u64) -> Vec<(u64, u64)> {
    let mut letters = 0;
    let mut before = "";
    let mut places = Vec::with_capacity(pieces.len());
    for piece in pieces {
        letters += u64::from(!before.is_empty() && cues::spaced(before, piece));
        let from = letters;
        letters += piece.chars().count() as u64;
        places.push((from, letters));
        before = piece;
    }
    let time = end.saturating_sub(start);
    let at = |n: u64| start + time * n / letters.max(1);
    places
        .iter()
        .map(|&(from, to)| (at(from), at(to)))
        .collect()
}

/// Whether a line is something apart: `[Music]`, or a line of a song.
fn is_alone(line: &str) -> bool {
    let line = line.trim();
    line.contains(['♪', '♫'])
        || line.starts_with('[') && line.ends_with(']')
        || line.starts_with('(') && line.ends_with(')')
}

/// Whether somebody else starts to speak.
fn starts_turn(line: &str) -> bool {
    line.starts_with(['-', '–', '—', '>'])
}

/// The words of a line. Where there are no spaces, what goes from one mark to the next.
fn pieces(line: &str) -> impl Iterator<Item = &str> {
    line.split_whitespace()
        .flat_map(|word| word.split_inclusive(['。', '？', '！', '、', '，']))
}

/// Chinese and Japanese can be cut anywhere, and Thai in some places. There is no other way to make
/// captions of them.
fn wide_apart(word: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut from = 0;
    for (at, c) in word.char_indices().skip(1) {
        let (before, after) = (&word[from..at], &word[at..]);
        let apart = !cues::spaced(before, after) && !cues::is_mark(c);
        if apart || before.ends_with(|last| cues::starts_syllable(last, c)) {
            parts.push(&word[from..at]);
            from = at;
        }
    }
    parts.push(&word[from..]);
    parts
}

fn join(words: &[Word], line: usize) -> Vec<Sentence> {
    join_as(words, line, has_punctuation(words.iter().map(|w| w.text)))
}

fn join_as(words: &[Word], line: usize, marked: bool) -> Vec<Sentence> {
    let (long, pause) = if marked {
        (LONG, PAUSE_MS)
    } else {
        (LONG_UNMARKED, PAUSE_UNMARKED_MS)
    };
    let mut sentences: Vec<Sentence> = Vec::new();
    let mut count = 0;
    let mut over = true;
    for (i, word) in words.iter().enumerate() {
        let mut parts = short(word.text).peekable();
        while let Some(text) = parts.next() {
            match sentences.last_mut() {
                Some(last)
                    if !over
                        && !word.first
                        && count < long
                        && last.text.len() + text.len() < MAX_BYTES
                        && word.start.saturating_sub(last.end) < pause =>
                {
                    if cues::spaced(&last.text, text) {
                        last.text.push(' ');
                    }
                    last.text.push_str(text);
                    last.end = word.end;
                    count += 1;
                }
                _ => {
                    sentences.push(Sentence {
                        text: text.to_string(),
                        start: word.start,
                        end: word.end,
                        line,
                    });
                    count = 1;
                }
            }
            let next = words.get(i + 1).filter(|_| parts.peek().is_none());
            over = parts.peek().is_none() && ends(text, next.map(|w| w.text));
        }
    }
    sentences
}

/// A word in parts the translator takes. A site can send one of a megabyte.
fn short(word: &str) -> impl Iterator<Item = &str> {
    let mut rest = word;
    std::iter::from_fn(move || {
        let fits = |at: &usize| rest.is_char_boundary(*at);
        let cut = if rest.len() <= MAX_BYTES {
            rest.len()
        } else {
            (1..=MAX_BYTES).rev().find(fits).unwrap_or(rest.len())
        };
        let (part, after) = rest.split_at(cut);
        rest = after;
        (!part.is_empty()).then_some(part)
    })
}

/// Whether a sentence ends with `word`, and not just an abbreviation.
fn ends(word: &str, next: Option<&str>) -> bool {
    const SHORT: [&str; 12] = [
        "mr.", "mrs.", "ms.", "dr.", "prof.", "st.", "vs.", "sr.", "sra.", "dra.", "etc.", "no.",
    ];
    if !cues::ends_sentence(word) {
        return false;
    }
    let goes_on = next.is_some_and(|next| next.starts_with(char::is_lowercase));
    let initial =
        word.ends_with('.') && word.chars().count() == 2 && word.starts_with(char::is_uppercase);
    let shortened = initial || SHORT.contains(&word.to_lowercase().as_str());
    !(word.ends_with('.') && (goes_on || shortened && next.is_some()))
}

/// Whether a translation can be one of `source`: a translator that gets lost says nothing, or the
/// same thing again and again.
pub fn makes_sense(source: &str, translated: &str) -> bool {
    !translated.is_empty()
        && translated.len() <= 5 * source.len() + 64
        && (!goes_around(translated) || goes_around(source))
}

/// Whether something of up to 40 characters is there five times in a row.
fn goes_around(text: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    (1..=40).any(|period| {
        let long = (4 * period).max(20);
        let mut equal = 0;
        text.iter().zip(text.iter().skip(period)).any(|(a, b)| {
            equal = if a == b { equal + 1 } else { 0 };
            equal >= long
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(start: u64, end: u64, text: &str) -> Cue {
        Cue {
            start,
            end,
            text: text.into(),
        }
    }

    fn texts(sentences: &[Sentence]) -> Vec<&str> {
        sentences.iter().map(|s| s.text.as_str()).collect()
    }

    /// A translator that only shouts.
    fn shout(sentences: &[Sentence]) -> Vec<String> {
        sentences.iter().map(|s| s.text.to_uppercase()).collect()
    }

    #[test]
    fn sentences_are_whole_whatever_the_captions_are() {
        let cues = [
            cue(
                1_000,
                3_000,
                "We now have four-month-old mice\nthat used to be",
            ),
            cue(3_000, 5_000, "ill. They are not any more,"),
            cue(5_100, 6_000, "said Dr. Smith."),
        ];
        let sentences = of_cues(&cues);
        assert_eq!(
            texts(&sentences),
            [
                "We now have four-month-old mice that used to be ill.",
                "They are not any more, said Dr. Smith.",
            ]
        );
        assert_eq!(sentences[0].start, 1_000);
        // As far into the second caption as the end of its first word.
        assert_eq!(sentences[0].end, 3_000 + 2_000 * 4 / 27);
        assert_eq!(sentences[1].end, 6_000);
    }

    #[test]
    fn a_translation_is_said_when_the_original_is() {
        let cues = [
            cue(1_000, 3_000, "Hello to all of you."),
            cue(10_000, 12_000, "This is over."),
        ];
        let sentences = of_cues(&cues);
        let translated = ["Hola a todos.".to_string(), "Esto se acabó.".to_string()];
        assert_eq!(
            captions(&sentences, &translated, 60_000),
            [
                cue(1_000, 3_000, "Hola a todos."),
                cue(10_000, 12_000, "Esto se acabó."),
            ]
        );
    }

    #[test]
    fn a_long_translation_takes_several_captions() {
        let cues = [cue(
            0,
            12_000,
            "Something long is said here in twelve seconds.",
        )];
        let sentences = of_cues(&cues);
        let long = "Aquí se dice algo largo, ".repeat(8) + "y se acaba.";
        let made = captions(&sentences, std::slice::from_ref(&long), 60_000);
        assert!(made.len() > 2, "{made:?}");
        assert!(made.iter().all(|c| c.text.lines().count() <= 2), "{made:?}");
        assert!(made.windows(2).all(|w| w[0].end <= w[1].start), "{made:?}");
        assert_eq!(made.last().map(|c| c.end), Some(12_000));
        let said: Vec<&str> = made
            .iter()
            .flat_map(|c| c.text.split_whitespace())
            .collect();
        assert_eq!(said.join(" "), long);
    }

    #[test]
    fn without_punctuation_a_pause_ends_the_sentence() {
        let line = "so we went to the house and then we saw the dogs";
        let cues: Vec<Cue> = (0..12)
            .map(|n| cue(n * 4_000, n * 4_000 + 3_000 + (n % 2) * 1_000, line))
            .collect();
        assert!(!are_punctuated(&cues));
        let sentences = of_cues(&cues);
        assert_eq!(texts(&sentences[..2]), [line, &format!("{line} {line}")]);
        // And when nobody pauses, its length.
        let endless: Vec<Cue> = (0..12)
            .map(|n| cue(n * 3_000, n * 3_000 + 3_000, line))
            .collect();
        let long = of_cues(&endless);
        assert!(long.iter().all(|s| s.text.split(' ').count() <= 40));
        assert_eq!(long.len(), 4);
    }

    #[test]
    fn sounds_songs_and_speakers_are_apart() {
        let cues = [
            cue(0, 1_000, "[Music]"),
            cue(1_000, 2_000, "and he said"),
            cue(2_000, 3_000, "- Come here"),
            cue(3_000, 4_000, "♪ never gonna give you up ♪"),
            cue(4_000, 5_000, "♪ never gonna let you down ♪"),
            cue(5_000, 6_000, "that is all"),
        ];
        assert_eq!(
            texts(&of_cues(&cues)),
            [
                "[Music]",
                "and he said",
                "- Come here",
                "♪ never gonna give you up ♪",
                "♪ never gonna let you down ♪",
                "that is all",
            ]
        );
    }

    #[test]
    fn a_text_keeps_its_lines() {
        let source = "One. Two, e.g. three.\n- Who?\n\nMr. Fox costs 3.5 dollars.\n";
        let sentences = of_text(source);
        assert_eq!(
            texts(&sentences),
            [
                "One.",
                "Two, e.g. three.",
                "- Who?",
                "Mr. Fox costs 3.5 dollars.",
            ]
        );
        assert_eq!(text(&sentences, &shout(&sentences)), source.to_uppercase());
        assert_eq!(text(&[], &[]), "");
    }

    #[test]
    fn languages_without_spaces_are_cut_at_their_marks() {
        let cues = [cue(0, 4_000, "今日は天気がいい。散歩に行こう。")];
        let sentences = of_cues(&cues);
        assert_eq!(texts(&sentences), ["今日は天気がいい。", "散歩に行こう。"]);
        assert_eq!(sentences[0].end, sentences[1].start);

        let long = "今日は天気がいいので、".repeat(8) + "散歩に行こう。";
        let sentences = of_cues(&[cue(0, 20_000, "Let us go for a walk.")]);
        let made = captions(&sentences, std::slice::from_ref(&long), 60_000);
        assert!(made.len() > 1, "{made:?}");
        let lines = made.iter().flat_map(|c| c.text.lines());
        assert!(lines.clone().all(|l| l.chars().count() <= 21), "{made:?}");
        assert!(lines.clone().all(|l| !l.starts_with('、')), "{made:?}");
        assert_eq!(lines.collect::<String>(), long);
    }

    /// Thai only puts spaces between phrases.
    #[test]
    fn thai_is_cut_between_syllables() {
        let phrase = "สวัสดีทุกคนและยินดีต้อนรับสู่รายการของเราในวันนี้เราจะพูดคุยเกี่ยวกับวิธีการทำขนมปังที่บ้านแบบง่ายๆ";
        let long = format!("{phrase} ขอบคุณครับ");
        let sentences = of_cues(&[cue(0, 20_000, "Hello, and welcome to the show.")]);
        let made = captions(&sentences, std::slice::from_ref(&long), 60_000);
        assert!(made.len() > 1, "{made:?}");
        assert_eq!(made.last().unwrap().end, 20_000);
        let lines: Vec<&str> = made.iter().flat_map(|c| c.text.lines()).collect();
        assert!(lines.iter().all(|l| l.chars().count() <= 42), "{made:?}");
        // Never before a vowel or a tone that goes with the letter before.
        let hangs = |l: &&str| {
            l.starts_with(|c| matches!(c, '\u{e30}'..='\u{e3a}' | '\u{e45}'..='\u{e4e}'))
        };
        assert!(!lines.iter().any(hangs), "{made:?}");
        let whole = |text: &str| text.replace(' ', "");
        assert_eq!(whole(&lines.concat()), whole(&long));
    }

    #[test]
    fn a_word_without_end_is_cut() {
        let word = "ñ".repeat(100_000);
        let sentences = of_text(&word);
        assert!(sentences.iter().all(|s| s.text.len() <= MAX_BYTES));
        assert_eq!(texts(&sentences).concat(), word);
    }

    /// As with the captions: megabytes made to be slow take seconds at most, there and back.
    #[test]
    fn hostile_text_is_read_once() {
        const SIZE: usize = 512 * 1024;
        let read = |piece: &str| {
            let text = piece.repeat(SIZE / piece.len());
            let started = std::time::Instant::now();
            let sentences = of_cues(&[cue(0, 60_000, &text)]);
            assert!(sentences.iter().all(|s| s.text.len() <= MAX_BYTES));
            let texts: Vec<String> = sentences.iter().map(|s| s.text.clone()).collect();
            assert!(texts.iter().map(String::len).sum::<usize>() > SIZE / 4);
            let good = texts.iter().filter(|text| makes_sense(text, text)).count();
            assert_eq!(good, texts.len());
            let made = captions(&sentences, &texts, 60_000);
            assert!(!made.is_empty());
            let took = started.elapsed();
            assert!(took.as_secs() < 30, "{took:?} {piece}");
        };
        let pieces = [
            "a ", "a", "a. ", "。", "天", "เ", "ก", "กเ", "- a\n", "♪\n", "ñ、",
        ];
        std::thread::scope(|threads| {
            for piece in pieces {
                threads.spawn(move || read(piece));
            }
        });
    }

    #[test]
    fn a_translator_that_gets_lost_is_noticed() {
        assert!(makes_sense("Hello.", "Hola."));
        assert!(makes_sense(
            "你好，今天天气很好",
            "Hola, hoy hace muy buen tiempo"
        ));
        assert!(!makes_sense("Hello.", ""));
        assert!(!makes_sense(
            "Hello.",
            &"largo y distinto ".repeat(3).repeat(3)
        ));
        assert!(!makes_sense(
            "A sentence that is long enough for this.",
            "y el mundo y el mundo y el mundo y el mundo y el mundo y el mundo"
        ));
        // It is what they say.
        let laugh = "ja ja ja ja ja ja ja ja ja ja ja ja";
        assert!(makes_sense("ha ha ha ha ha ha ha ha ha ha ha ha", laugh));
    }
}
