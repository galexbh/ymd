use super::*;
use pretty_assertions::assert_eq;
use SingDifficulty::{Easy, Hard, Normal};

const ALL: [SingDifficulty; 3] = [Easy, Normal, Hard];

fn part(start: i64, end: i64) -> Part {
    Part { start, end }
}

/// A melody made of notes: when each one ends, and its pitch.
fn melody(notes: &[(i64, Option<f32>)]) -> Vec<Moment> {
    let mut melody = Vec::new();
    for (end, pitch) in notes {
        let sure = if pitch.is_some() { 0.9 } else { 0.0 };
        melody.resize(
            (end / STEP) as usize,
            Moment {
                pitch: *pitch,
                sure,
            },
        );
    }
    melody
}

/// Two lines of two words, and the second word of the last one is spoken.
fn song(difficulty: SingDifficulty) -> Score {
    let lines = [
        vec![part(1000, 1500), part(1500, 2000)],
        vec![part(3000, 3500), part(3500, 4000)],
    ];
    let melody = melody(&[
        (1000, None),
        (1500, Some(60.0)),
        (2000, Some(64.0)),
        (2300, None),
        // Nobody sings this one: it is of the choir.
        (2600, Some(70.0)),
        (3000, None),
        (3500, Some(62.0)),
    ]);
    Score::new(&lines, melody, difficulty, USUAL)
}

/// Sings from one moment to another, thirty times in a second.
fn sing(score: &mut Score, from: i64, to: i64, note: Option<f32>, level: f32) {
    for ms in (from..to).step_by(33) {
        score.hear(Heard { ms, note, level });
    }
}

fn points(score: &Score) -> u32 {
    score.tally().points
}

fn passed(score: &mut Score, ms: i64) -> Vec<(u32, SingVerdict)> {
    let passed = score.passed(ms).into_iter();
    passed.map(|over| (over.line, over.verdict)).collect()
}

#[test]
fn all_that_was_asked_is_ten_thousand() {
    for difficulty in ALL {
        let mut score = song(difficulty);
        assert_eq!(points(&score), 0);
        sing(&mut score, 1000, 1500, Some(60.0), 0.7);
        // An octave lower is the same note.
        sing(&mut score, 1500, 2000, Some(52.0), 0.7);
        // One line of two, and two words of three and a third.
        assert_eq!(points(&score), 5900);
        assert_eq!(passed(&mut score, 2100), []);
        assert_eq!(passed(&mut score, 2300), [(0, SingVerdict::Perfect)]);
        sing(&mut score, 3000, 3500, Some(62.0), 0.7);
        sing(&mut score, 3500, 4000, None, 0.7);
        let all = Tally {
            points: 10_000,
            hits: 100,
            best: Some(0),
        };
        assert_eq!(score.tally(), all);
        assert_eq!(passed(&mut score, 9000), [(1, SingVerdict::Perfect)]);
        assert_eq!(passed(&mut score, 9000), []);
        // Both are perfect, and the first one is longer: the other one is half spoken.
        assert_eq!(score.tally(), all);
    }
}

#[test]
fn silence_is_nothing() {
    for level in [0.0, 0.15] {
        let mut score = song(Easy);
        sing(&mut score, 0, 5000, Some(60.0), level);
        let missed = [(0, SingVerdict::Missed), (1, SingVerdict::Missed)];
        assert_eq!(passed(&mut score, 9000), missed);
        let nothing = Tally {
            points: 0,
            hits: 0,
            best: None,
        };
        assert_eq!(score.tally(), nothing);
    }
}

#[test]
fn a_line_that_asks_for_nothing_keeps_its_place() {
    let lines = [
        vec![],
        vec![part(1000, 1500)],
        vec![part(1600, 1600)],
        // Two voices at once: the one that ends first is told first.
        vec![part(2000, 5000)],
        vec![part(2500, 3000)],
    ];
    let mut score = Score::new(&lines, Vec::new(), Normal, USUAL);
    sing(&mut score, 2500, 3000, None, 0.7);
    let told = passed(&mut score, 9000);
    use SingVerdict::{Missed, Perfect};
    assert_eq!(told, [(1, Missed), (4, Perfect), (3, Missed)]);
    assert_eq!(score.tally().best, Some(4));
}

#[test]
fn the_best_line_is_the_longest_of_those_that_went_best() {
    let lines = [
        vec![part(1000, 1500)],
        vec![part(2000, 3000)],
        vec![part(4000, 5000)],
        vec![part(6000, 9000)],
    ];
    let notes = [(1000, None), (9000, Some(60.0))];
    let mut score = Score::new(&lines, melody(&notes), Normal, USUAL);
    sing(&mut score, 1000, 5000, Some(60.0), 0.7);
    // The last one goes well, and not as well as the others.
    sing(&mut score, 6000, 7450, Some(60.0), 0.7);
    // Those that are not over do not count yet.
    assert_eq!(score.tally().best, None);
    passed(&mut score, 1800);
    assert_eq!(score.tally().best, Some(0));
    passed(&mut score, 20_000);
    assert_eq!(score.tally().best, Some(1));
}

#[test]
fn starting_again_forgets_the_points_and_not_the_voice() {
    let mut score = song(Normal);
    sing(&mut score, 1000, 2000, Some(60.0), 0.5);
    assert!(points(&score) > 0);
    let gate = score.loudness.gate(score.usual);
    score.restart(0);
    assert_eq!((points(&score), score.tally().hits), (0, 0));
    assert_eq!(score.loudness.gate(score.usual), gate);
    sing(&mut score, 1000, 1500, Some(60.0), 0.7);
    sing(&mut score, 1500, 2000, Some(64.0), 0.7);
    assert_eq!(points(&score), 5900);

    // From further on, nothing is said of what was not sung.
    score.restart(2900);
    assert_eq!(passed(&mut score, 9000), [(1, SingVerdict::Missed)]);
}

#[test]
fn what_is_much_quieter_than_the_voice_is_not_the_voice() {
    // The speakers are 20 decibels under who sings.
    let mut score = song(Normal);
    sing(&mut score, 1000, 1500, Some(60.0), 0.8);
    sing(&mut score, 1500, 2000, Some(64.0), 0.45);
    let points = points(&score);
    assert!((2000..3000).contains(&points), "{points}");
}

/// The delay can grow while it plays, and then the voice goes back to where it already was.
#[test]
fn no_moment_counts_twice() {
    let sung = |times: usize| {
        let melody = melody(&[(2000, Some(60.0))]);
        let mut score = Score::new(&[vec![part(0, 2000)]], melody, Normal, USUAL);
        for _ in 0..times {
            sing(&mut score, 0, 800, Some(60.0), 0.7);
        }
        let some = points(&score);
        // From where it had not been yet, it goes on counting.
        sing(&mut score, 500, 2000, Some(60.0), 0.7);
        (some, points(&score))
    };
    let once = sung(1);
    assert!((1..5000).contains(&once.0), "{once:?}");
    assert_eq!(once.1, 10_000);
    assert_eq!([sung(2), sung(3)], [once; 2]);
}

/// Three minutes of one note, for somebody who was heard like this before.
fn long(usual: f32) -> Score {
    let melody = melody(&[(180_000, Some(60.0))]);
    Score::new(&[vec![part(0, 180_000)]], melody, Normal, usual)
}

/// Far from the microphone, once they tried it.
#[test]
fn a_quiet_voice_that_was_tried_is_a_voice_from_the_start() {
    let mut score = long(0.3);
    sing(&mut score, 0, 180_000, Some(60.0), 0.25);
    assert!(points(&score) > 9000);
}

/// With nobody singing, what is heard for the whole song is the song.
#[test]
fn the_speakers_never_become_the_voice() {
    let mut score = long(USUAL);
    sing(&mut score, 0, 180_000, Some(60.0), 0.33);
    assert_eq!(points(&score), 0);
}

#[test]
fn what_counts_as_a_voice_follows_who_sings() {
    let loud = |ms, level| Heard {
        ms,
        note: Some(60.0),
        level,
    };
    let mut score = long(USUAL);
    assert!(!score.hear(loud(0, CLEAR - 0.02)));
    assert!(score.hear(loud(33, CLEAR + 0.02)));
    // Somebody louder makes of that the room, and not a voice.
    sing(&mut score, 300, 8000, Some(60.0), 0.9);
    assert!(!score.hear(loud(8100, 0.55)));
    assert!(score.hear(loud(8200, 0.65)));
    // Shouting while they tried it does not mean that they will shout.
    let mut score = long(0.95);
    assert!(score.hear(loud(0, 0.4)));
}

/// What is seen while somebody tries the microphone.
#[test]
fn a_voice_is_known_once_it_was_heard_for_a_while() {
    let mut loudness = Loudness::default();
    loudness.add(0.4, TRUST - 1);
    assert_eq!(loudness.usual(), None);
    loudness.add(0.4, 1);
    assert_eq!(loudness.usual(), Some(0.4));
    loudness.add(0.9, 5);
    assert_eq!(loudness.usual(), Some(0.4));
    loudness.add(0.9, 5);
    assert_eq!(loudness.usual(), Some(0.9));
}

#[test]
fn a_spoken_word_only_asks_for_time() {
    let words = [vec![part(1000, 2000)]];
    for (until, expected) in [(1200, 0), (1450, 0), (1600, 10_000), (2000, 10_000)] {
        for note in [None, Some(50.0)] {
            let mut score = Score::new(&words, Vec::new(), Hard, USUAL);
            sing(&mut score, 1000, until, note, 0.6);
            assert_eq!(points(&score), expected, "{until}");
        }
    }
}

#[test]
fn a_spoken_word_is_worth_a_third() {
    // There are three words with a note, and a spoken one: three and a third.
    let mut spoken = song(Normal);
    sing(&mut spoken, 3500, 4000, None, 0.7);
    assert_eq!(points(&spoken), 900);
    let mut sung = song(Normal);
    sing(&mut sung, 3000, 3500, Some(62.0), 0.7);
    // Its line is also whole.
    assert_eq!(points(&sung), 2700 + 500);
}

#[test]
fn the_points_fall_little_by_little() {
    for difficulty in ALL {
        let mut before = 10_000;
        for tenths in 0..=30 {
            let words = [vec![part(0, 1000)]];
            let melody = melody(&[(1000, Some(60.0))]);
            let mut score = Score::new(&words, melody, difficulty, USUAL);
            let off = tenths as f32 / 10.0;
            sing(&mut score, 0, 1000, Some(60.0 - off), 0.7);
            let points = points(&score);
            // The line that is no longer whole is a step of 1000.
            assert!(
                points <= before && before - points <= 4000,
                "{off}: {points}"
            );
            before = points;
        }
        assert_eq!(before, 0);
    }
}

#[test]
fn a_harder_song_asks_for_more() {
    let points = |difficulty, off: f32| {
        let mut score = song(difficulty);
        sing(&mut score, 1000, 1500, Some(60.0 + off), 0.7);
        sing(&mut score, 1500, 2000, Some(64.0 + off), 0.7);
        points(&score)
    };
    assert_eq!(ALL.map(|difficulty| points(difficulty, 0.4)), [5900; 3]);
    let [easy, normal, hard] = ALL.map(|difficulty| points(difficulty, 1.4));
    assert!(easy > normal && normal > hard, "{easy} {normal} {hard}");
    assert_eq!(ALL.map(|difficulty| points(difficulty, 3.0)), [0; 3]);
}

#[test]
fn a_little_early_or_late_is_not_wrong() {
    for late in [-50, 50] {
        let mut score = song(Hard);
        sing(&mut score, 1000 + late, 1500 + late, Some(60.0), 0.7);
        sing(&mut score, 1500 + late, 2000 + late, Some(64.0), 0.7);
        let perfect = [(0, SingVerdict::Perfect)];
        assert_eq!(passed(&mut score, 2500), perfect, "{late}");
    }
    let mut score = song(Easy);
    sing(&mut score, 1400, 1900, Some(60.0), 0.7);
    assert_eq!(points(&score), 0);
}

#[test]
fn each_line_says_how_it_went() {
    for (until, verdict) in [
        (1400, SingVerdict::Perfect),
        (1270, SingVerdict::Good),
        (1200, SingVerdict::Almost),
        (1100, SingVerdict::Missed),
    ] {
        let line = [vec![part(1000, 1500)]];
        let melody = melody(&[(1500, Some(60.0))]);
        let mut score = Score::new(&line, melody, Normal, USUAL);
        sing(&mut score, 1000, until, Some(60.0), 0.7);
        assert_eq!(passed(&mut score, 9999), [(0, verdict)], "{until}");
    }
}

#[test]
fn a_strange_song_does_not_break_it() {
    let strange = Moment {
        pitch: Some(f32::NAN),
        sure: f32::INFINITY,
    };
    for (lines, melody) in [
        (vec![], vec![]),
        (vec![vec![]], vec![strange; 10]),
        (vec![vec![part(100, 100)]], vec![]),
        (vec![vec![part(500, 100), part(-90, 90)]], vec![strange; 10]),
    ] {
        let mut score = Score::new(&lines, melody, Easy, f32::NAN);
        sing(&mut score, -100, 1000, Some(f32::INFINITY), 1.0);
        assert!(points(&score) <= 10_000);
        score.passed(i64::MAX - 1000);
    }
}

/// The longest song there can be, asked for ten times a second.
#[test]
fn a_song_with_thousands_of_words_is_counted_at_once() {
    let words: Vec<_> = (0..5000).map(|n| part(n * 240, n * 240 + 200)).collect();
    let lines: Vec<_> = words.chunks(8).map(<[_]>::to_vec).collect();
    let melody = melody(&[(1_200_000, Some(60.0))]);
    let mut score = Score::new(&lines, melody, Normal, USUAL);
    let began = std::time::Instant::now();
    for second in 0..100 {
        score.passed(second * 1000);
        score.tally();
    }
    let took = began.elapsed();
    assert!(took < std::time::Duration::from_secs(1), "{took:?}");
}

/// «Martinillo», which is of everybody, sung by arithmetic. What `ymd-karaoke` found in it and what
/// its microphone hears with each thing in front: made once with its own code, as its tests do.
#[derive(serde::Deserialize)]
struct Martinillo {
    melody: Curve,
    notes: Vec<(i64, i64, f32)>,
    lines: Vec<Vec<(u64, u64, String)>>,
    /// When each thing is heard.
    at: Vec<i64>,
    heard: std::collections::HashMap<String, Voice>,
}

#[derive(serde::Deserialize)]
struct Curve {
    pitch: Vec<Option<f32>>,
    sure: Vec<f32>,
}

#[derive(serde::Deserialize)]
struct Voice {
    note: Vec<Option<f32>>,
    level: Vec<f32>,
}

/// The points are fair, whether the times of the words are known or only those of the lines.
#[test]
fn the_points_are_fair() {
    let song = include_str!("../../../tests/fixtures/karaoke/martinillo.json");
    let song: Martinillo = serde_json::from_str(song).unwrap();
    let moments = song.melody.pitch.iter().zip(&song.melody.sure);
    let melody = crate::karaoke::melody::Melody {
        moments: moments
            .map(|(pitch, sure)| Moment {
                pitch: *pitch,
                sure: sure / 100.0,
            })
            .collect(),
        notes: song
            .notes
            .iter()
            .map(|(start, end, pitch)| crate::karaoke::melody::Note {
                start: *start,
                end: *end,
                pitch: *pitch,
            })
            .collect(),
    };
    let lines: Vec<_> = song
        .lines
        .iter()
        .map(|words| crate::model::LyricLine {
            start: words[0].0,
            end: words[words.len() - 1].1,
            words: words
                .iter()
                .map(|(start, end, text)| crate::model::LyricWord {
                    text: text.clone(),
                    start: *start,
                    end: *end,
                })
                .collect(),
            sure: true,
        })
        .collect();
    let mut unfair = Vec::new();
    for (who, fair) in [
        ("original", 9500..=10_000),
        ("an octave lower", 9500..=10_000),
        ("three semitones higher", 0..=2500),
        ("another song", 0..=3000),
        ("the speakers", 0..=500),
        ("silence", 0..=0),
    ] {
        let voice = &song.heard[who];
        for marks in [
            crate::model::LyricsMarks::Words,
            crate::model::LyricsMarks::Lines,
        ] {
            let points = ALL.map(|difficulty| {
                let asked = melody.asked(&lines, marks);
                let mut score = Score::new(&asked, melody.moments.clone(), difficulty, USUAL);
                for ((ms, note), level) in song.at.iter().zip(&voice.note).zip(&voice.level) {
                    score.hear(Heard {
                        ms: *ms,
                        note: *note,
                        level: *level,
                    });
                }
                score.passed(i64::MAX / 2);
                points(&score)
            });
            println!("{who}, by {marks:?}: {points:?}");
            if !points.iter().all(|points| fair.contains(points)) {
                unfair.push((who, marks, points));
            }
        }
    }
    assert_eq!(unfair, []);
}
