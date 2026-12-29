use super::*;
use pretty_assertions::assert_eq;
use std::cell::Cell;

/// A song of 18 s made here: what is sung is a saw, over a noise that is hardly heard.
const TOTAL: u64 = 18_000;
const LINES: [&str; 5] = [
    "Ya no quiero volver",
    "a la casa sin ti",
    "oh oh la luna",
    "Ya no quiero volver",
    "a la casa de ayer",
];
/// When each word is really sung.
const SUNG: [(u64, u64); 22] = [
    (1000, 1240),
    (1280, 1500),
    (1560, 2100),
    (2140, 2900),
    (3600, 3700),
    (3740, 3900),
    (3940, 4500),
    (4560, 4900),
    (4960, 5800),
    (7000, 7900),
    (8100, 9000),
    (9100, 9260),
    (9300, 10100),
    (12000, 12240),
    (12280, 12500),
    (12560, 13100),
    (13140, 13900),
    (14600, 14700),
    (14740, 14900),
    (14940, 15500),
    (15560, 15800),
    (15860, 16900),
];
/// What is heard in the voice alone, and in all of the song: neither is right.
const VOICE: [(u64, u64, &str); 14] = [
    (1060, 1260, "Ya"),
    (1260, 1520, "no"),
    (1540, 2100, "quiero"),
    (2120, 2800, "bolver,"),
    (3700, 3900, "la"),
    (3920, 4500, "caza"),
    (4520, 4900, "sin"),
    (9080, 9280, "La"),
    (9280, 10000, "luna."),
    (12080, 12520, "Yano"),
    (12540, 13080, "quiero"),
    (14760, 14900, "la"),
    (14920, 15480, "casa"),
    (15900, 16700, "ayer"),
];
const SONG: [(u64, u64, &str); 12] = [
    (1580, 2100, "quiero"),
    (2160, 2700, "volver"),
    (3560, 3700, "a"),
    (3720, 3900, "la"),
    (3960, 4480, "casa"),
    (7040, 8800, "[Música]"),
    (12600, 13100, "quiero"),
    (13120, 13900, "volver"),
    (14640, 14900, "allá"),
    (14960, 15500, "casa"),
    (15600, 15780, "de"),
    (15800, 16600, "ayer"),
];

fn always() -> bool {
    true
}

fn audio() -> Vec<u8> {
    let mut seed: u64 = 1;
    let noise = std::iter::repeat_with(|| {
        seed = (seed * 1_103_515_245 + 12_345) % (1 << 31);
        (seed >> 16) as i32 % 41 - 20
    });
    let mut samples: Vec<i32> = noise.take(TOTAL as usize * 16).collect();
    for (n, (start, end)) in SUNG.into_iter().enumerate() {
        let pitch = 180 + 20 * (n % 5);
        let sung = start as usize * 16..end as usize * 16;
        for (at, sample) in samples
            .iter_mut()
            .enumerate()
            .take(sung.end)
            .skip(sung.start)
        {
            *sample += (at * pitch % 16_000 * 12_000 / 16_000) as i32 - 6000;
        }
    }
    let samples = samples.into_iter().map(|sample| sample as i16);
    samples.flat_map(i16::to_le_bytes).collect()
}

fn ear(said: &[(u64, u64, &str)]) -> Vec<LyricWord> {
    let said = said
        .iter()
        .map(|(start, end, text)| (*start, *end, (*text).into()));
    words(said.collect(), TOTAL)
}

fn heard() -> Heard {
    let (voice, attacks) = voice::listen(&audio(), &always).unwrap();
    Heard {
        ears: vec![ear(&VOICE), ear(&SONG)],
        voice,
        attacks,
    }
}

fn free<'a>(lines: &[&'a str]) -> Vec<Known<'a>> {
    lines.iter().map(|line| Known::Free(line)).collect()
}

/// `word start end` of each one.
fn times(lines: &[LyricLine]) -> Vec<(&str, u64, u64)> {
    let words = lines.iter().flat_map(|line| &line.words);
    words.map(|w| (w.text.as_str(), w.start, w.end)).collect()
}

/// What `b-align.mjs`, the script that this comes from, says of the same song. It was measured with
/// 40 songs marked by hand: 98 % of the words in Spanish and 96 % in English are within 0.3 s.
#[test]
fn the_times_are_those_of_the_script_that_was_measured() {
    let placed = place(&free(&LINES), &heard(), TOTAL, &always).unwrap();
    // A word ends where the next one begins, at the latest: that is not of the script.
    let expected = [
        ("Ya", 1140, 1260),
        ("no", 1260, 1520),
        ("quiero", 1600, 2120),
        ("volver", 2142, 2920),
        ("a", 3640, 3720),
        ("la", 3750, 3920),
        ("casa", 3943, 4520),
        ("sin", 4520, 4920),
        ("ti", 4960, 5800),
        ("oh", 7000, 7920),
        ("oh", 8080, 9000),
        ("la", 9160, 9280),
        ("luna", 9280, 10120),
        ("Ya", 12160, 12340),
        ("no", 12340, 12520),
        ("quiero", 12610, 13120),
        ("volver", 13120, 13920),
        ("a", 14570, 14720),
        ("la", 14788, 14920),
        ("casa", 14940, 15520),
        ("de", 15600, 15800),
        ("ayer", 15815, 16920),
    ];
    let got = times(&placed.lines);
    let starts = |times: &[(&str, u64, u64)]| -> Vec<_> {
        times
            .iter()
            .map(|(word, start, _)| format!("{word} {start}"))
            .collect()
    };
    assert_eq!(starts(&got), starts(&expected));
    // How much voice there is goes in thousandths here, and that can decide between two ends that
    // cost the same.
    for ((word, _, end), (.., expected)) in got.iter().zip(expected) {
        assert!(
            end.abs_diff(expected) <= FRAME,
            "{word}: {end}, not {expected}"
        );
    }
    assert!((placed.sure - 0.6136).abs() < 0.001, "{}", placed.sure);
}

#[test]
fn a_line_is_sure_when_most_of_it_was_heard() {
    let placed = place(&free(&LINES), &heard(), TOTAL, &always).unwrap();
    let sure: Vec<_> = placed.lines.iter().map(|line| line.sure).collect();
    // Of the third one, only two words of four and by one of the two.
    assert_eq!(sure, [true, true, false, true, true]);
}

/// The song is heard only in its second chorus. Without anything else, that is where the first one
/// goes; with captions it stays where a person put it.
#[test]
fn a_repeated_chorus_stays_in_its_caption() {
    let mut heard = heard();
    heard.ears = vec![ear(&VOICE[9..]), ear(&SONG[6..])];
    let around = |text, start, end| Known::Around(text, start, end);
    let lines = [
        around(LINES[0], 1200, 3100),
        around(LINES[1], 3500, 5900),
        around(LINES[2], 6900, 10_200),
        around(LINES[3], 11_800, 13_900),
        around(LINES[4], 14_500, 17_000),
    ];
    let placed = place(&lines, &heard, TOTAL, &always).unwrap().lines;
    // Nobody heard these: they are where the caption says, and are marked whole.
    for (line, start) in placed.iter().zip([1200, 3500, 6900]) {
        assert_eq!((line.start, line.sure), (start, false));
    }
    // And these are where they were heard, not where the caption begins.
    for (line, start) in placed[3..].iter().zip([12_000, 14_600]) {
        assert!(line.sure && line.start.abs_diff(start) <= 200, "{line:?}");
    }
}

#[test]
fn a_caption_is_enough_when_nobody_listens() {
    let mut heard = heard();
    heard.ears.clear();
    let lines = [Known::Around("Ya no quiero", 1000, 2000)];
    let placed = place(&lines, &heard, TOTAL, &always).unwrap();
    let line = &placed.lines[0];
    assert_eq!((line.start, line.end, line.sure), (1000, 2000, true));
    // Longer words take longer.
    let lengths: Vec<_> = line.words.iter().map(|w| w.end - w.start).collect();
    assert_eq!(lengths[0], lengths[1]);
    assert!(lengths[2] > lengths[0]);

    // Without captions they go where there is voice, and nobody is sure.
    let placed = place(&free(&["Ya no quiero"]), &heard, TOTAL, &always).unwrap();
    assert_eq!((placed.sure, placed.lines[0].sure), (0.0, false));
}

#[test]
fn a_line_with_a_time_of_its_own_keeps_it() {
    let heard = heard();
    let first = place(&free(&LINES), &heard, TOTAL, &always).unwrap().lines;
    // Somebody says when the third one begins, writes the second one again and leaves the rest.
    let lines = [
        Known::Kept(&first[0]),
        Known::Free("a mi casa sin ti"),
        Known::From(LINES[2], 6500),
        Known::Kept(&first[3]),
        Known::Kept(&first[4]),
    ];
    let again = place(&lines, &heard, TOTAL, &always).unwrap().lines;
    for n in [0, 3, 4] {
        assert_eq!(again[n], first[n]);
    }
    assert_eq!(again[1].words.len(), 5);
    assert!(
        again[1].start >= first[0].end && again[1].end <= 6500,
        "{:?}",
        again[1]
    );
    assert_eq!((again[2].start, again[2].sure), (6500, true));

    // Even before the end of the last word, which is then shorter.
    let lines = [Known::Kept(&first[0]), Known::From(LINES[1], 2500)];
    let again = place(&lines, &heard, TOTAL, &always).unwrap().lines;
    assert_eq!((again[0].end, again[1].start), (2500, 2500));
}

/// Nothing that is said to it can put a word out of the song or before the last one.
#[test]
fn the_times_are_in_order_and_inside_the_song_whatever_is_known() {
    let heard = heard();
    let long = "la ".repeat(600);
    let nothing = Heard::default();
    let late = LyricLine {
        start: 17_000,
        end: 99_000,
        words: vec![LyricWord {
            start: 17_000,
            end: 99_000,
            text: "tarde".into(),
        }],
        sure: true,
    };
    let cases = [
        vec![Known::From("uno dos", 90_000), Known::Free("tres")],
        vec![
            Known::From("uno", 5000),
            Known::From("dos", 1000),
            Known::From("tres", 1000),
        ],
        vec![Known::Kept(&late), Known::Free("fin")],
        vec![
            Known::Around("uno", 9000, 3000),
            Known::Around("dos", 50_000, 60_000),
        ],
        vec![Known::Free(&long)],
        vec![Known::Free("… —"), Known::Free("你好 世界")],
    ];
    for (n, lines) in cases.iter().enumerate() {
        for heard in [&heard, &nothing] {
            let placed = place(lines, heard, TOTAL, &always).unwrap();
            assert_eq!(placed.lines.len(), lines.len());
            assert!((0.0..=1.0).contains(&placed.sure), "{}", placed.sure);
            let mut last = 0;
            for (_, start, end) in times(&placed.lines) {
                assert!(
                    last <= start && start <= end && end <= TOTAL,
                    "{n}: {placed:?}"
                );
                last = start;
            }
        }
    }
    let none = place(&[], &heard, TOTAL, &always).unwrap();
    assert_eq!((none.lines.len(), none.sure), (0, 1.0));
}

/// It is asked often, in each of the three parts, and stops at once.
#[test]
fn it_stops_when_it_is_no_longer_wanted() {
    let heard = heard();
    let asked = Cell::new(0);
    let count = || {
        asked.set(asked.get() + 1);
        true
    };
    place(&free(&LINES), &heard, TOTAL, &count).unwrap();
    let all = asked.get();
    assert!(all > LINES.len() * 4, "{all}");
    for limit in 0..all {
        asked.set(0);
        let until = || {
            asked.set(asked.get() + 1);
            asked.get() <= limit
        };
        assert!(place(&free(&LINES), &heard, TOTAL, &until).is_none());
        assert_eq!(asked.get(), limit + 1);
    }
    assert!(voice::listen(&audio(), &|| false).is_none());
}

#[test]
fn what_a_program_heard_is_put_in_order_and_inside_the_song() {
    let said = vec![
        (5000, 99_000, "dos".into()),
        (1000, 500, " u no ".into()),
        (2000, 2100, "...".into()),
        (3000, 3100, "x".repeat(300)),
        (TOTAL, TOTAL + 10, "tarde".into()),
    ];
    let words = words(said, TOTAL);
    let words: Vec<_> = words
        .iter()
        .map(|w| (w.start, w.end, w.text.as_str()))
        .collect();
    assert_eq!(words, [(1000, 1000, "uno"), (5000, TOTAL, "dos")]);

    // S6: neither too many nor, between all of them, too long.
    let many = |text: &str| {
        let said = (0..20_000).map(|n| (n, n + 1, text.to_owned()));
        super::words(said.collect(), 20_000)
    };
    assert_eq!(many("a").len(), WORDS_MAX);
    let long = many(&"a".repeat(WORD_MAX));
    assert_eq!(long.len(), ALL_MAX / WORD_MAX);
    assert_eq!(long.last().unwrap().start, long.len() as u64 - 1);
}

mod letters_ {
    use super::*;
    use pretty_assertions::assert_eq;

    fn find(lyrics: &str, said: &[(u64, u64, &str)]) -> Vec<Option<(f64, f64)>> {
        let words: Vec<_> = lyrics.split(' ').map(letters::of).collect();
        let known = words.iter().map(|letters| letters::Known {
            letters,
            room: None,
        });
        let ear = Ear::new(&ear(said));
        let found = ear.find(&known.collect::<Vec<_>>(), (0.0, 18.0), &always);
        let round = |n: f64| (n * 1000.0).round() / 1000.0;
        let found = found.unwrap().into_iter();
        found
            .map(|word| word.map(|w| (round(w.at), round(w.share))))
            .collect()
    }

    #[test]
    fn two_ways_of_writing_a_word_have_the_same_letters() {
        let text = |word| letters::of(word).into_iter().collect::<String>();
        assert_eq!(text("¡Ñandú,"), "nandu");
        assert_eq!(text("don’t"), "dont");
        assert_eq!(text("ÇA"), "ca");
        assert_eq!(text("24/7"), "247");
        assert_eq!(text("Привет"), "привет");
        assert_eq!(text("—"), "");
    }

    #[test]
    fn an_oh_is_told_from_a_word() {
        let is = |word| letters::is_vocable(&letters::of(word));
        for word in [
            "oh", "Ooh", "uuuh", "mmm", "hmhm", "mhm", "lalala", "na-na", "woah", "heeh",
        ] {
            assert_eq!(is(word), word != "hmhm", "{word}");
        }
        for word in [
            "no", "la", "casa", "nada", "done", "alone", "dale", "me", "hm", "", "a",
        ] {
            assert!(!is(word), "{word}");
        }
    }

    #[test]
    fn words_are_found_though_they_were_heard_otherwise() {
        let said = [
            (1000, 1500, "yano"),
            (1500, 2000, "quier"),
            (2050, 2500, "bolver"),
        ];
        let found = find("ya no quiero volver jamás", &said);
        // The first one of the song begins a little later than it was said.
        assert_eq!(found[0], Some((1.08, 1.0)));
        assert_eq!(found[1], Some((1.29, 1.0)));
        assert_eq!(found[2].map(|(at, _)| at), Some(1.5));
        // Its first letter is another one: it begins before the second.
        assert_eq!(found[3], Some((2.05, 0.833)));
        assert_eq!(found[4], None);
    }

    #[test]
    fn a_word_begins_before_it_is_said_after_a_short_pause() {
        let said = [
            (1000, 1500, "uno"),
            (1700, 2000, "dos"),
            (3000, 3500, "tres"),
        ];
        let at: Vec<_> = find("uno dos tres", &said).into_iter().flatten().collect();
        assert_eq!(at, [(1.08, 1.0), (1.63, 1.0), (3.08, 1.0)]);
    }

    #[test]
    fn a_repeated_word_goes_with_those_around_it() {
        let said = [
            (1000, 1300, "otra"),
            (5000, 5300, "noche"),
            (5300, 5600, "otra"),
        ];
        let found = find("otra vez esta noche otra vez", &said);
        let at: Vec<_> = found
            .iter()
            .map(|word| word.map(|(at, _)| at.floor()))
            .collect();
        assert_eq!(at, [Some(1.0), None, None, Some(5.0), Some(5.0), None]);
    }

    #[test]
    fn nothing_is_found_where_nobody_said_anything() {
        assert_eq!(find("uno dos", &[]), [None, None]);
        assert_eq!(find("", &[(1000, 1300, "otra")]), [None]);
    }
}

mod voice_ {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn it_tells_where_somebody_sings_and_where_each_word_begins() {
        let (voice, attacks) = voice::listen(&audio(), &always).unwrap();
        assert_eq!((voice.len(), attacks.len()), (450, 451));
        let step = |ms: u64| usize::try_from(ms / FRAME).unwrap();
        for (start, end) in SUNG {
            let sung = &voice[step(start) + 1..step(end) - 1];
            assert!(sung.iter().all(|voice| *voice > 900), "{start}: {sung:?}");
        }
        for silence in [&voice[..24], &voice[step(6000)..step(6900)], &voice[425..]] {
            assert!(silence.iter().all(|voice| *voice < 10), "{silence:?}");
        }
        // After a silence, that is where the strongest ones are.
        for start in [1000, 3600, 7000, 12_000, 14_600] {
            let near = &attacks[step(start) - 1..=step(start) + 1];
            assert!(near.iter().any(|attack| *attack > 900), "{start}: {near:?}");
        }
        assert!(attacks[step(6000)..step(6900)]
            .iter()
            .all(|attack| *attack < 100));
    }

    #[test]
    fn silence_and_a_song_that_is_too_short_are_no_trouble() {
        assert_eq!(voice::listen(&[], &always), Some((vec![], vec![0])));
        assert_eq!(voice::listen(&[1, 2, 3], &always), Some((vec![], vec![0])));
        let (voice, attacks) = voice::listen(&vec![0; 64_000], &always).unwrap();
        assert_eq!((voice.len(), attacks.len()), (50, 51));
        assert!(attacks.iter().all(|attack| *attack == 0));
    }
}
