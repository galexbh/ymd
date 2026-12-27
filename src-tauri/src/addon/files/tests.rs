use super::*;
use pretty_assertions::assert_eq;

fn text(path: PathBuf, body: &str) -> Draft {
    let body = Body::Text(body.into());
    Draft { path, body }
}

fn drafts_in(dir: &Path) -> [Draft; 2] {
    [text(dir.join(SRT), "srt"), text(dir.join(TXT), "texto")]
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

/// The names a person said yes to.
fn agreed(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[test]
fn a_taken_name_is_told_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(TXT), "mío").unwrap();
    match create(&drafts_in(dir.path()), &|| true) {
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
        create(&drafts_in(dir.path()), &|| true),
        Err(Failure::Taken(_))
    ));
    // Replacing changes the link, not what it points to.
    std::fs::write(&outside, "ajeno").unwrap();
    replace(&drafts_in(dir.path()), &agreed(&[SRT, TXT]), "run", &|| {
        true
    })
    .unwrap();
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "ajeno");
    assert!(!dir.path().join(TXT).is_symlink());
}

#[test]
fn replacing_leaves_only_the_new_files() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(SRT), "viejo").unwrap();
    replace(&drafts_in(dir.path()), &agreed(&[SRT, TXT]), "run", &|| {
        true
    })
    .unwrap();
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
    let failed = replace(&drafts_in(dir.path()), &agreed(&[SRT, TXT]), "run", &|| {
        true
    });
    let Err(Failure::Error(e)) = failed else {
        panic!("{failed:?}")
    };
    assert!(e.detail.contains(&format!("(replaced: {SRT})")), "{e:?}");
    assert_eq!(names(dir.path()), [SRT, TXT]);
}

/// Two files with the same extension, as there are with a translation.
#[test]
fn both_languages_are_replaced_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let named = |name: &str| text(dir.path().join(format!("Uno.{name}")), name);
    let both = ["en.srt", "en.txt", "es.srt", "es.txt"].map(named);
    for draft in &both {
        std::fs::write(&draft.path, "mío").unwrap();
    }
    let names_of = both.iter().map(|draft| name(&draft.path));
    replace(&both, &names_of.collect::<Vec<_>>(), "run", &|| true).unwrap();
    assert_eq!(names(dir.path()).len(), 4);
    for draft in &both {
        let body = std::fs::read_to_string(&draft.path).unwrap();
        assert_eq!(Body::Text(body), draft.body);
    }
}

/// A yes is for the files the question named.
#[test]
fn a_file_nobody_was_asked_about_is_not_replaced() {
    let dir = tempfile::tempdir().unwrap();
    for name in [SRT, TXT] {
        std::fs::write(dir.path().join(name), "mío").unwrap();
    }
    match put(&drafts_in(dir.path()), &agreed(&[SRT]), "run", &|| true) {
        // The question names them all again.
        Err(Failure::Taken(taken)) => assert_eq!(taken, [SRT, TXT]),
        other => panic!("{other:?}"),
    }
    assert_eq!(names(dir.path()), [SRT, TXT]);
    for name in [SRT, TXT] {
        let body = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(body, "mío", "{name}");
    }
    put(&drafts_in(dir.path()), &agreed(&[SRT, TXT]), "run", &|| {
        true
    })
    .unwrap();
    let body = std::fs::read_to_string(dir.path().join(SRT)).unwrap();
    assert_eq!(body, "srt");
}

/// Canceled once everything is written, which without copying is when the names change.
#[test]
fn what_is_not_wanted_any_more_replaces_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let made = dir.path().join("hecho");
    std::fs::write(&made, "nuevo").unwrap();
    let song = dir.path().join("a (voz).mp3");
    std::fs::write(&song, "mío").unwrap();
    let draft = Draft {
        path: song.clone(),
        body: Body::File(made),
    };
    let yes = agreed(&["a (voz).mp3"]);
    assert!(put(&[draft], &yes, "run", &|| false).is_err());
    assert_eq!(std::fs::read_to_string(&song).unwrap(), "mío");
    assert_eq!(names(dir.path()), ["a (voz).mp3", "hecho"]);
}

#[test]
fn a_temporary_name_that_is_taken_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    for name in [SRT, TXT, ".ymd-run-1"] {
        std::fs::write(dir.path().join(name), "mío").unwrap();
    }
    assert!(
        replace(&drafts_in(dir.path()), &agreed(&[SRT, TXT]), "run", &|| {
            true
        })
        .is_err()
    );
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
    match create(&drafts, &|| true) {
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

/// What is made in the folder of a run, with a name of its own.
#[test]
fn a_file_that_is_made_already_gets_its_place() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let made = |name: &str| {
        let from = work.join(name);
        std::fs::write(&from, name).unwrap();
        Draft {
            path: dir.path().join(format!("{name}.m4a")),
            body: Body::File(from),
        }
    };
    let drafts = [made("voz"), made("música")];
    std::fs::write(&drafts[1].path, "mío").unwrap();
    let yes = agreed(&["música.m4a"]);
    assert!(matches!(put(&drafts, &[], "run", &|| true), Err(Failure::Taken(t)) if t == yes));
    put(&drafts, &yes, "run", &|| true).unwrap();
    std::fs::remove_dir_all(&work).unwrap();
    let read = |draft: &Draft| std::fs::read_to_string(&draft.path).unwrap();
    assert_eq!(drafts.each_ref().map(read), ["voz", "música"]);
    assert_eq!(names(dir.path()), ["música.m4a", "voz.m4a"]);
}

#[test]
fn a_full_disk_is_noticed_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    assert!(fits(dir.path(), 1024));
    for terabytes in [8, 18, 100, 1 << 20] {
        assert!(
            !fits(dir.path(), terabytes * 1_000_000_000_000),
            "{terabytes}"
        );
    }
    assert!(fits(&dir.path().join("gone"), 1024), "it doesn't tell");
    assert_eq!(names(dir.path()), [""; 0]);
}

/// Of a file in another disk, which has to be copied.
#[test]
fn a_copy_stops_when_nobody_wants_it() {
    let dir = tempfile::tempdir().unwrap();
    let to = dir.path().join("a.mp4");
    let steps = std::cell::Cell::new(0);
    let wanted = || {
        steps.set(steps.get() + 1);
        steps.get() < 3
    };
    let endless = &mut std::io::repeat(7);
    assert!(write_all(&to, endless, &wanted).is_err());
    assert_eq!((steps.get(), to.exists()), (3, false));

    let long = vec![7; COPY_STEP as usize + 5];
    write_all(&to, &mut long.as_slice(), &|| true).unwrap();
    assert!(std::fs::read(&to).unwrap() == long);
    // Somebody else's.
    assert!(write_all(&to, &mut long.as_slice(), &|| true).is_err());
    assert!(to.exists());
}
