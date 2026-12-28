use super::*;
use pretty_assertions::assert_eq;

const HOUR: u64 = 3_600_000;

fn cue(start: u64, end: u64, text: &str) -> Cue {
    Cue {
        start,
        end,
        text: text.into(),
    }
}

/// `json3` as YouTube sends recognized speech: a first event without text, one word per piece
/// and line breaks in events of their own.
fn speech(events: &[(i64, &[(&str, i64)])]) -> String {
    let mut all = vec![serde_json::json!({"tStartMs": 0, "dDurationMs": 209540, "id": 1})];
    for (start, words) in events {
        let segs: Vec<_> = words
            .iter()
            .enumerate()
            .map(|(i, (text, at))| match i {
                0 => serde_json::json!({"utf8": text, "acAsrConf": 242}),
                _ => serde_json::json!({"utf8": text, "tOffsetMs": at, "acAsrConf": 242}),
            })
            .collect();
        all.push(
            serde_json::json!({"tStartMs": start, "dDurationMs": 6360, "wWinId": 1, "segs": segs}),
        );
        all.push(
            serde_json::json!({"tStartMs": start + 3000, "dDurationMs": 3000, "aAppend": 1,
            "segs": [{"utf8": "\n"}]}),
        );
    }
    serde_json::json!({"wireMagic": "pb3", "events": all}).to_string()
}

#[test]
fn recognized_speech_is_regrouped_by_words() {
    let body = speech(&[
        (
            14_940,
            &[("Buenos", 0), (" días", 899), (" amigos.", 1_300)],
        ),
        (17_500, &[("a", 0), (" mi", 480), (" canal", 720)]),
    ]);
    let cues = parse("json3", &body, HOUR).unwrap();
    // The sentence ends the first one, and it lasts what its last word takes, not the 6 s that
    // YouTube leaves the line on screen.
    assert_eq!(
        cues,
        [
            cue(14_940, 16_800, "Buenos días amigos."),
            cue(17_500, 18_620, "a mi canal"),
        ]
    );
}

#[test]
fn a_pause_ends_a_caption_and_a_short_one_stays_a_second() {
    let body = speech(&[(1_000, &[("sí", 0), (" claro", 2_000)])]);
    let cues = parse("json3", &body, HOUR).unwrap();
    assert_eq!(cues, [cue(1_000, 2_000, "sí"), cue(3_000, 4_000, "claro")]);
}

#[test]
fn captions_made_of_words_keep_their_limits() {
    let words: Vec<String> = (0..400).map(|i| format!(" palabra{i}")).collect();
    let pieces: Vec<(&str, i64)> = words
        .iter()
        .enumerate()
        .map(|(i, w)| (w.as_str(), i as i64 * 350))
        .collect();
    let cues = parse("json3", &speech(&[(0, &pieces)]), HOUR).unwrap();
    assert!(cues.len() > 30, "{}", cues.len());
    for (i, c) in cues.iter().enumerate() {
        assert!(c.end > c.start && c.end - c.start <= MAX_MS, "{c:?}");
        assert!(c.text.lines().count() <= 2, "{c:?}");
        assert!(c.text.lines().all(|l| l.chars().count() <= WIDTH), "{c:?}");
        assert!(cues.get(i + 1).is_none_or(|next| c.end <= next.start));
    }
    // Not a word is lost.
    assert_eq!(plain(&cues).split_whitespace().count(), 400);
}

#[test]
fn japanese_has_no_spaces_and_shorter_lines() {
    let text = "今日はとても良い天気ですね。公園まで散歩に行きましょうか";
    let chars: Vec<String> = text.chars().map(String::from).collect();
    let pieces: Vec<(&str, i64)> = chars
        .iter()
        .enumerate()
        .map(|(i, c)| (c.as_str(), i as i64 * 150))
        .collect();
    let cues = parse("json3", &speech(&[(0, &pieces)]), HOUR).unwrap();
    assert!(cues
        .iter()
        .flat_map(|c| c.text.lines())
        .all(|l| l.chars().count() <= WIDE_WIDTH));
    assert_eq!(plain(&cues), format!("{text}\n"));
}

/// Two events next to each other, in a language with spaces.
#[test]
fn a_word_cut_in_two_pieces_stays_one() {
    let body = speech(&[(0, &[("I", 0), (" don", 200), ("'t", 300), (" know", 500)])]);
    assert_eq!(
        plain(&parse("json3", &body, HOUR).unwrap()),
        "I don't know\n"
    );
}

#[test]
fn captions_a_person_wrote_keep_their_blocks() {
    let body = serde_json::json!({"events": [
        {"tStartMs": 500, "dDurationMs": 2_000, "segs": [{"utf8": "Hola a todos,\nbienvenidos"}]},
        {"tStartMs": 9_000, "dDurationMs": 1_500, "segs": [{"utf8": "[Música]"}]},
    ]});
    let cues = parse("json3", &body.to_string(), HOUR).unwrap();
    assert_eq!(
        cues,
        [
            cue(500, 2_500, "Hola a todos,\nbienvenidos"),
            cue(9_000, 10_500, "[Música]"),
        ]
    );
    assert_eq!(plain(&cues), "Hola a todos, bienvenidos\n");
}

#[test]
fn web_vtt_loses_its_header_notes_and_styles() {
    let body =
        "\u{feff}WEBVTT\nKind: captions\n\nSTYLE\n::cue { color: red }\n\nNOTE a comment\n\n\
        intro\n00:01.000 --> 00:03.500 align:start position:0%\n<c.yellow>Tom &amp; Ana</c>\n\
        <00:00:02.000><i>dicen</i> 2 < 3\n\n01:00:00.000 --> 01:00:01.000\nfin";
    let cues = parse("vtt", body, 2 * HOUR).unwrap();
    assert_eq!(
        cues,
        [
            cue(1_000, 3_500, "Tom & Ana\ndicen 2 < 3"),
            cue(HOUR, HOUR + 1_000, "fin"),
        ]
    );
}

#[test]
fn subrip_with_windows_line_ends() {
    let body = "1\r\n00:00:01,000 --> 00:00:02,000\r\n{\\an8}Uno\r\n\r\n2\r\n00:00:02,500 --> 00:00:03,000\r\nDos\r\n";
    let cues = parse("srt", body, HOUR).unwrap();
    assert_eq!(cues, [cue(1_000, 2_000, "Uno"), cue(2_500, 3_000, "Dos")]);
    assert_eq!(
        srt(&cues),
        "1\n00:00:01,000 --> 00:00:02,000\nUno\n\n2\n00:00:02,500 --> 00:00:03,000\nDos\n\n"
    );
}

/// Whatever the site sends, the times go forward, never overlap and end with the video.
#[test]
fn times_are_put_in_order() {
    let body = "00:05.000 --> 00:04.000\ntarde\n\n00:01.000 --> 00:09.000\nprimero\n\n\
        00:08.000 --> 99:00:00.000\núltimo\n\n00:30.000 --> 00:31.000\nfuera\n\n\
        nan:nan --> 00:01.000\nnada\n\n-1:00 --> 00:01.000\nnada";
    let cues = parse("vtt", body, 10_000).unwrap();
    assert_eq!(
        cues,
        [
            cue(1_000, 5_000, "primero"),
            cue(5_000, 6_000, "tarde"),
            cue(8_000, 10_000, "último"),
        ]
    );
}

#[test]
fn a_caption_repeated_on_a_border_is_one_and_two_voices_share_theirs() {
    let body = "00:01.000 --> 00:03.000\nhola\n\n00:01.000 --> 00:03.000\nhola\n\n\
        00:04.000 --> 00:05.000\n- ¿Sí?\n\n00:04.000 --> 00:06.000\n- No\n\n\
        00:06.000 --> 00:07.000\n- No";
    let cues = parse("vtt", body, HOUR).unwrap();
    assert_eq!(
        cues,
        [
            cue(1_000, 3_000, "hola"),
            cue(4_000, 6_000, "- ¿Sí?\n- No"),
            cue(6_000, 7_000, "- No"),
        ]
    );
    assert_eq!(plain(&cues), "hola\n- ¿Sí?\n- No\n- No\n");
}

/// Text cannot pass for a time, leave control characters or open a blank line in the file.
#[test]
fn hostile_text_stays_text() {
    let body = serde_json::json!({"events": [{"tStartMs": 0, "dDurationMs": 900, "segs": [
        {"utf8": "a\u{0}\u{1b}[31m\n\n\n2\n00:00:09,000 --> 00:00:10,000\n<script>b</script>\u{200b}"}]}]});
    let cues = parse("json3", &body.to_string(), HOUR).unwrap();
    let file = srt(&cues);
    assert_eq!(file.matches("-->").count(), 1, "{file}");
    assert_eq!(file.matches("\n\n").count(), 1, "{file}");
    assert!(!file.contains(['\u{0}', '\u{1b}', '\u{200b}']) && !file.contains("script"));
}

/// Megabytes made to be slow: going over them again for every bracket, line or caption would
/// take minutes. Going once takes a second at most, so the limit leaves room for a slow machine.
#[test]
fn hostile_text_is_read_once() {
    const SIZE: usize = 1024 * 1024;
    let one = |text: String| format!("WEBVTT\n\n00:01.000 --> 00:02.000\n{text}\n");
    // With how much text must come out of each, so that none is left out before the slow part.
    let mut bodies: Vec<(String, usize)> = ["<", "<a", "{\\", "[", "[a", "<a{\\", "」"]
        .map(|piece| (one(piece.repeat(SIZE / piece.len())), SIZE / 2))
        .to_vec();
    // Captions that only close quotes, and captions at the same time, which are joined. All of
    // them differ from the one before, or they would be taken for repeated.
    let quotes = |n: usize| {
        let (at, text) = (n / 1000, "」".repeat(1 + n % 2));
        format!(
            "00:{at:02}.{0:03} --> 00:{at:02}.{0:03}\n{text}\n\n",
            n % 1000
        )
    };
    bodies.push(((0..60_000).map(quotes).collect(), 60_000 * 4));
    let joined = |n: usize| format!("00:01.000 --> 00:02.000\nabcdefgh {n}\n\n");
    bodies.push(((0..200_000).map(joined).collect(), 200_000 * 10));
    std::thread::scope(|threads| {
        for (body, at_least) in bodies {
            threads.spawn(move || {
                let started = std::time::Instant::now();
                let cues = parse("vtt", &body, HOUR).unwrap();
                let (srt, plain) = (srt(&cues), plain(&cues));
                let took = started.elapsed();
                let start: String = body.chars().take(60).collect();
                assert!(srt.len() + plain.len() > at_least, "{start}");
                assert!(took.as_secs() < 30, "{took:?} {start}");
            });
        }
    });
}

#[test]
fn a_bracket_that_never_closes_is_text() {
    let body = "00:01.000 --> 00:02.000\n2 < 3 <b>sí</b> {no} {\\an8}[a [Música] fin";
    let cues = parse("vtt", body, HOUR).unwrap();
    assert_eq!(cues[0].text, "2 < 3 sí {no} [a [Música] fin");
    assert_eq!(plain(&cues), "2 < 3 sí {no} [a fin\n");
}

#[test]
fn text_is_split_in_paragraphs() {
    let far = cue(5_000, 6_000, "Otro tema.");
    let cues = [cue(0, 1_000, "Uno."), cue(2_900, 3_000, "Dos."), far];
    assert_eq!(plain(&cues), "Uno. Dos.\n\nOtro tema.\n");

    // Without pauses, a long one ends with its sentence.
    let talk: Vec<Cue> = (0..40)
        .map(|i| {
            cue(
                i * 1_000,
                i * 1_000 + 1_000,
                "Una frase de treinta letras más.",
            )
        })
        .collect();
    assert_eq!(plain(&talk).matches("\n\n").count(), 2);
}

#[test]
fn sounds_are_not_text_but_hidden_words_are() {
    let cues = [
        cue(0, 1_000, "[Música]"),
        cue(1_000, 2_000, "♪ la la ♪"),
        cue(2_000, 3_000, "qué [ __ ] frío [risas]"),
    ];
    assert_eq!(plain(&cues), "la la qué [ __ ] frío\n");
    assert_eq!(plain(&cues[..1]), "");
    // A file with nothing else has nobody who speaks.
    assert!(speak(&cues) && !speak(&cues[..1]) && !speak(&[]));
}

#[test]
fn a_file_that_is_not_captions_is_refused() {
    assert_eq!(parse("json3", "<html>", HOUR), None);
    assert_eq!(parse("ttml", "<tt/>", HOUR), None);
    assert_eq!(parse("vtt", "<html>nope", HOUR), Some(vec![]));
}

#[test]
fn heard_words_become_captions_with_their_own_times() {
    let word = |start, end, text: &str| (start, end, text.to_string());
    let words = vec![
        word(1_000, 1_300, "Hola"),
        word(1_400, 2_600, "a todos."),
        word(2_700, 3_000, "Adiós"),
        // A pause, from the end of the last word and not from its start.
        word(3_600, 3_900, "ya."),
    ];
    assert_eq!(
        spoken(words, HOUR),
        [
            cue(1_000, 2_600, "Hola a todos."),
            cue(2_700, 3_600, "Adiós"),
            cue(3_600, 4_600, "ya."),
        ]
    );
    assert_eq!(spoken(vec![], HOUR), []);
}

/// The program is another one, and what it says is not trusted.
#[test]
fn heard_words_are_kept_in_order_and_inside_the_file() {
    let words = vec![
        (9_000, 2_000, "<b>tarde</b>".to_string()),
        (0, u64::MAX, "antes -->\u{7}".to_string()),
        (u64::MAX, u64::MAX, "fuera".to_string()),
        (5_000, 5_100, "  ".to_string()),
    ];
    let cues = spoken(words, 10_000);
    let texts: Vec<&str> = cues.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["antes\n->", "tarde"]);
    assert!(cues.windows(2).all(|two| two[0].end <= two[1].start));
    assert!(cues.iter().all(|c| c.start < c.end && c.end <= 10_000));
}
