use super::*;
use crate::addon::files::{name, put};
use pretty_assertions::assert_eq;

fn drafts_in(dir: &Path) -> Vec<Draft> {
    let media = dir.join("Vídeo – 1.5 [id].mp4");
    drafts(
        &media,
        MediaKind::Video,
        Some("es"),
        "srt".into(),
        "texto".into(),
    )
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

const SRT: &str = "Vídeo – 1.5 [id].es.srt";
const TXT: &str = "Vídeo – 1.5 [id].es.txt";

#[test]
fn a_video_gets_two_files_and_a_song_only_the_text() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = crate::history::History::open_in_memory().unwrap();
    put(&drafts_in(dir.path()), &[], "run", &|| true, &catalog).unwrap();
    assert_eq!(names(dir.path()), [SRT, TXT]);
    assert_eq!(
        std::fs::read_to_string(dir.path().join(TXT)).unwrap(),
        "texto"
    );

    let song = dir.path().join("Tema.mp3");
    let song = drafts(&song, MediaKind::Audio, None, "srt".into(), "letra".into());
    let paths: Vec<_> = song.iter().map(|d| name(&d.path)).collect();
    assert_eq!(paths, ["Tema.txt"]);
}

#[test]
fn the_language_of_a_text_is_in_its_name() {
    let of = |media: &str, text: &str| {
        let found = language_in(Path::new(media), &Path::new("/v").join(text));
        found.map(|language| language.unwrap_or_else(|| "?".into()))
    };
    assert_eq!(of("/v/A b.mp4", "A b.es.txt").as_deref(), Some("es"));
    assert_eq!(of("/v/A b.mp4", "A b.txt").as_deref(), Some("?"));
    assert_eq!(of("/v/A.en.mp4", "A.en.txt").as_deref(), Some("?"));
    for other in [
        "B.es.txt",
        "A b.notes.txt",
        "A b.es.srt",
        "A b.ES.txt",
        "A b.",
    ] {
        assert_eq!(of("/v/A b.mp4", other), None, "{other}");
    }
}

#[test]
fn the_last_text_is_the_one_to_open() {
    let dir = tempfile::tempdir().unwrap();
    let media = dir.path().join("a.mp4");
    let write = |name: &str| std::fs::write(dir.path().join(name), "x").unwrap();
    let opens = |original: &str| {
        let languages = ["en", "es", "fr"].into_iter();
        let text = last(
            &media,
            MediaKind::Video,
            dir.path().join(original),
            languages,
        );
        text.file_name().unwrap().to_string_lossy().into_owned()
    };
    write("a.es.srt");
    write("a.es.txt");
    assert_eq!(opens("a.es.txt"), "a.es.txt");
    // Alone, it is not ymd's.
    write("a.fr.txt");
    assert_eq!(opens("a.es.txt"), "a.es.txt");
    write("a.en.srt");
    write("a.en.txt");
    assert_eq!(opens("a.es.txt"), "a.en.txt");
}
