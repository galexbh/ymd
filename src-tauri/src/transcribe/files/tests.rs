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
    assert!(e.detail.contains(&format!("({SRT} was replaced)")), "{e:?}");
    assert_eq!(names(dir.path()), [SRT, TXT]);
}

#[test]
fn a_temporary_name_that_is_taken_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    for name in [SRT, TXT, ".ymd-run-txt"] {
        std::fs::write(dir.path().join(name), "mío").unwrap();
    }
    assert!(replace(&drafts_in(dir.path()), "run").is_err());
    assert_eq!(names(dir.path()), [".ymd-run-txt", SRT, TXT]);
    for name in [SRT, TXT, ".ymd-run-txt"] {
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
