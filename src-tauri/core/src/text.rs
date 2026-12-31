//! Text that somebody else wrote, made safe to show: a title, the lyrics of a song, a name.

/// Letters that take no room and turn the text around or hide in it. The two that join letters are
/// not here: some languages need them.
fn is_hidden(c: char) -> bool {
    matches!(
        c,
        '\u{ad}' | '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{feff}'
    ) || ('\u{202a}'..='\u{202e}').contains(&c)
        || ('\u{2060}'..='\u{206f}').contains(&c)
}

/// A text in one line, with nothing in it that cannot be seen and a space between its words.
pub fn plain(text: &str) -> String {
    let seen = |word: &&str| word.contains(|c| !matches!(c, '\u{200c}' | '\u{200d}'));
    text.chars()
        .filter(|c| !is_hidden(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .filter(seen)
        .collect::<Vec<_>>()
        .join(" ")
}
