//! Unit tests of [`super`].

use super::*;
use crate::diagnostics::logging::written_by;
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn system_copy_outdated_only_when_older_than_a_real_tag() {
    let spec = crate::deps::catalog::spec(
        DepId::Ytdlp,
        crate::deps::catalog::Platform::current(),
        crate::deps::catalog::YTDLP_NIGHTLY_REPO,
    );
    let src = spec.source.unwrap();
    let v = |s: &str| Some(s.to_string());
    assert!(system_outdated(&src, "2026.10.07.234512", &v("2026.03.17")));
    assert!(!system_outdated(
        &src,
        "2026.10.07.234512",
        &v("2026.10.07.234512")
    ));
    assert!(!system_outdated(&src, "2026.08.19", &v("2026.10.01")));
    assert!(!system_outdated(&src, "2026.08.19", &None));
    let mut rolling = src.clone();
    rolling.tag = Some("latest".into());
    assert!(!system_outdated(&rolling, "latest", &v("N-1")));
}

#[test]
fn swap_replaces_and_cleans_old() {
    let dir = tempfile::tempdir().unwrap();
    let final_ = dir.path().join("tool");
    let staged = dir.path().join("tool.part");
    std::fs::write(&final_, b"v1").unwrap();
    std::fs::write(&staged, b"v2").unwrap();
    swap_into_place(&staged, &final_).unwrap();
    assert_eq!(std::fs::read(&final_).unwrap(), b"v2");
    assert!(!staged.exists());
    assert!(!with_suffix(&final_, ".old").exists());
}

#[test]
fn swap_into_empty_slot_and_failed_swap_restores() {
    let dir = tempfile::tempdir().unwrap();
    let final_ = dir.path().join("tool");
    let staged = dir.path().join("tool.part");
    std::fs::write(&staged, b"v1").unwrap();
    swap_into_place(&staged, &final_).unwrap();
    assert_eq!(std::fs::read(&final_).unwrap(), b"v1");
    // Staged file missing: the rename fails and the old binary comes back.
    assert!(swap_into_place(&staged, &final_).is_err());
    assert_eq!(std::fs::read(&final_).unwrap(), b"v1");
}

fn rt(path: &str) -> JsRuntimeInfo {
    JsRuntimeInfo {
        name: crate::model::JsRuntimeName::Node,
        path: path.into(),
        version: Some("24.0.0".into()),
        managed: false,
    }
}

#[test]
fn runtime_cache_expires_after_the_ttl() {
    let ttl = Duration::from_secs(600);
    let t0 = Instant::now();
    let mut c = RuntimeCache::default();
    assert!(c.fresh(t0, ttl).is_none(), "empty");
    c.store(t0, vec![rt("node")]);
    assert_eq!(
        c.fresh(t0 + Duration::from_secs(599), ttl).unwrap().len(),
        1
    );
    assert!(c.fresh(t0 + ttl, ttl).is_none(), "expired");
    // An empty detection is cached too (no runtime installed).
    c.store(t0, vec![]);
    assert!(c.fresh(t0, ttl).is_some_and(|v| v.is_empty()));
}

#[tokio::test]
async fn tools_reuse_the_detection_until_invalidated() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::new(dir.path().into(), dir.path().into(), None);
    let m = DepsManager::new(paths, UpdateChannel::Stable);
    // Seed the cache with a runtime no detection would find: `tools` must reuse it.
    m.runtimes
        .lock()
        .await
        .store(Instant::now(), vec![rt("cached-node")]);
    let first = m.tools().await.js_runtime.map(|r| r.path);
    assert_eq!(first.as_deref(), Some("cached-node"));
    m.invalidate_tools().await;
    let again = m.tools().await.js_runtime.map(|r| r.path);
    assert_ne!(again.as_deref(), Some("cached-node"), "detected afresh");
    // A report refreshes the cache as well.
    m.runtimes
        .lock()
        .await
        .store(Instant::now(), vec![rt("cached-node")]);
    let report = m.report(false).await.unwrap();
    assert!(report
        .js_runtimes_found
        .iter()
        .all(|r| r.path != "cached-node"));
    let after = m.tools().await.js_runtime.map(|r| r.path);
    assert_ne!(after.as_deref(), Some("cached-node"));
}

#[test]
fn interrupted_install_leftovers_are_cleaned_when_idle() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    let work = bin.join(".ymd-work-ytdlp-0123456789abcdef0123456789abcdef");
    std::fs::create_dir_all(work.join("extract")).unwrap();
    std::fs::write(bin.join("yt-dlp.exe.part"), b"x").unwrap();
    std::fs::write(bin.join("yt-dlp.exe"), b"x").unwrap();
    // While an install runs nothing of it is touched.
    let slot = install_lock(&bin, DepId::Ffmpeg);
    let guard = slot.turn.try_lock().unwrap();
    let exes = ["yt-dlp.exe".to_string()];
    clean_old_files(&bin, &exes);
    assert!(work.exists() && bin.join("yt-dlp.exe.part").exists());
    drop(guard);
    clean_old_files(&bin, &exes);
    assert!(!work.exists());
    assert!(!bin.join("yt-dlp.exe.part").exists());
    assert!(bin.join("yt-dlp.exe").exists());
}

#[tokio::test]
async fn leftovers_are_cleaned_before_the_first_use() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let exe = exe_name("yt-dlp");
    let mut ours = vec![
        format!("{exe}.0123456789abcdef0123456789abcdef.old"),
        format!("{exe}.part"),
    ];
    // Every tool ymd installs here, which depends on the platform (no FFmpeg on macOS).
    let tools = managed_file_names(UpdateChannel::Stable);
    assert!(tools.contains(&exe));
    ours.extend(tools.iter().map(|tool| format!("{tool}.old")));
    // The bin dir may be a folder the user already had things in.
    let theirs = [
        exe.clone(),
        "backup.old".into(),
        "video.mp4.part".into(),
        format!("{exe}.mine.old"),
        "my-yt-dlp.old".into(),
        // A model somebody is downloading: ymd doesn't do it here.
        "parakeet-ultra-Q8_0.gguf.part".into(),
    ];
    for f in ours.iter().chain(&theirs) {
        std::fs::write(bin.join(f), b"x").unwrap();
    }
    let paths = AppPaths::new(
        dir.path().into(),
        dir.path().into(),
        Some(bin.to_str().unwrap()),
    );
    let mgr = DepsManager::new(paths, UpdateChannel::Stable);
    // ymd makes it on the main thread, which must not wait for the folder.
    for f in &ours {
        assert!(bin.join(f).exists(), "{f} was cleaned too soon");
    }
    mgr.tools().await;
    for f in &ours {
        assert!(!bin.join(f).exists(), "{f} is a leftover of ymd");
    }
    for f in &theirs {
        assert!(bin.join(f).exists(), "{f} is not ymd's to delete");
    }
}

/// It goes back to its place if the new one can't take it.
#[test]
fn a_copy_that_is_being_replaced_is_not_a_leftover() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("yt-dlp.exe.old");
    std::fs::write(&old, b"v1").unwrap();
    let exes = ["yt-dlp.exe".to_string()];
    let slot = install_lock(dir.path(), DepId::Ytdlp);
    let turn = slot.turn.try_lock().unwrap();
    clean_old_files(dir.path(), &exes);
    assert!(old.is_file());
    drop(turn);
    clean_old_files(dir.path(), &exes);
    assert!(!old.exists());
}

/// An update that failed half-way, and could not be undone, left only the `.old` copy.
#[test]
fn a_tool_left_only_as_old_is_put_back() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let exes = ["yt-dlp.exe".to_string(), "aria2c.exe".to_string()];
    manifest::update(&bin, |m| {
        m.deps.insert(
            "ytdlp".into(),
            manifest::Entry {
                tag: "1".into(),
                revision: "1".into(),
                asset: "yt-dlp.exe".into(),
                verified: true,
                installed_at: "2026-12-24T00:00:00Z".into(),
                files: vec!["yt-dlp.exe".into()],
            },
        );
    })
    .unwrap();
    std::fs::write(bin.join("yt-dlp.exe.old"), b"v1").unwrap();
    // The user removed this one: the manifest no longer lists it.
    std::fs::write(bin.join("aria2c.exe.old"), b"v1").unwrap();
    clean_old_files(&bin, &exes);
    assert_eq!(std::fs::read(bin.join("yt-dlp.exe")).unwrap(), b"v1");
    assert!(!bin.join("yt-dlp.exe.old").exists());
    assert!(!bin.join("aria2c.exe").exists() && !bin.join("aria2c.exe.old").exists());
    // With the tool in place, a leftover is only a leftover.
    std::fs::write(bin.join("yt-dlp.exe.old"), b"v0").unwrap();
    clean_old_files(&bin, &exes);
    assert_eq!(std::fs::read(bin.join("yt-dlp.exe")).unwrap(), b"v1");
    assert!(!bin.join("yt-dlp.exe.old").exists());
}

#[test]
fn failed_restore_says_where_the_copy_is() {
    let dir = tempfile::tempdir().unwrap();
    let (old, final_) = (dir.path().join("tool.old"), dir.path().join("tool"));
    let cause = || std::io::Error::new(std::io::ErrorKind::PermissionDenied, "in use");
    let e = restore(&old, &final_, cause());
    assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied);
    let text = e.to_string();
    assert!(
        text.starts_with("in use") && text.contains("tool.old"),
        "{text}"
    );
    // When it can be put back, only the cause is reported.
    std::fs::write(&old, b"v1").unwrap();
    assert_eq!(restore(&old, &final_, cause()).to_string(), "in use");
    assert_eq!(std::fs::read(&final_).unwrap(), b"v1");
}

#[test]
fn suffix() {
    assert_eq!(
        with_suffix(Path::new("a/yt-dlp.exe"), ".part"),
        Path::new("a/yt-dlp.exe.part")
    );
}

/// Two programs that go together. An update stops at the one that is `missing` among the new ones.
#[test]
fn a_half_done_update_is_not_whole() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let mut spec = catalog::spec(DepId::Separator, Platform::current(), "");
    (spec.model, spec.extra) = (None, None);
    let names = ["ymd-separate", "ymd-separate-gpu"].map(exe_name);
    let update = |version: &str, missing: Option<usize>| {
        let new = tempfile::tempdir().unwrap();
        let staged = |(i, name): (usize, &String)| {
            let from = new.path().join(name);
            if missing != Some(i) {
                std::fs::write(&from, version).unwrap();
            }
            (from, bin.join(name))
        };
        let program = Program {
            release: Release {
                tag_name: version.into(),
                published_at: None,
                assets: Vec::new(),
            },
            asset: Asset {
                name: "program.tar.gz".into(),
                browser_download_url: String::new(),
                size: 0,
                updated_at: None,
                digest: None,
            },
            verified: true,
            files: names.iter().enumerate().map(staged).collect(),
        };
        let fetched = Fetched {
            program: Some(program),
            languages: Vec::new(),
            extra: None,
        };
        put(&bin, &spec, fetched)
    };
    let there = || {
        let read = |name| std::fs::read_to_string(bin.join(name)).unwrap();
        names.each_ref().map(read)
    };
    let whole = || is_whole(&bin, &spec, &Manifest::load(&bin));

    update("v1", None).unwrap();
    assert!(whole());
    update("v2", Some(1)).unwrap_err();
    assert_eq!(there(), ["v2", "v1"]);
    assert!(!whole(), "one of each version");
    update("v2", None).unwrap();
    assert_eq!(there(), ["v2", "v2"]);
    assert!(whole());
    // Nothing was replaced, so there is nothing to repair.
    update("v3", Some(0)).unwrap_err();
    assert_eq!(there(), ["v2", "v2"]);
    assert!(whole());
}

/// A folder in its place, with so long a name that it cannot be moved aside either.
#[test]
fn what_could_not_be_removed_is_told() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    let (gone, stays) = ("old.gguf", "x".repeat(255));
    std::fs::create_dir_all(bin.join(&stays)).unwrap();
    std::fs::write(bin.join(gone), b"a model").unwrap();
    let mut spec = catalog::spec(DepId::Separator, Platform::current(), "");
    (spec.model, spec.extra) = (None, None);
    let list = |files: Vec<String>| {
        manifest::update(&bin, |m| {
            let entry = m.deps.entry(manifest::key(spec.id).into()).or_default();
            entry.files = files;
        })
        .unwrap();
    };
    let update = || {
        let new = tempfile::tempdir().unwrap();
        let staged = new.path().join("model");
        std::fs::write(&staged, b"new").unwrap();
        let fetched = Fetched {
            program: None,
            languages: Vec::new(),
            extra: Some((staged, bin.join("new.gguf"))),
        };
        written_by(|| put(&bin, &spec, fetched).unwrap())
    };

    list(vec![gone.into()]);
    assert_eq!(update(), "");
    assert!(!bin.join(gone).exists());
    list(vec![stays.clone()]);
    let log = update();
    assert!(log.contains(&stays), "{log}");
    assert!(bin.join(&stays).exists() && bin.join("new.gguf").is_file());
}

/// It is on a thread of its own, with files open in the folder that is about to be removed.
#[tokio::test]
async fn canceling_stops_the_extraction() {
    const SIZE: u64 = 4_000_000;
    let dir = tempfile::tempdir().unwrap();
    let (archive, dest) = (dir.path().join("a.tar.gz"), dir.path().join("extract"));
    let gz = std::fs::File::create(&archive).unwrap();
    let gz = flate2::write::GzEncoder::new(gz, flate2::Compression::none());
    let mut tar = tar::Builder::new(gz);
    let mut header = tar::Header::new_gnu();
    header.set_size(SIZE);
    let zeros = std::io::Read::take(std::io::repeat(0), SIZE);
    tar.append_data(&mut header, "tool", zeros).unwrap();
    tar.into_inner().unwrap().finish().unwrap();

    let (wanted, asked) = watch::channel(true);
    let (began, ended) = (Arc::new(Notify::new()), Arc::new(AtomicBool::new(false)));
    let extraction = {
        let (began, ended, dest) = (Arc::clone(&began), Arc::clone(&ended), dest.clone());
        blocking(move || {
            // It waits here to be canceled, however long this computer takes, so it is never at its end.
            let still_wanted = || {
                began.notify_one();
                let limit = Instant::now() + Duration::from_secs(20);
                while *asked.borrow() && Instant::now() < limit {
                    std::thread::sleep(Duration::from_millis(1));
                }
                *asked.borrow()
            };
            let files = ["tool".to_string()];
            let done = archive::extract(&archive, ArchiveKind::TarGz, &files, &dest, &still_wanted);
            ended.store(true, Ordering::Relaxed);
            done
        })
    };
    let done = unless_canceled(extraction, began.notified(), wanted).await;
    assert!(done.unwrap_err().is::<Canceled>());
    assert!(ended.load(Ordering::Relaxed), "it is still going on");
    let written = std::fs::metadata(dest.join("tool")).map_or(0, |file| file.len());
    assert!(written < SIZE, "it went on to its end");
}

/// Something begins to use it while its removal waits for its turn.
#[tokio::test]
async fn a_tool_in_use_is_not_removed() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let paths = AppPaths::new(dir.path().into(), dir.path().into(), bin.to_str());
    let mgr = DepsManager::new(paths, UpdateChannel::Stable);
    let exe = mgr.paths.bin("yt-dlp");
    std::fs::write(&exe, b"v1").unwrap();
    let used = std::cell::Cell::new(false);
    let free = || {
        anyhow::ensure!(!used.get(), "in use");
        Ok(())
    };
    let slot = install_lock(&bin, DepId::Ytdlp);
    let turn = slot.turn.lock().await;
    let mut removal = Box::pin(mgr.remove_if(DepId::Ytdlp, free));
    let waiting = tokio::time::timeout(Duration::from_millis(200), &mut removal).await;
    assert!(waiting.is_err());
    used.set(true);
    drop(turn);
    assert_eq!(removal.await.unwrap_err().to_string(), "in use");
    assert!(exe.is_file());
    used.set(false);
    mgr.remove_if(DepId::Ytdlp, free).await.unwrap();
    assert!(!exe.exists());
}

/// Every thread that may wait for a disk is waiting, as for a folder that doesn't answer. If any
/// other thread looked at the folder, it would miss what arrives meanwhile.
#[test]
fn a_slow_folder_does_not_stop_the_rest() {
    const THREADS: usize = 4;
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let paths = AppPaths::new(dir.path().into(), dir.path().into(), bin.to_str());
    let mgr = DepsManager::new(paths, UpdateChannel::Stable);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(THREADS)
        .build()
        .unwrap();
    runtime.block_on(async {
        let slow = Arc::new(std::sync::Barrier::new(THREADS + 1));
        for _ in 0..THREADS {
            let slow = Arc::clone(&slow);
            tokio::task::spawn_blocking(move || slow.wait());
        }
        let mut report = Box::pin(mgr.report(false));
        assert!(futures_util::poll!(&mut report).is_pending());
        std::fs::write(mgr.paths.bin("aria2c"), b"it arrives now").unwrap();
        slow.wait();
        let report = report.await.unwrap();
        let aria2c = report.deps.iter().find(|dep| dep.id == DepId::Aria2c);
        assert_eq!(aria2c.unwrap().state, DepState::Installed);
    });
}
