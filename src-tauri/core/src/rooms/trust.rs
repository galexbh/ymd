//! What others say, before it is used: what can be stays, and the rest is as if nobody said it.

use super::say::{Card, Chosen, Gone, Person, Points};
use super::wire::PLACE_WAITS;
use crate::karaoke::{lyrics, name_of, share::Beat, talk, LONGEST};
use crate::model::RoomCharacter;

/// Characters of a title, of the name of a site and of an id there.
const TITLE_CHARS: usize = 200;
const SITE_MAX: usize = 64;
const ID_MAX: usize = 200;
/// And of the id of a character in the gallery.
const CHARACTER_MAX: usize = 40;
/// The most points of a song, and the most hits.
const POINTS_MAX: u32 = 10_000;
const HITS_MAX: u32 = 100;
/// What compressing a song can add to it, in milliseconds.
const ROUNDING: u64 = 1000;

/// The character of the folder that somebody is trying: only theirs.
const MINE: &str = "mine";

/// The character, if anybody can have it: one of ymd or of the gallery, by its name there.
pub fn character(character: Option<RoomCharacter>) -> Option<RoomCharacter> {
    character.filter(|RoomCharacter { id, .. }| {
        let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
        (1..=CHARACTER_MAX).contains(&id.len()) && id.bytes().all(plain) && id != MINE
    })
}

pub fn card(card: &Card) -> Card {
    Card {
        name: name_of(&card.name),
        character: character(card.character.clone()),
        ymd: String::new(),
    }
}

pub fn person(person: &Person) -> Person {
    Person {
        id: person.id,
        name: name_of(&person.name),
        character: character(person.character.clone()),
    }
}

pub fn gone(gone: &Gone) -> Gone {
    Gone {
        id: gone.id,
        name: name_of(&gone.name),
        character: character(gone.character.clone()),
        left: gone.left.map(|left| left.clamp(0, PLACE_WAITS)),
    }
}

/// The name of a site, as yt-dlp says it.
pub fn is_site(name: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'+' | b'-');
    (1..=SITE_MAX).contains(&name.len()) && name.bytes().all(plain)
}

pub fn chosen(mut chosen: Chosen) -> Option<Chosen> {
    let id = &chosen.id;
    let one_word = !id.contains(|c: char| c.is_whitespace() || c.is_control());
    let good = is_site(&chosen.extractor)
        && (1..=ID_MAX).contains(&id.len())
        && one_word
        && (1..=LONGEST + ROUNDING).contains(&chosen.ms);
    let title = lyrics::plain(&chosen.title);
    chosen.title = title.chars().take(TITLE_CHARS).collect();
    good.then_some(chosen)
}

/// `lines` are how many the song has.
pub fn points(points: Points, lines: usize) -> Option<Points> {
    let good = points.points <= POINTS_MAX
        && points.hits <= HITS_MAX
        && points.best.is_none_or(|best| is_line(best, lines));
    good.then_some(points)
}

fn is_line(line: u32, lines: usize) -> bool {
    usize::try_from(line).is_ok_and(|line| line < lines)
}

/// Whether somebody could have sung that in a song that lasts `ms`, with so many `lines`.
pub fn is_beat(beat: &Beat, ms: u64, lines: usize) -> bool {
    let end = ms.saturating_add(ROUNDING);
    let tally = Points {
        points: beat.points,
        hits: beat.hits,
        best: beat.best,
    };
    beat.ms <= end
        && points(tally, lines).is_some()
        && beat.lines.iter().all(|line| is_line(line.line, lines))
        && beat
            .notes
            .iter()
            .all(|voice| voice.ms <= end && talk::is_voice(voice.note, voice.level))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::karaoke::share::Voice;
    use crate::model::{LineVerdict, SingVerdict};

    fn of_gallery(id: &str) -> RoomCharacter {
        RoomCharacter {
            id: id.into(),
            version: 3,
        }
    }

    #[test]
    fn a_name_is_a_short_line() {
        let long = "ñ".repeat(100);
        for (said, is) in [
            ("  Ana \u{202e} María\n", "Ana María"),
            ("<b>Ana</b>", "<b>Ana</b>"),
            (&long, &long[..80]),
        ] {
            let said = Card {
                name: said.into(),
                character: None,
                ymd: "9".repeat(3000),
            };
            assert_eq!(card(&said).name, is);
        }
    }

    #[test]
    fn only_a_character_that_anybody_can_have_is_told() {
        let long = "a".repeat(CHARACTER_MAX + 1);
        for (id, good) in [
            ("xolo-1", true),
            ("luna", true),
            ("mine", false),
            ("", false),
            ("../../a", false),
            ("Xolo", false),
            ("data:image/png;base64,AAAA", false),
            (&long, false),
        ] {
            assert_eq!(character(Some(of_gallery(id))).is_some(), good, "{id}");
        }
    }

    #[test]
    fn a_song_is_of_a_site_and_never_an_address() {
        let song = |extractor: &str, id: &str, ms| {
            chosen(Chosen {
                extractor: extractor.into(),
                id: id.into(),
                title: format!("Una\u{202e} canción {}", "a".repeat(500)),
                ms,
                parts: 1,
            })
        };
        let good = song("Youtube", "SkVqJ1SGeL0", 200_000).unwrap();
        assert!(good.title.starts_with("Una canción a"));
        assert_eq!(good.title.chars().count(), TITLE_CHARS);
        for (extractor, id, ms) in [
            ("", "a", 1000),
            ("https://evil.com/", "a", 1000),
            ("Youtube", "", 1000),
            ("Youtube", "a b", 1000),
            ("Youtube", "a\n--exec", 1000),
            ("Youtube", "a", 0),
            ("Youtube", "a", LONGEST * 2),
        ] {
            assert!(song(extractor, id, ms).is_none(), "{extractor} {id} {ms}");
        }
    }

    #[test]
    fn nobody_has_more_points_than_there_are() {
        let line = |line| LineVerdict {
            line,
            verdict: SingVerdict::Good,
        };
        let voice = |ms, note, level| Voice {
            ms,
            note,
            level,
            heard: true,
        };
        let good = Beat {
            ms: 90_000,
            points: 10_000,
            hits: 100,
            best: Some(9),
            lines: vec![line(0), line(9)],
            notes: vec![voice(90_010, Some(60.0), 0.5)],
            ..Beat::default()
        };
        let with = |change: &dyn Fn(&mut Beat)| {
            let mut beat = good.clone();
            change(&mut beat);
            is_beat(&beat, 100_000, 10)
        };
        assert!(with(&|_| {}));
        assert!(!with(&|beat| beat.points = 10_001));
        assert!(!with(&|beat| beat.hits = 101));
        assert!(!with(&|beat| beat.best = Some(10)));
        assert!(!with(&|beat| beat.lines = vec![line(10)]));
        assert!(!with(&|beat| beat.ms = 200_000));
        assert!(!with(&|beat| beat.notes = vec![voice(200_000, None, 0.0)]));
        assert!(!with(&|beat| beat.notes = vec![voice(0, Some(200.0), 0.0)]));
        assert!(!with(&|beat| beat.notes = vec![voice(0, None, 1.2)]));
    }
}
