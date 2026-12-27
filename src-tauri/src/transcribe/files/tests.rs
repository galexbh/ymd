use super::*;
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
    create(&drafts_in(dir.path())).unwrap();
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
fn a_taken_name_is_told_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(TXT), "mío").unwrap();
    match create(&drafts_in(dir.path())) {
        Err(Failure::Taken(taken)) => assert_eq!(taken, [TXT]),
        other => panic!("{other:?}"),
    }
    assert_eq!(names(dir.path()), [TXT]);
    assert_eq!(
        std::fs::read_to_string(dir.path().join(TXT)).unwrap(),
        "mío"
    );
}

/// A link to a file elsewhere counts as taken, even when it leads nowhere.
#[cfg(unix)]
#[test]
fn a_link_is_never_followed() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    std::os::unix::fs::symlink(&outside, dir.path().join(TXT)).unwrap();
    assert!(matches!(
        create(&drafts_in(dir.path())),
        Err(Failure::Taken(_))
    ));
    // Replacing changes the link, not what it points to.
    std::fs::write(&outside, "ajeno").unwrap();
    replace(&drafts_in(dir.path()), "run").unwrap();
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "ajeno");
    assert!(!dir.path().join(TXT).is_symlink());
}

#[test]
fn replacing_leaves_only_the_new_files() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(SRT), "viejo").unwrap();
    replace(&drafts_in(dir.path()), "run").unwrap();
    assert_eq!(names(dir.path()), [SRT, TXT]);
    assert_eq!(
        std::fs::read_to_string(dir.path().join(SRT)).unwrap(),
        "srt"
    );
}

/// The second name is a folder with something in it, which nothing can replace.
#[test]
fn a_failed_replacement_says_what_changed_and_cleans_up() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(TXT)).unwrap();
    std::fs::write(dir.path().join(TXT).join("algo"), "x").unwrap();
    let e = replace(&drafts_in(dir.path()), "run").unwrap_err();
    assert!(e.detail.contains(&format!("(replaced: {SRT})")), "{e:?}");
    assert_eq!(names(dir.path()), [SRT, TXT]);
}

/// Two files with the same extension, as there are with a translation.
#[test]
fn both_languages_are_replaced_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let media = dir.path().join("Uno.mp4");
    let in_language = |code| {
        let (srt, text) = (format!("{code} srt"), format!("{code} txt"));
        drafts(&media, MediaKind::Video, Some(code), srt, text)
    };
    let mut both = in_language("en");
    both.extend(in_language("es"));
    for draft in &both {
        std::fs::write(&draft.path, "mío").unwrap();
    }
    replace(&both, "run").unwrap();
    assert_eq!(names(dir.path()).len(), 4);
    for draft in &both {
        assert_eq!(std::fs::read_to_string(&draft.path).unwrap(), draft.body);
    }
}

#[test]
fn a_temporary_name_that_is_taken_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    for name in [SRT, TXT, ".ymd-run-1"] {
        std::fs::write(dir.path().join(name), "mío").unwrap();
    }
    assert!(replace(&drafts_in(dir.path()), "run").is_err());
    assert_eq!(names(dir.path()), [".ymd-run-1", SRT, TXT]);
    for name in [SRT, TXT, ".ymd-run-1"] {
        let body = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(body, "mío", "{name}");
    }
}

#[test]
fn a_second_file_that_fails_takes_the_first_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut drafts = drafts_in(dir.path());
    drafts[1].path = dir.path().join("gone").join(TXT);
    match create(&drafts) {
        Err(Failure::Error(e)) => assert_eq!(e.code, ErrorCode::FileChanged),
        other => panic!("{other:?}"),
    }
    assert_eq!(names(dir.path()), [""; 0]);
}

#[test]
fn each_disk_problem_has_its_code() {
    for (kind, code) in [
        (ErrorKind::PermissionDenied, ErrorCode::FolderNotWritable),
        (ErrorKind::ReadOnlyFilesystem, ErrorCode::FolderNotWritable),
        (ErrorKind::StorageFull, ErrorCode::DiskFull),
        (ErrorKind::NotFound, ErrorCode::FileChanged),
        (ErrorKind::Other, ErrorCode::Unknown),
    ] {
        let e = error(Path::new("/a/b.txt"), &kind.into());
        assert_eq!(e.code, code);
        // Only the name: the detail is shown and may be copied somewhere.
        assert!(e.detail.starts_with("b.txt: "), "{}", e.detail);
    }
}

#[test]
fn a_stamp_tells_a_changed_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.mp4");
    std::fs::write(&file, "1").unwrap();
    let before = Stamp::of(&file).unwrap();
    assert_eq!(Stamp::of(&file).unwrap(), before);
    std::fs::write(&file, "22").unwrap();
    assert_ne!(Stamp::of(&file).unwrap(), before);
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
