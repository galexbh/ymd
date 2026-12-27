//! What the files of a separation are called: `song.mp3` → `song (instrumental).mp3`. The catalog
//! doesn't remember them, so the name is also how ymd finds what a file has already.

use crate::model::{MediaKind, SeparationOutput as Output};
use std::path::{Path, PathBuf};

/// The most a name may take: UTF-16 units on Windows, bytes on the others.
const NAME_MAX: usize = 255;

/// In Spanish and in English. Both are found, whatever the language of ymd is now.
fn words(output: Output) -> [&'static str; 2] {
    match output {
        Output::Instrumental => ["instrumental", "instrumental"],
        Output::Vocals => ["voz", "vocals"],
        Output::Karaoke => ["karaoke", "karaoke"],
    }
}

/// What it adds to a name or a title, such as `(voz)`.
pub fn label(output: Output, english: bool) -> String {
    let [spanish, in_english] = words(output);
    format!("({})", if english { in_english } else { spanish })
}

/// The outputs a file can have, in the order they are shown.
pub fn offered(kind: MediaKind) -> &'static [Output] {
    match kind {
        MediaKind::Audio => &[Output::Instrumental, Output::Vocals],
        MediaKind::Video => &[Output::Instrumental, Output::Vocals, Output::Karaoke],
    }
}

/// How each output is saved: that of the original when players know it, or the usual one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Mp3,
    M4a,
    Opus,
    Flac,
    Mp4,
    Mov,
    Mkv,
    Webm,
}

impl Format {
    pub fn of(media: &Path, output: Output) -> Self {
        let ext = media.extension().unwrap_or_default().to_string_lossy();
        match (output, ext.to_ascii_lowercase().as_str()) {
            (Output::Karaoke, "mp4" | "m4v") => Self::Mp4,
            (Output::Karaoke, "mov") => Self::Mov,
            (Output::Karaoke, "webm") => Self::Webm,
            (Output::Karaoke, _) => Self::Mkv,
            (_, "mp3") => Self::Mp3,
            (_, "opus") => Self::Opus,
            (_, "flac") => Self::Flac,
            _ => Self::M4a,
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Opus => "opus",
            Self::Flac => "flac",
            Self::Mp4 => "mp4",
            Self::Mov => "mov",
            Self::Mkv => "mkv",
            Self::Webm => "webm",
        }
    }
}

/// Where `output` of `media` goes.
pub fn place(media: &Path, output: Output, english: bool) -> PathBuf {
    let end = format!(
        " {}.{}",
        label(output, english),
        Format::of(media, output).ext()
    );
    let stem = media.file_stem().unwrap_or_default().to_string_lossy();
    let stem = shortened(&stem, NAME_MAX - end.len());
    media.with_file_name(format!("{stem}{end}"))
}

/// The start of `name` that fits in `limit`.
fn shortened(name: &str, limit: usize) -> &str {
    let mut taken = 0;
    let fits = |c: &char| {
        taken += if cfg!(windows) {
            c.len_utf16()
        } else {
            c.len_utf8()
        };
        taken <= limit
    };
    let end = name.chars().take_while(fits).map(char::len_utf8).sum();
    name.get(..end).unwrap_or(name)
}

/// The last file there is of `output`, in either language. May block (disk).
pub fn made(media: &Path, output: Output) -> Option<PathBuf> {
    let there = [false, true]
        .map(|english| place(media, output, english))
        .into_iter()
        .filter_map(|file| {
            let meta = std::fs::metadata(&file).ok().filter(|m| m.is_file())?;
            Some((meta.modified().ok(), file))
        });
    there.max_by_key(|(at, _)| *at).map(|(_, file)| file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use Output::{Instrumental, Karaoke, Vocals};

    fn name(media: &str, output: Output, english: bool) -> String {
        let file = place(&Path::new("/v").join(media), output, english);
        assert_eq!(file.parent(), Some(Path::new("/v")));
        file.file_name().unwrap().to_string_lossy().into_owned()
    }

    #[test]
    fn each_output_has_its_name_and_its_format() {
        for (media, output, expected) in [
            ("canción.mp3", Instrumental, "canción (instrumental).mp3"),
            ("canción.MP3", Vocals, "canción (voz).mp3"),
            ("A. b [id].opus", Vocals, "A. b [id] (voz).opus"),
            ("a.flac", Instrumental, "a (instrumental).flac"),
            ("a.wav", Instrumental, "a (instrumental).m4a"),
            ("a.ogg", Vocals, "a (voz).m4a"),
            ("vídeo.mp4", Vocals, "vídeo (voz).m4a"),
            ("vídeo.mp4", Karaoke, "vídeo (karaoke).mp4"),
            ("vídeo.webm", Karaoke, "vídeo (karaoke).webm"),
            ("vídeo.avi", Karaoke, "vídeo (karaoke).mkv"),
            ("no extension", Vocals, "no extension (voz).m4a"),
        ] {
            assert_eq!(name(media, output, false), expected);
        }
        assert_eq!(name("a.mp4", Vocals, true), "a (vocals).m4a");
    }

    #[test]
    fn a_long_name_keeps_what_says_which_one_it_is() {
        for letter in ["a", "ñ", "歌", "🎵"] {
            let long = name(&format!("{}.mp4", letter.repeat(250)), Karaoke, false);
            assert!(long.ends_with(&format!("{letter} (karaoke).mp4")), "{long}");
            let size = if cfg!(windows) {
                long.encode_utf16().count()
            } else {
                long.len()
            };
            assert!(size <= NAME_MAX && size > NAME_MAX - 4, "{size}");
        }
    }

    #[test]
    fn finds_what_was_made_in_either_language() {
        let dir = tempfile::tempdir().unwrap();
        let media = dir.path().join("a.mp4");
        assert_eq!(made(&media, Vocals), None);
        std::fs::create_dir(place(&media, Karaoke, false)).unwrap();
        assert_eq!(made(&media, Karaoke), None, "a folder is not ymd's");

        let english = place(&media, Vocals, true);
        std::fs::write(&english, "x").unwrap();
        assert_eq!(made(&media, Vocals), Some(english.clone()));
        let spanish = place(&media, Vocals, false);
        std::fs::write(&spanish, "x").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        let file = std::fs::File::options().write(true).open(&spanish);
        file.unwrap().set_modified(later).unwrap();
        assert_eq!(made(&media, Vocals), Some(spanish));
    }
}
