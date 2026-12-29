//! From what a site gives as captions to what ymd writes: an `.srt` and a text to read.
//!
//! - YouTube's own recognition (`json3`) times every word and repeats lines as they scroll: the
//!   words are regrouped into captions of up to two lines that end where a sentence or a pause
//!   does. So are the words of the transcriber. Any other caption was split by a person: its
//!   blocks stay as they are.
//! - The site's text is not trusted: tags, control characters and lines that could pass for a
//!   time are removed, and the times are put in order, without overlaps, within the file. It can
//!   be 20 MB made to be slow, so nothing here goes over the same text again and again.

use serde::Deserialize;

/// Characters in a line, and lines in a caption.
const WIDTH: usize = 42;
/// The same for writing whose characters are twice as wide (Chinese, Japanese, Korean).
const WIDE_WIDTH: usize = 20;
/// Longest caption made out of words, in milliseconds.
const MAX_MS: u64 = 7_000;
/// Shortest one, unless the next comes sooner.
const MIN_MS: u64 = 1_000;
/// Silence that ends a caption, and the one that starts a paragraph.
const PAUSE_MS: u64 = 600;
const PARAGRAPH_MS: u64 = 2_000;
/// A paragraph this long ends with its sentence, for people who never pause.
const PARAGRAPH_CHARS: usize = 600;

/// One caption, in milliseconds. Its text may have several lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    pub start: u64,
    pub end: u64,
    pub text: String,
}

/// Reads a captions file of the given extension; `total` is how long the video is. `None` when
/// it is not one of `ytdlp::args::CAPTION_FORMATS`.
pub fn parse(ext: &str, body: &str, total: u64) -> Option<Vec<Cue>> {
    let cues = match ext {
        "json3" => json3(body)?,
        "vtt" | "srt" => blocks(body),
        _ => return None,
    };
    Some(tidy(cues, total))
}

/// The words of YouTube's own recognition, each one with its time. Nothing when the captions have no
/// times for the words.
pub fn timed(ext: &str, body: &str, total: u64) -> Option<Vec<(u64, u64, String)>> {
    if ext != "json3" {
        return None;
    }
    let events = events(body)?;
    if !events.iter().any(Event::is_timed) {
        return None;
    }
    let words = words(&events);
    let next = words.iter().skip(1).map(|word| word.start);
    let ends = next.chain([total]);
    let timed = words.iter().zip(ends).map(|(word, next)| {
        let end = word.end().min(next).max(word.start);
        (word.start, end.min(total), without_sounds(&word.text))
    });
    Some(
        timed
            .filter(|(start, _, text)| *start < total && !text.is_empty())
            .collect(),
    )
}

/// Captions out of the words the transcriber heard: start, end and text. `total` is how long the
/// file is.
pub fn spoken(heard: Vec<(u64, u64, String)>, total: u64) -> Vec<Cue> {
    let said = |(start, end, text)| Said {
        start,
        end,
        text,
        goes_on: false,
    };
    of_words(heard.into_iter().map(said).collect(), total)
}

/// A word, or a part of one that can be cut.
pub struct Said {
    pub start: u64,
    pub end: u64,
    pub text: String,
    /// It is the same word as the one before.
    pub goes_on: bool,
}

/// The same out of words in parts.
pub fn of_words(said: Vec<Said>, total: u64) -> Vec<Cue> {
    let mut words: Vec<Word> = Vec::with_capacity(said.len());
    for said in said {
        let start = said.start.min(total);
        let end = Some(said.end.clamp(start, total));
        let text = clean(&said.text);
        let texts = text.split_whitespace().enumerate();
        words.extend(texts.map(|(n, text)| Word {
            start,
            end,
            text: text.to_string(),
            goes_on: said.goes_on && n == 0,
        }));
    }
    words.sort_by_key(|w| w.start);
    tidy(group(&words), total)
}

/// The captions as an `.srt` file.
pub fn srt(cues: &[Cue]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for (n, cue) in (1..).zip(cues) {
        let (start, end) = (clock(cue.start), clock(cue.end));
        let _ = write!(out, "{n}\n{start} --> {end}\n{}\n\n", cue.text);
    }
    out
}

/// Whether somebody speaks: without a word, [`plain`] is empty.
pub fn speak(cues: &[Cue]) -> bool {
    let says = |cue: &Cue| without_sounds(&cue.text).lines().any(|l| !l.is_empty());
    cues.iter().any(says)
}

/// The same as text to read, in paragraphs. Empty when nobody speaks.
pub fn plain(cues: &[Cue]) -> String {
    let mut out = String::new();
    let mut end = 0;
    let mut paragraph = 0;
    let mut sentence_over = false;
    for cue in cues {
        for line in without_sounds(&cue.text).lines().filter(|l| !l.is_empty()) {
            let new_speaker = line.starts_with(['-', '–', '—', '>']);
            let pause = cue.start.saturating_sub(end) >= PARAGRAPH_MS;
            let separator = if out.is_empty() {
                ""
            } else if pause || paragraph >= PARAGRAPH_CHARS && sentence_over {
                paragraph = 0;
                "\n\n"
            } else if new_speaker {
                "\n"
            } else if spaced(&out, line) {
                " "
            } else {
                ""
            };
            out.push_str(separator);
            out.push_str(line);
            paragraph += line.chars().count();
            sentence_over = ends_sentence(line);
            end = cue.end;
        }
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

// ───────────────────────────── json3 ─────────────────────────────

#[derive(Deserialize)]
struct Json3 {
    #[serde(default)]
    events: Vec<Event>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Event {
    #[serde(default)]
    t_start_ms: i64,
    #[serde(default)]
    d_duration_ms: i64,
    /// The line break that makes the text scroll, not text.
    #[serde(default)]
    a_append: i64,
    #[serde(default)]
    segs: Vec<Seg>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Seg {
    #[serde(default)]
    utf8: String,
    /// From the start of its event. Only recognized speech has it.
    t_offset_ms: Option<i64>,
}

impl Event {
    /// Whether each of its words has a time.
    fn is_timed(&self) -> bool {
        self.segs.iter().any(|seg| seg.t_offset_ms.is_some())
    }
}

fn events(body: &str) -> Option<Vec<Event>> {
    let mut events = serde_json::from_str::<Json3>(body).ok()?.events;
    events.retain(|e| e.a_append == 0);
    Some(events)
}

fn json3(body: &str) -> Option<Vec<Cue>> {
    let events = events(body)?;
    if events.iter().any(Event::is_timed) {
        return Some(group(&words(&events)));
    }
    let cue = |e: &Event| Cue {
        start: ms(e.t_start_ms),
        end: ms(e.t_start_ms.saturating_add(e.d_duration_ms)),
        text: clean(&e.segs.iter().map(|s| s.utf8.as_str()).collect::<String>()),
    };
    Some(events.iter().map(cue).collect())
}

fn ms(n: i64) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

/// A word, or a character where they are not separated by spaces.
struct Word {
    start: u64,
    /// YouTube doesn't say it.
    end: Option<u64>,
    text: String,
    /// It is the same word as the one before, cut to make captions of it.
    goes_on: bool,
}

impl Word {
    /// When it has been said, or as far as its length tells.
    fn end(&self) -> u64 {
        if let Some(end) = self.end {
            return end;
        }
        let letters = self.text.chars().count() as u64;
        self.start + (letters * 80).clamp(200, 1_000)
    }
}

fn words(events: &[Event]) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    for event in events {
        for (i, seg) in event.segs.iter().enumerate() {
            let start = ms(event
                .t_start_ms
                .saturating_add(seg.t_offset_ms.unwrap_or(0)));
            // Inside an event, a piece without a space before it goes on with the last word.
            let goes_on = i > 0 && !seg.utf8.starts_with(char::is_whitespace);
            let text = clean(&seg.utf8);
            for (n, text) in text.split_whitespace().enumerate() {
                match words.last_mut() {
                    Some(last) if goes_on && n == 0 && spaced(&last.text, text) => {
                        last.text.push_str(text);
                    }
                    _ => words.push(Word {
                        start,
                        end: None,
                        text: text.to_string(),
                        goes_on: false,
                    }),
                }
            }
        }
    }
    words.sort_by_key(|w| w.start);
    words
}

/// Words into captions: one ends with its sentence, at a pause, or when it is full.
fn group(words: &[Word]) -> Vec<Cue> {
    let space = |text: &str, next: &Word| {
        let apart = !next.goes_on && spaced(text, &next.text);
        if apart {
            " "
        } else {
            ""
        }
    };
    let mut cues = Vec::new();
    let mut from = 0;
    let mut text = String::new();
    for (i, word) in words.iter().enumerate() {
        if text.is_empty() {
            text.push_str(&word.text);
        } else {
            text = format!("{text}{}{}", space(&text, word), word.text);
        }
        let start = words[from].start;
        let next = words.get(i + 1);
        let ends = next.is_none_or(|next| {
            next.start.saturating_sub(word.end()) >= PAUSE_MS
                || next.end().saturating_sub(start) > MAX_MS
                || ends_sentence(&text) && word.end().saturating_sub(start) >= MIN_MS
                || !fits(&format!("{text}{}{}", space(&text, next), next.text))
        });
        if ends {
            let end = word.end().clamp(start + MIN_MS, start + MAX_MS);
            cues.push(Cue {
                start,
                end: next.map_or(end, |next| end.min(next.start)),
                text: wrap(&text),
            });
            text.clear();
            from = i + 1;
        }
    }
    cues
}

// ───────────────────────────── WebVTT and SubRip ─────────────────────────────

/// Every block with a line of times. Headers, notes, styles and numbers have none.
fn blocks(body: &str) -> Vec<Cue> {
    let mut cues = Vec::new();
    let mut lines = body.lines();
    while let Some(line) = lines.next() {
        let Some((start, end)) = times(line) else {
            continue;
        };
        let text: Vec<&str> = lines
            .by_ref()
            .take_while(|l| !l.trim().is_empty())
            .collect();
        cues.push(Cue {
            start,
            end,
            text: clean(&entities(&text.join("\n"))),
        });
    }
    cues
}

/// `00:01:02.345 --> 00:01:04.000 align:start`, in milliseconds.
fn times(line: &str) -> Option<(u64, u64)> {
    let (start, rest) = line.split_once("-->")?;
    let end = rest.split_whitespace().next()?;
    Some((millis(start.trim())?, millis(end)?))
}

/// `[hh:]mm:ss.mmm`, with a comma in SubRip.
fn millis(clock: &str) -> Option<u64> {
    let mut total = 0.0;
    for part in clock.split(':') {
        let n: f64 = part.replace(',', ".").parse().ok()?;
        total = total * 60.0 + n;
    }
    let plausible = clock.contains(':') && (0.0..1e9).contains(&total);
    plausible.then(|| (total * 1000.0).round() as u64)
}

fn entities(text: &str) -> String {
    const NAMED: [(&str, &str); 8] = [
        ("&nbsp;", " "),
        ("&lrm;", ""),
        ("&rlm;", ""),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        // Last, so `&amp;lt;` stays the `&lt;` it says.
        ("&amp;", "&"),
    ];
    let mut out = text.to_string();
    for (name, is) in NAMED {
        out = out.replace(name, is);
    }
    out
}

// ───────────────────────────── Both ─────────────────────────────

/// In order, inside the video and one at a time.
fn tidy(mut cues: Vec<Cue>, total: u64) -> Vec<Cue> {
    cues.retain(|c| !c.text.is_empty() && c.start < total);
    cues.sort_by_key(|c| c.start);
    let mut out: Vec<Cue> = Vec::with_capacity(cues.len());
    for mut cue in cues {
        if cue.end <= cue.start {
            cue.end = cue.start + MIN_MS;
        }
        cue.end = cue.end.min(total);
        match out.last_mut() {
            // Sites that cut the captions in pieces repeat the one on the border.
            Some(last) if last.text == cue.text && cue.start < last.end => {
                last.end = last.end.max(cue.end);
            }
            // Two people at once.
            Some(last) if last.start == cue.start => {
                last.text.push('\n');
                last.text.push_str(&cue.text);
                last.end = last.end.max(cue.end);
            }
            last => {
                if let Some(last) = last {
                    last.end = last.end.min(cue.start);
                }
                out.push(cue);
            }
        }
    }
    out
}

/// Text without tags, styles or control characters, with single spaces and no blank lines.
pub(super) fn clean(text: &str) -> String {
    let text = without_tags(text);
    let lines = text.lines().map(|line| {
        let words = line
            .split(|c: char| c.is_whitespace() || c.is_control())
            .map(|w| w.trim_matches(['\u{feff}', '\u{200b}']))
            .filter(|w| !w.is_empty());
        // The mark that separates the times of a caption.
        words.collect::<Vec<_>>().join(" ").replace("-->", "->")
    });
    lines
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Drops `<b>`, `</i>`, `<c.color>`, `<00:01:02.345>` and `{\an8}`. A lone `<` is text.
///
/// A tag ends before another one opens, so the search for its end never goes twice over the
/// same text.
fn without_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['<', '{']) {
        let (before, tag) = rest.split_at(at);
        out.push_str(before);
        let (open, close) = if tag.starts_with('<') {
            ('<', '>')
        } else {
            ('{', '}')
        };
        let inside = closed(tag, open, close).filter(|inside| {
            let first = inside.chars().next().unwrap_or(' ');
            match close {
                '>' => first.is_alphabetic() || first == '/' || millis(inside).is_some(),
                _ => first == '\\',
            }
        });
        // One byte for each bracket.
        let skip = inside.map_or(1, |inside| inside.len() + 2);
        if inside.is_none() {
            out.push_str(&tag[..1]);
        }
        rest = &tag[skip..];
    }
    out.push_str(rest);
    out
}

/// What is between the bracket `text` starts with and its pair, if no other opens before.
fn closed(text: &str, open: char, close: char) -> Option<&str> {
    let inside = &text[open.len_utf8()..];
    let end = inside.find([open, close])?;
    inside[end..].starts_with(close).then(|| &inside[..end])
}

/// Without `[Music]` marks or musical notes: they are for who cannot hear the video. A word the
/// site hides, `[ __ ]`, stays.
pub fn without_sounds(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('[') {
        let (before, mark) = rest.split_at(at);
        out.push_str(before);
        let sound = closed(mark, '[', ']').filter(|inside| inside.contains(char::is_alphabetic));
        let skip = sound.map_or(1, |inside| inside.len() + 2);
        if sound.is_none() {
            out.push('[');
        }
        rest = &mark[skip..];
    }
    out.push_str(rest);
    clean(&out.replace(['♪', '♫'], " "))
}

/// Whether the text can go in two lines.
fn fits(text: &str) -> bool {
    let width = width_of(text);
    text.chars().count() <= width || break_at(text, width).is_some()
}

/// The text in one line, or in two as even as they can be.
fn wrap(text: &str) -> String {
    let width = width_of(text);
    if text.chars().count() <= width {
        return text.to_string();
    }
    // A single word longer than a line stays whole.
    let Some(at) = break_at(text, width) else {
        return text.to_string();
    };
    let (first, second) = text.split_at(at);
    format!("{}\n{}", first.trim_end(), second.trim_start())
}

/// Where to break it so that neither line passes `width`: the most even place.
fn break_at(text: &str, width: usize) -> Option<usize> {
    let total = text.chars().count();
    let mut best = None;
    let mut before = ' ';
    for (n, (at, c)) in text.char_indices().enumerate() {
        let space = c == ' ';
        // Between two wide characters, but never leaving a mark at the start of a line.
        let wide = is_wide(before) && is_wide(c) && !is_mark(c);
        // It can be the middle of a word: only when there is nothing better.
        let syllable = starts_syllable(before, c);
        let longest = n.max(total - n - usize::from(space));
        let place = (syllable, longest);
        if (space || wide || syllable)
            && longest <= width
            && best.is_none_or(|(so_far, _)| place < so_far)
        {
            best = Some((place, at));
        }
        before = c;
    }
    best.map(|(_, at)| at)
}

fn width_of(text: &str) -> usize {
    let wide = text.chars().filter(|c| is_wide(*c)).count();
    if wide * 2 > text.chars().count() {
        WIDE_WIDTH
    } else {
        WIDTH
    }
}

/// Whether a space goes between two pieces of text: not next to Chinese or Japanese.
pub(super) fn spaced(before: &str, after: &str) -> bool {
    let joins = |c: Option<char>| c.is_some_and(|c| is_wide(c) && !is_hangul(c));
    !joins(before.chars().last()) && !joins(after.chars().next())
}

fn is_hangul(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{ac00}'..='\u{d7af}')
}

fn is_wide(c: char) -> bool {
    is_hangul(c)
        || matches!(c, '\u{2e80}'..='\u{312f}' | '\u{31a0}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
            | '\u{ff00}'..='\u{ff60}' | '\u{20000}'..='\u{3ffff}')
}

/// Whether a syllable of Thai starts at `c`. It only puts spaces between phrases, and what tells
/// is a vowel that goes before its consonant.
pub(super) fn starts_syllable(before: char, c: char) -> bool {
    let thai = matches!(before, '\u{e01}'..='\u{e3a}' | '\u{e45}'..='\u{e4e}');
    thai && matches!(c, '\u{e40}'..='\u{e44}')
}

pub(super) fn is_mark(c: char) -> bool {
    matches!(
        c,
        '、' | '。' | '，' | '．' | '！' | '？' | '：' | '；' | '」' | '』' | '）' | 'ー'
    )
}

pub fn ends_sentence(text: &str) -> bool {
    text.trim_end_matches(['"', '\'', '»', '”', '’', ')', '」', '』'])
        .ends_with(['.', '?', '!', '…', '。', '？', '！', '؟', '।'])
}

/// `hh:mm:ss,mmm`
fn clock(ms: u64) -> String {
    let (secs, ms) = (ms / 1000, ms % 1000);
    format!(
        "{:02}:{:02}:{:02},{ms:03}",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

#[cfg(test)]
mod tests;
