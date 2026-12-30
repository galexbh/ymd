//! The short texts of a character: its name, who made it and its license.
//!
//! They can be in any script, and nothing in them can be hidden: neither a name that nobody sees nor
//! one that looks like another. `ymd-karaoke` has the same rule in its `characters/data.rs`, so what
//! it takes is what ymd shows.

/// The longest one.
const LETTERS: usize = 40;

/// A short line, as it can be shown. Nothing if it is not one.
pub fn line(given: &str) -> Option<String> {
    let text = given.trim();
    let seen = |letter: char| !letter.is_whitespace() && unseen(letter).is_none();
    let is_short = text.chars().take(LETTERS + 1).count() <= LETTERS;
    (is_short && text.chars().any(seen) && !has_hidden(text)).then(|| text.to_owned())
}

/// What is in a text and nobody sees.
#[derive(Clone, Copy, PartialEq)]
enum Unseen {
    /// It has no place in a name.
    Never,
    /// Chooses another shape of the letter before it.
    Shape,
    /// Joins the letters around it, or keeps them apart.
    Joiner,
}

/// What Unicode says that is not shown, what changes the direction or breaks the line, the blanks
/// that are not spaces, and what has no shape of its own.
#[rustfmt::skip]
const NEVER: [(char, char); 20] = [
    ('\u{ad}', '\u{ad}'), ('\u{34f}', '\u{34f}'), ('\u{61c}', '\u{61c}'), ('\u{70f}', '\u{70f}'),
    ('\u{115f}', '\u{1160}'), ('\u{17b4}', '\u{17b5}'), ('\u{200b}', '\u{200f}'),
    ('\u{2028}', '\u{202e}'), ('\u{2060}', '\u{206f}'), ('\u{2800}', '\u{2800}'),
    ('\u{3164}', '\u{3164}'), ('\u{e000}', '\u{f8ff}'), ('\u{fdd0}', '\u{fdef}'),
    ('\u{feff}', '\u{feff}'), ('\u{ffa0}', '\u{ffa0}'), ('\u{fff0}', '\u{fffb}'),
    ('\u{13430}', '\u{1343f}'), ('\u{1bca0}', '\u{1bca3}'), ('\u{1d173}', '\u{1d17a}'),
    // From here on there are only shapes, and letters that each one invents.
    ('\u{e0000}', char::MAX),
];

fn unseen(letter: char) -> Option<Unseen> {
    // The last two of each 65536 are none.
    let is_none = letter.is_control() || u32::from(letter) & 0xfffe == 0xfffe;
    match letter {
        '\u{180b}'..='\u{180d}' | '\u{180f}' | '\u{fe00}'..='\u{fe0f}' => Some(Unseen::Shape),
        '\u{e0100}'..='\u{e01ef}' => Some(Unseen::Shape),
        '\u{180e}' | '\u{200c}' | '\u{200d}' => Some(Unseen::Joiner),
        _ => {
            let is_never = |(from, to): &(char, char)| (*from..=*to).contains(&letter);
            (is_none || NEVER.iter().any(is_never)).then_some(Unseen::Never)
        }
    }
}

/// Whether what is not seen after a letter does something to it. After any other one it is only a
/// way to hide something.
fn fits(letter: char, after: char) -> bool {
    match after {
        '\u{180b}'..='\u{180f}' => matches!(letter, '\u{1800}'..='\u{18aa}'),
        // The emojis, some of which are a digit or a sign.
        '\u{fe0e}' | '\u{fe0f}' => matches!(
            letter,
            '#' | '*' | '0'..='9' | '©' | '®' | '\u{203c}'..='\u{3299}' | '\u{1f000}'..='\u{1faff}'
        ),
        // The ideographs, and those of Myanmar.
        '\u{fe00}'..='\u{fe0d}' | '\u{e0100}'.. => {
            matches!(
                letter,
                '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}'
            ) || after < '\u{e0100}' && matches!(letter, '\u{1000}'..='\u{109f}')
        }
        // From the Arabic script on, and the emojis.
        _ => letter >= '\u{600}',
    }
}

/// After each letter that is seen there can be one that chooses its shape and one that joins it.
fn has_hidden(text: &str) -> bool {
    let (mut letter, mut last) = (None, None);
    text.chars().any(|next| {
        let kind = unseen(next);
        let before = std::mem::replace(&mut last, kind);
        let goes = match kind {
            None => {
                letter = Some(next).filter(|next| !next.is_whitespace());
                return false;
            }
            Some(Unseen::Never) => false,
            Some(Unseen::Shape) => before.is_none(),
            Some(Unseen::Joiner) => before != Some(Unseen::Joiner),
        };
        !goes || letter.is_none_or(|letter| !fits(letter, next))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn a_text_is_a_short_line() {
        let long = "ñ".repeat(LETTERS);
        for (text, shown) in [
            ("Ana", "Ana"),
            ("  Ana López ", "Ana López"),
            ("<b>&\"", "<b>&\""),
            (&format!(" {long} "), &long),
        ] {
            assert_eq!(line(text).as_deref(), Some(shown));
        }
        for wrong in [
            "",
            "   ",
            "a\nb",
            "a\0",
            "a\u{7f}b",
            "a\u{85}b",
            "\u{202e}anA",
            "a\u{2028}b",
            "\u{200c} \u{fe0f}",
            "\u{feff}a\u{feff}",
            &format!("{long}a"),
        ] {
            assert_eq!(line(wrong), None, "{wrong:?}");
        }
    }

    #[test]
    fn a_name_can_be_of_any_script() {
        for name in [
            "José Ñáñez",
            "Nguyễn Thị Ánh",
            // The same accents apart from their letters.
            "Nguye\u{302}\u{303}n",
            "Σοφία",
            "Дмитрий",
            "שָׁלוֹם",
            "محمّد",
            "می\u{200c}خواهم",
            "क्\u{200d}ष",
            "শ্রী",
            // The last letter of some names in Malayalam.
            "രാജന്\u{200d}",
            "ශ්\u{200d}රී",
            "ณัฐพงษ์",
            "བསྟན་འཛིན",
            "မောင်",
            "မ\u{fe00}",
            "សុខា",
            "ᠬᠠᠷ\u{180e}ᠠ",
            "ᠠ\u{180b}ᠨ",
            "김민준",
            "\u{1100}\u{1161}\u{11a8}",
            "歌",
            // Two shapes of an ideograph that are in names of Japan.
            "葛\u{e0100}城",
            "神\u{fe00}谷",
            "ア゛",
            "⠁⠝⠁",
            "𞤀𞤣𞤤𞤢𞤥",
            "Ana 🎤",
            "👩🏽\u{200d}🎤",
            "❤\u{fe0f}",
            "👩\u{200d}❤\u{fe0f}\u{200d}👨",
            "🏳\u{fe0f}\u{200d}🌈",
            "1\u{fe0f}\u{20e3}",
            "🇭🇳",
            "©\u{fe0f}",
        ] {
            assert_eq!(line(name).as_deref(), Some(name));
        }
    }

    #[test]
    fn what_nobody_sees_is_not_in_a_name() {
        let never = [
            0xad, 0x34f, 0x61c, 0x70f, 0x115f, 0x1160, 0x17b4, 0x17b5, 0x180b, 0x180e, 0x180f,
            0x200b, 0x200c, 0x200d, 0x200e, 0x202a, 0x2060, 0x2065, 0x206f, 0x2800, 0x3164, 0xe000,
            0xfdd0, 0xfe00, 0xfe0d, 0xfe0e, 0xfe0f, 0xfeff, 0xffa0, 0xfff0, 0xfff9, 0xfffb, 0xfffe,
            0x13430, 0x1bca0, 0x1d173, 0x1d17a, 0x1ffff, 0xe0000, 0xe0001, 0xe0041, 0xe007f,
            0xe0100, 0xe0101, 0xe01ef, 0xe0fff, 0xf0000, 0x10ffff,
        ];
        for code in never {
            let one = char::from_u32(code).unwrap();
            for name in [
                one.to_string(),
                format!("{one} {one}"),
                format!("Ana{one}"),
                format!("Ana{one}{one}{one}"),
                format!("A{one}na"),
                format!("Ana {one}Luz"),
                format!("歌\u{3000}{one}花"),
            ] {
                assert_eq!(line(&name), None, "{code:x} {name:?}");
            }
        }
        // Not even after a letter that can have one.
        for name in [
            "می\u{200c}\u{200c}خ",
            "می\u{200c}\u{200d}خ",
            "葛\u{e0100}\u{e0101}",
            "葛\u{e0041}",
            "❤\u{fe0f}\u{fe0f}",
            "❤\u{200d}\u{fe0f}",
            "歌\u{180b}",
            "🏴\u{e0067}\u{e0062}\u{e007f}",
        ] {
            assert_eq!(line(name), None, "{name:?}");
        }
    }
}
