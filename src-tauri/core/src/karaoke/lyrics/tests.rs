use super::*;
use crate::karaoke::timing::FRAME;
use pretty_assertions::assert_eq;

fn word(start: u64, end: u64, text: &str) -> LyricWord {
    LyricWord {
        start,
        end,
        text: text.into(),
    }
}

fn line(words: Vec<LyricWord>) -> LyricLine {
    LyricLine {
        start: words[0].start,
        end: words[words.len() - 1].end,
        words,
        sure: true,
    }
}

fn edit(text: &str, start: Option<u64>) -> LyricLineEdit {
    LyricLineEdit {
        text: text.into(),
        start,
    }
}

fn cue(start: u64, end: u64, text: &str) -> Cue {
    Cue {
        start,
        end,
        text: text.into(),
    }
}

#[test]
fn a_pasted_text_is_only_its_words() {
    let text = "[Verso 1]\r\n  Hoy   la noche\tsuena \n\n[00:12.50]a mar ♪\n(oh, oh)\n♪\nun [x";
    let lines = pasted(text).unwrap();
    assert_eq!(lines, ["Hoy la noche suena", "a mar", "(oh, oh)", "un x"]);
}

/// S5: a text can neither hide something nor turn the line around, and what looks like code is a
/// word like any other.
#[test]
fn what_cannot_be_seen_is_taken_out() {
    let text = "a\u{202e}b\u{2066}c\u{200b}d\u{feff}\u{ad} \u{0}\u{1b}[31mrojo\n\u{200d}\u{200e}\n<b>x</b>";
    assert_eq!(
        pasted(text).unwrap(),
        ["abcd [31mrojo".replace('[', ""), "<b>x</b>".into()]
    );
    assert_eq!(pasted("a [[b [c] d [e [f").unwrap(), ["a d e f"]);
    // Some languages join their letters with these.
    assert_eq!(pasted("می\u{200c}خواهم").unwrap(), ["می\u{200c}خواهم"]);
}

#[test]
fn lyrics_have_a_limit_and_at_least_a_word() {
    let code = |text: &str| pasted(text).map_err(|e| e.code);
    assert_eq!(code(""), Err(ErrorCode::NoLyrics));
    assert_eq!(code("[Coro]\n ♪ \n"), Err(ErrorCode::NoLyrics));
    let most = "ñ".repeat(CHARS_MAX);
    assert_eq!(code(&most).unwrap().len(), 1);
    assert_eq!(code(&format!("{most}a")), Err(ErrorCode::LyricsTooLong));
    assert!(code(&"a ".repeat(WORDS_MAX)).is_ok());
    assert_eq!(
        code(&"a\n".repeat(WORDS_MAX + 1)),
        Err(ErrorCode::LyricsTooLong)
    );

    let code = |lines: &[LyricLineEdit]| edited(lines).map_err(|e| e.code).map(|l| l.len());
    let half = edit(&"ñ".repeat(CHARS_MAX / 2), None);
    assert_eq!(code(&[half.clone(), half.clone()]), Ok(2));
    let over = [half.clone(), half, edit("a", None)];
    assert_eq!(code(&over), Err(ErrorCode::LyricsTooLong));
    assert_eq!(code(&[edit(" ", Some(1))]), Err(ErrorCode::NoLyrics));

    // Those of a site and of a program too, that can be one word without an end.
    let endless = "a".repeat(CHARS_MAX + 1);
    let site = written(&[cue(0, 1000, &endless)]).map_err(|e| e.code);
    assert_eq!(site, Err(ErrorCode::LyricsTooLong));
    let heard = draft(&[word(0, 1000, &endless)]).map_err(|e| e.code);
    assert_eq!(heard, Err(ErrorCode::LyricsTooLong));
}

/// F2: the lines that nobody touched keep their times.
#[test]
fn what_is_known_of_a_line_is_what_somebody_left_of_it() {
    let before = [
        line(vec![word(1000, 1500, "Ya"), word(1500, 2000, "no")]),
        line(vec![word(3000, 3500, "Oh")]),
        line(vec![word(3000, 3500, "Oh")]),
    ];
    let edits = [
        edit(" Ya  no ", Some(1000)),
        edit("Oh", Some(3000)),
        edit("nueva", None),
        edit("Oh", Some(3000)),
        edit("Oh", Some(3000)),
        edit("Ya no", Some(1000)),
        edit("", Some(9000)),
    ];
    let edited = edited(&edits).unwrap();
    let known: Vec<_> = known(&edited, &before)
        .iter()
        .map(|known| match known {
            Known::Kept(line) => format!("kept {}", line.start),
            Known::From(text, start) => format!("from {start} {text}"),
            Known::Free(text) => format!("free {text}"),
            Known::Around(..) => "around".into(),
        })
        .collect();
    let expected = [
        "kept 1000",
        "kept 3000",
        "free nueva",
        "kept 3000",
        // There is no other one, and those before are already taken.
        "from 3000 Oh",
        "from 1000 Ya no",
    ];
    assert_eq!(known, expected);
}

#[test]
fn captions_leave_out_what_is_not_sung() {
    let cues = [
        cue(0, 900, "[Music]"),
        cue(1000, 2000, "♪ Hoy la noche\nsuena ♪"),
        cue(2000, 3000, "(aplausos)"),
        cue(3000, 4000, "—"),
    ];
    let lines = written(&cues).unwrap();
    assert_eq!(lines[0], ("Hoy la noche suena".into(), 1000, 2000));
    assert!(
        lines[1..]
            .iter()
            .all(|(text, ..)| text.contains("aplausos")),
        "{lines:?}"
    );
    let none = written(&cues[..1]).map_err(|e| e.code);
    assert_eq!(none, Err(ErrorCode::NoLyrics));
}

#[test]
fn a_draft_is_cut_where_whoever_sings_breathes() {
    let heard = [
        word(0, 400, "Hoy"),
        word(400, 900, "suena."),
        word(1000, 1400, "Mañana"),
        word(1500, 1900, "no"),
        word(2800, 3000, "sé"),
    ];
    assert_eq!(draft(&heard).unwrap(), ["Hoy suena.", "Mañana no", "sé"]);
    let long: Vec<_> = (0..20)
        .map(|n| word(n * 100, n * 100 + 90, "palabra"))
        .collect();
    let lines = draft(&long).unwrap();
    assert!(
        lines.iter().all(|line| line.chars().count() <= DRAFT_CHARS),
        "{lines:?}"
    );
    assert_eq!(draft(&[]).map_err(|e| e.code), Err(ErrorCode::NoLyrics));
}

#[test]
fn a_long_line_is_cut_in_even_parts() {
    let words = (0..16)
        .map(|n| word(n * 100, n * 100 + 100, "palabra"))
        .collect();
    let mut long = line(words);
    long.sure = false;
    let lines = short(vec![long, line(vec![word(2000, 2100, "fin")])]);
    let counts: Vec<_> = lines.iter().map(|line| line.words.len()).collect();
    assert_eq!(counts, [6, 6, 4, 1]);
    assert_eq!(
        (lines[1].start, lines[1].end, lines[1].sure),
        (600, 1200, false)
    );
}

/// What is saved again as it was stays as it was.
#[test]
fn what_is_cut_once_is_never_cut_again() {
    let of = |lengths: &[usize]| {
        let word = |(n, length): (u64, &usize)| word(n * 100, n * 100 + 100, &"a".repeat(*length));
        line((0..).zip(lengths).map(word).collect())
    };
    let counts = |lines: &[LyricLine]| lines.iter().map(|l| l.words.len()).collect::<Vec<_>>();
    let cases: [(&[usize], &[usize]); 5] = [
        (&[7; 15], &[5, 5, 5]),
        // As long as it can be.
        (&[29, 30], &[2]),
        (&[30, 30], &[1, 1]),
        // A word that is too long by itself.
        (&[2, 70, 2, 2], &[1, 1, 2]),
        (&[200], &[1]),
    ];
    for (lengths, expected) in cases {
        let once = short(vec![of(lengths)]);
        assert_eq!(counts(&once), expected, "{lengths:?}");
        assert_eq!(counts(&short(once)), expected, "{lengths:?}");
    }
}

#[test]
fn a_song_that_nobody_could_hear_is_marked_by_lines() {
    let ear = |text: &str| vec![word(1000, 1400, text)];
    let marks = |ear: Vec<LyricWord>| {
        let heard = Heard {
            ears: vec![ear],
            voice: vec![1000; 250],
            attacks: vec![0; 251],
        };
        let known = [Known::Free("hola")];
        let lyrics = timed(LyricsSource::Pasted, &known, &heard, 10_000, &|| true).unwrap();
        assert!(!lyrics.reviewed);
        (lyrics.marks, lyrics.lines[0].sure)
    };
    assert_eq!(marks(ear("hola")), (LyricsMarks::Words, true));
    assert_eq!(marks(ear("mundo")), (LyricsMarks::Lines, false));
}

#[test]
fn lines_with_their_times_are_read() {
    let text = "[ar:Nadie]\n[00:01.50] Hoy la noche\n[00:03.00]suena\n[00:04]\n\n[00:10.5]♪\n\
                [01:00.123][00:20.00] <00:20.10>Otra <00:20.50>vez\nsin su tiempo\n[ab:cd] no";
    let lines = synced(text).unwrap().unwrap();
    let line = |text: &str, start, end| (text.to_owned(), start, end);
    // The last one of a part ends where the mark without words says, or when it was sung.
    let expected = [
        line("Hoy la noche", 1500, 3000),
        line("suena", 3000, 4000),
        line("Otra vez", 20_000, 22_400),
        line("Otra vez", 60_123, 62_523),
    ];
    assert_eq!(lines, expected);
}

#[test]
fn what_has_no_times_or_makes_no_sense_is_not_timed_lyrics() {
    for text in [
        "",
        "Hoy la noche\nsuena",
        "[00:01.00]\n[00:02.00] ♪",
        "[1:-5] a",
        "[1:inf] a",
        "[1:NaN] a",
        "[99999999:01] a",
        "[00:1e9] a",
    ] {
        assert_eq!(synced(text).map_err(|e| e.code), Ok(None), "{text}");
    }
    let long = "[00:01.00]la\n".repeat(CHARS_MAX);
    assert_eq!(
        synced(&long).map_err(|e| e.code),
        Err(ErrorCode::LyricsTooLong)
    );
    // A line with a thousand times is as long as all of them.
    let many = format!("{}{}", "[00:01.00]".repeat(1000), "la ".repeat(100));
    assert_eq!(
        synced(&many).map_err(|e| e.code),
        Err(ErrorCode::LyricsTooLong)
    );
}

/// The same recording that begins two seconds later here, and one line that nobody heard: it goes
/// where the others say.
#[test]
fn lines_of_a_recording_that_begins_at_another_moment_are_moved() {
    let says = |n: u64, text: &str| (text.to_owned(), n * 5000, n * 5000 + 2000);
    let lines = [
        says(1, "uno dos tres"),
        says(2, "cuatro cinco seis"),
        says(3, "siete ocho nueve"),
        says(4, "diez once doce"),
        says(5, "trece catorce quince"),
    ];
    let sung = |late: &[u64], skip: usize| {
        let mut heard = Vec::new();
        let mut voice = vec![0; 2000];
        for (n, ((text, start, _), late)) in lines.iter().zip(late).enumerate() {
            for (at, text) in (0..).zip(text.split(' ')) {
                let start = start + late + at * 600;
                if n != skip {
                    heard.push(word(start, start + 500, text));
                }
                let steps = (start / FRAME) as usize..((start + 500) / FRAME) as usize;
                voice[steps].fill(1000);
            }
        }
        let attacks = vec![0; voice.len() + 1];
        let heard = Heard {
            ears: vec![heard],
            voice,
            attacks,
        };
        found(&lines, &heard, 40_000, &|| true).unwrap()
    };
    let lyrics = sung(&[2000; 5], 2);
    assert_eq!(
        (lyrics.source, lyrics.marks),
        (LyricsSource::Found, LyricsMarks::Words)
    );
    for (line, (text, start, _)) in lyrics.lines.iter().zip(&lines) {
        let far = line.start.abs_diff(start + 2000);
        assert!(far <= 200, "{text}: {far} ms");
    }
    // Of another recording: each line is where it is heard, whatever they say.
    let late = [0, 3000, 5000, 8000, 11_000];
    let lyrics = sung(&late, usize::MAX);
    for ((line, (text, start, _)), late) in lyrics.lines.iter().zip(&lines).zip(late) {
        let far = line.start.abs_diff(start + late);
        assert!(far <= 200, "{text}: {far} ms");
    }
}
