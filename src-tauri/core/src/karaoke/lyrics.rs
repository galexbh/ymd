//! The words of a song: the text that a person writes or pastes, what a site or a program says, and
//! how they become lines with their times.
//!
//! A text is only a text, whoever it comes from: it has a limit, and what cannot be seen or could
//! turn the line around is taken out. It is private until the song is sung, so no error quotes it.

use super::timing::{self, Heard, Known};
use crate::history::songs::Lyrics;
use crate::model::{
    CmdResult, CommandError, ErrorCode, LyricLine, LyricLineEdit, LyricWord, LyricsMarks,
    LyricsSource,
};
use crate::transcribe::cues::{self, Cue};

/// The most that the lyrics of a song can have.
pub const CHARS_MAX: usize = 20_000;
/// A song of 20 minutes that never stops has this many.
const WORDS_MAX: usize = 5_000;
/// A line longer than this is cut in several, to be read while it is sung.
const LINE_CHARS: usize = 60;
/// The lines of a draft are shorter, and end where whoever sings takes a breath, in milliseconds.
const DRAFT_CHARS: usize = 42;
const BREATH: u64 = 800;
/// When fewer of its words than this were heard where they are, a song is marked by lines.
const BY_WORDS: f64 = 0.6;

fn too_long() -> CommandError {
    let why = format!("the lyrics have more than {CHARS_MAX} characters or {WORDS_MAX} words");
    CommandError::new(ErrorCode::LyricsTooLong, why)
}

fn none() -> CommandError {
    CommandError::new(ErrorCode::NoLyrics, "there are no words in the lyrics")
}

/// Letters that take no room and turn the text around or hide in it. The two that join letters are
/// not here: some languages need them.
fn is_hidden(c: char) -> bool {
    matches!(
        c,
        '\u{ad}' | '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{feff}'
    ) || ('\u{202a}'..='\u{202e}').contains(&c)
        || ('\u{2060}'..='\u{206f}').contains(&c)
}

/// A line as it is sung: its words with a space between them. What goes in brackets is not sung,
/// be it `[Chorus]` or the time of the line.
fn clean(line: &str) -> String {
    let mut text = String::with_capacity(line.len());
    let mut rest = line;
    while let Some((before, mark)) = rest.split_once('[') {
        text.push_str(before);
        let Some((_, after)) = mark.split_once(']') else {
            // It never closes, and neither do those after it.
            text.extend(mark.chars().filter(|c| *c != '['));
            rest = "";
            break;
        };
        text.push(' ');
        rest = after;
    }
    text.push_str(rest);
    let seen = |word: &&str| word.contains(|c| !matches!(c, '\u{200c}' | '\u{200d}'));
    text.chars()
        .filter(|c| !is_hidden(*c))
        .map(|c| {
            if c.is_control() || matches!(c, '♪' | '♫') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .filter(seen)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether they can be worked with: not too much, whoever they come from, and at least one word.
fn check<'a>(lines: impl Iterator<Item = &'a str>) -> CmdResult<()> {
    let (mut chars, mut words) = (0, 0);
    for line in lines {
        chars += line.chars().take(CHARS_MAX + 1).count();
        words += line.split_whitespace().take(WORDS_MAX + 1).count();
        if chars > CHARS_MAX || words > WORDS_MAX {
            return Err(too_long());
        }
    }
    if words == 0 {
        return Err(none());
    }
    Ok(())
}

/// The lines of a text that somebody pasted.
pub fn pasted(text: &str) -> CmdResult<Vec<String>> {
    if text.chars().nth(CHARS_MAX).is_some() {
        return Err(too_long());
    }
    let mut lines: Vec<String> = text.lines().map(clean).collect();
    lines.retain(|line| !line.is_empty());
    check(lines.iter().map(String::as_str))?;
    Ok(lines)
}

/// The lines as somebody leaves them, and where each one begins, if they say so. One without words
/// is gone.
pub fn edited(lines: &[LyricLineEdit]) -> CmdResult<Vec<(String, Option<u64>)>> {
    let mut left = CHARS_MAX;
    let mut edited = Vec::with_capacity(lines.len());
    for line in lines {
        let count = line.text.chars().take(left + 1).count();
        left = left.checked_sub(count).ok_or_else(too_long)?;
        let text = clean(&line.text);
        if !text.is_empty() {
            edited.push((text, line.start));
        }
    }
    check(edited.iter().map(|(text, _)| text.as_str()))?;
    Ok(edited)
}

fn text_of(line: &LyricLine) -> String {
    let words: Vec<&str> = line.words.iter().map(|word| word.text.as_str()).collect();
    words.join(" ")
}

/// What is known of each line that somebody left: those that are as they were keep all their times.
pub fn known<'a>(edited: &'a [(String, Option<u64>)], before: &'a [LyricLine]) -> Vec<Known<'a>> {
    let mut before = before.iter();
    let mut same = |text: &str, start: u64| {
        let mut later = before.clone();
        let line = later.find(|line| line.start == start && text_of(line) == text)?;
        before = later;
        Some(line)
    };
    let known = |(text, start): &'a (String, Option<u64>)| match start {
        Some(start) => match same(text, *start) {
            Some(line) => Known::Kept(line),
            None => Known::From(text, *start),
        },
        None => Known::Free(text),
    };
    edited.iter().map(known).collect()
}

/// The captions that a person wrote, one in each line. What is not sung is left out.
pub fn written(cues: &[Cue]) -> CmdResult<Vec<(String, u64, u64)>> {
    let mut lines: Vec<(String, u64, u64)> = cues
        .iter()
        .map(|cue| (clean(&cues::without_sounds(&cue.text)), cue.start, cue.end))
        .collect();
    lines.retain(|(text, ..)| text.contains(char::is_alphanumeric));
    check(lines.iter().map(|(text, ..)| text.as_str()))?;
    Ok(lines)
}

/// The lines of a draft, out of the words that somebody heard: each one ends with its sentence, in
/// a pause or when it is long enough.
pub fn draft(heard: &[LyricWord]) -> CmdResult<Vec<String>> {
    let mut lines: Vec<String> = Vec::new();
    let mut last: Option<&LyricWord> = None;
    for word in heard {
        let text = clean(&word.text);
        if text.is_empty() {
            continue;
        }
        let goes_on = last.is_some_and(|last| {
            word.start.saturating_sub(last.end) < BREATH && !cues::ends_sentence(&last.text)
        });
        last = Some(word);
        match lines.last_mut().filter(|_| goes_on) {
            Some(line) if line.chars().count() + text.chars().count() < DRAFT_CHARS => {
                line.push(' ');
                line.push_str(&text);
            }
            _ => lines.push(text),
        }
    }
    check(lines.iter().map(String::as_str))?;
    Ok(lines)
}

/// How many words go in each part of a line, out of how long they are: as many parts as it needs,
/// as even as they can be. A part is only longer than `LINE_CHARS` if it is a single word, so what
/// is cut once is never cut again.
fn parts(words: &[usize]) -> Vec<usize> {
    // Each one with the space after it, that the last one does not have.
    let whole: usize = words.iter().map(|word| word + 1).sum();
    let cut = |count: usize| {
        let even = whole.div_ceil(count);
        let (mut parts, mut length) = (Vec::new(), 0);
        for word in words {
            match parts.last_mut() {
                Some(part) if length < even && length + word <= LINE_CHARS => *part += 1,
                _ => {
                    parts.push(1);
                    length = 0;
                }
            }
            length += word + 1;
        }
        parts
    };
    let least = whole.saturating_sub(1).div_ceil(LINE_CHARS);
    // With as many parts as words it is always true.
    (least.min(words.len()).max(1)..=words.len())
        .map(|count| (count, cut(count)))
        .find(|(count, parts)| parts.len() <= *count)
        .map(|(_, parts)| parts)
        .unwrap_or_default()
}

/// The long lines in several.
fn short(lines: Vec<LyricLine>) -> Vec<LyricLine> {
    let mut short = Vec::with_capacity(lines.len());
    for line in lines {
        let lengths: Vec<usize> = line.words.iter().map(|w| w.text.chars().count()).collect();
        let mut words = line.words.into_iter();
        for count in parts(&lengths) {
            let words: Vec<LyricWord> = words.by_ref().take(count).collect();
            let (Some(first), Some(last)) = (words.first(), words.last()) else {
                continue;
            };
            short.push(LyricLine {
                start: first.start,
                end: last.end,
                words,
                sure: line.sure,
            });
        }
    }
    short
}

/// The lyrics with their times. Nothing if they are no longer `wanted`.
pub fn timed(
    source: LyricsSource,
    lines: &[Known<'_>],
    heard: &Heard,
    total: u64,
    wanted: &dyn Fn() -> bool,
) -> Option<Lyrics> {
    let placed = timing::place(lines, heard, total, wanted)?;
    let marks = if placed.sure < BY_WORDS {
        LyricsMarks::Lines
    } else {
        LyricsMarks::Words
    };
    Some(Lyrics {
        source,
        marks,
        reviewed: false,
        lines: short(placed.lines),
    })
}

#[cfg(test)]
mod tests;
