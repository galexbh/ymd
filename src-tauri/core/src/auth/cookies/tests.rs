//! Unit tests of [`super`].

use super::*;

const VALID: &str = "# Netscape HTTP Cookie File\n\
# comment\n\
\n\
.example.com\tTRUE\t/\tTRUE\t2000000000\tSID\tsynthetic1\n\
#HttpOnly_.Example.com\tTRUE\t/\tFALSE\t0\tHSID\tsynthetic2\n\
sub.test.org\tFALSE\t/path\tFALSE\t1999999999\tempty_value\t\n";

#[test]
fn test_argv_carries_network_flags_before_the_url() {
    let cookies = vec!["--cookies".to_string(), "/tmp/jar.txt".to_string()];
    let plain = test_argv(
        &Tools::default(),
        &NetworkSettings::default(),
        &cookies,
        TEST_URL,
    );
    assert!(!plain
        .iter()
        .any(|a| a == "--proxy" || a == "-4" || a == "-6" || a == "--retries"));
    let net = NetworkSettings {
        proxy: Some("socks5://[::1]:1080".into()),
        ip_version: crate::model::IpVersion::V4,
        socket_timeout_s: Some(10),
        retries: Some(3),
    };
    let a = test_argv(&Tools::default(), &net, &cookies, TEST_URL);
    let at = |f: &str| a.iter().position(|x| x == f).unwrap();
    // The detail on screen is yt-dlp's own line, apostrophes and all.
    assert_eq!(a[at("--encoding") + 1], "utf-8");
    // A rate limit may only show up as a warning.
    assert!(!a.iter().any(|x| x == "--no-warnings"));
    let dash = at("--");
    assert_eq!(a[at("--proxy") + 1], "socks5://[::1]:1080");
    assert_eq!(a[at("--socket-timeout") + 1], "10");
    assert_eq!(a[at("--retries") + 1], "3");
    assert_eq!(a[at("--fragment-retries") + 1], "3");
    for f in [
        "--proxy",
        "-4",
        "--socket-timeout",
        "--retries",
        "--cookies",
    ] {
        assert!(at(f) < dash, "{f} before --");
    }
    assert_eq!(&a[dash..], ["--", TEST_URL]);
    assert_eq!(a.iter().filter(|x| *x == "--").count(), 1);
}

#[test]
fn test_argv_uses_the_tools_of_a_download() {
    let tools = Tools {
        js_runtime: Some(crate::model::JsRuntimeInfo {
            name: crate::model::JsRuntimeName::Node,
            path: "/bin/node".into(),
            version: None,
            managed: true,
        }),
        ..Tools::default()
    };
    let a = test_argv(&tools, &NetworkSettings::default(), &[], TEST_URL);
    let runtime = ["--no-js-runtimes", "--js-runtimes", "node:/bin/node"];
    assert!(a.windows(3).any(|w| w == runtime), "{a:?}");
}

#[test]
fn signed_in_reads_names_only() {
    let signed = "# Netscape HTTP Cookie File\n\
#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t0\tLOGIN_INFO\tx\n\
.youtube.com\tTRUE\t/\tTRUE\t0\tPREF\ty\n";
    assert_eq!(signed_in(signed), vec!["youtube.com".to_string()]);
    let sub = "www.youtube.com\tFALSE\t/\tTRUE\t0\t__Secure-3PAPISID\tz\n";
    assert_eq!(signed_in(sub), vec!["youtube.com".to_string()]);
    // signed out: only preferences; a look-alike domain doesn't count; values don't matter
    for t in [
        ".youtube.com\tTRUE\t/\tTRUE\t0\tPREF\tLOGIN_INFO\n",
        ".notyoutube.com\tTRUE\t/\tTRUE\t0\tLOGIN_INFO\tx\n",
        "# .youtube.com\tTRUE\t/\tTRUE\t0\tLOGIN_INFO\tx\n",
        "",
    ] {
        assert!(signed_in(t).is_empty(), "{t:?}");
    }
}

#[test]
fn parse_valid() {
    let (n, d) = parse_netscape(VALID).unwrap();
    assert_eq!(n, 3);
    assert_eq!(d, vec!["example.com", "sub.test.org"]);
}

#[test]
fn parse_crlf_bom_no_header() {
    let t = "\u{feff}.a.com\tTRUE\t/\tFALSE\t1\tn\tv\r\n";
    assert_eq!(parse_netscape(t).unwrap(), (1, vec!["a.com".to_string()]));
}

#[test]
fn parse_rejects() {
    for (t, needle) in [
        ("", "no cookies"),
        ("# only comments\n", "no cookies"),
        ("[{\"domain\":\".a.com\"}]", "JSON"),
        (".a.com TRUE / FALSE 1 n v\n", "7 tab-separated"),
        (".a.com\tTRUE\t/\tFALSE\t1\tn\n", "found 6"),
        (".a.com\tYES\t/\tFALSE\t1\tn\tv\n", "TRUE or FALSE"),
        (".a.com\tTRUE\t/\tFALSE\tsoon\tn\tv\n", "expiry"),
        ("\tTRUE\t/\tFALSE\t1\tn\tv\n", "empty domain"),
    ] {
        let e = parse_netscape(t).unwrap_err().to_string();
        assert!(e.contains(needle), "{t:?}: {e}");
    }
}

#[test]
fn normalize_adds_header_once() {
    let n = normalize_for_ytdlp(".a.com\tTRUE\t/\tFALSE\t1\tn\tv\r\n");
    assert_eq!(n, format!("{HEADER}\n.a.com\tTRUE\t/\tFALSE\t1\tn\tv\n"));
    let n2 = normalize_for_ytdlp("# HTTP Cookie File\n.a.com\tTRUE\t/\tFALSE\t1\tn\tv\n");
    assert!(n2.starts_with("# HTTP Cookie File\n.a.com"));
}

#[test]
fn sweep_removes_only_left_over_copies() {
    let tmp = tempfile::tempdir().unwrap();
    let job = tmp.path().join("job1");
    std::fs::create_dir_all(&job).unwrap();
    let copy = ephemeral_copy(
        &{
            let src = tmp.path().join("src.txt");
            std::fs::write(&src, "x").unwrap();
            src
        },
        &job,
    )
    .unwrap();
    let copy = copy.path().unwrap();
    let keep = [
        tmp.path().join("src.txt"),
        job.join("video.mp4.part"),
        job.join("cookies-notahexid.txt"),
        job.join("cookies.txt"),
    ];
    for k in &keep[1..] {
        std::fs::write(k, "x").unwrap();
    }
    assert_eq!(sweep_stale_copies(tmp.path()), 1);
    assert!(!copy.exists());
    for k in &keep {
        assert!(k.exists(), "{}", k.display());
    }
    assert_eq!(sweep_stale_copies(&tmp.path().join("missing")), 0);
}

#[test]
fn ephemeral_copy_is_private_and_independent() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("cookies.txt");
    std::fs::write(&src, VALID).unwrap();
    let tmp = dir.path().join("job");
    let copies = [(); 2].map(|()| ephemeral_copy(&src, &tmp).unwrap());
    let [a, b] = copies.each_ref().map(|copy| copy.path().unwrap());
    assert_ne!(a, b);
    assert_eq!(a.parent().unwrap(), tmp);
    assert_eq!(std::fs::read_to_string(a).unwrap(), VALID);
    std::fs::write(a, "clobbered").unwrap();
    assert_eq!(std::fs::read_to_string(&src).unwrap(), VALID);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(b).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    assert!(ephemeral_copy(&dir.path().join("missing"), &tmp).is_err());
}

/// It is the session in plain text: a full disk must not leave half of it.
#[test]
fn a_half_written_copy_is_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("cookies.txt");
    std::fs::write(&src, VALID).unwrap();
    let tmp = dir.path().join("job");
    let mut half = None;
    let copy = copy_with(&src, &tmp, |path, bytes| {
        write_private_new(path, &bytes[..bytes.len() / 2])?;
        half = Some(path.to_path_buf());
        Err(CommandError::unknown("the disk is full"))
    });
    assert!(copy.is_err());
    let half = half.expect("it began to write");
    assert_eq!(half.parent(), Some(tmp.as_path()));
    assert!(!half.exists());
}

#[test]
fn ephemeral_args_rewrites_only_cookies() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("cookies.txt");
    std::fs::write(&src, VALID).unwrap();
    let tmp = dir.path().join("tmp");
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();

    let plain = s(&["--cookies-from-browser", "brave", "--netrc-cmd", "x"]);
    let (out, jar) = ephemeral_args(&plain, &tmp).unwrap();
    assert_eq!(out, plain);
    assert!(jar.path().is_none());
    assert!(!tmp.exists());

    let src_s = src.to_string_lossy().into_owned();
    let args = s(&["--cookies", &src_s, "--netrc-cmd", "x"]);
    let (out, jar) = ephemeral_args(&args, &tmp).unwrap();
    let copy = jar.path().unwrap().to_path_buf();
    assert_eq!(out[0], "--cookies");
    assert_eq!(out[1], copy.to_string_lossy());
    assert_eq!(&out[2..], &args[2..]);
    assert!(copy.starts_with(&tmp));
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), VALID);
    drop(jar);
    assert!(!copy.exists());
    assert!(src.exists());

    // A trailing `--cookies` without a value is left alone.
    let dangling = s(&["--cookies"]);
    assert_eq!(ephemeral_args(&dangling, &tmp).unwrap().0, dangling);
}

#[test]
fn auth_temp_files_are_swept_unless_a_host_writes() {
    let dir = tempfile::tempdir().unwrap();
    let p = AppPaths {
        bin_dir: dir.path().join("bin"),
        data_dir: dir.path().join("data"),
        config_dir: dir.path().join("config"),
    };
    assert_eq!(sweep_auth_temps(&p), 0, "no auth dir yet");
    let auth = p.auth_dir();
    std::fs::create_dir_all(&auth).unwrap();
    let id = uuid::Uuid::new_v4().simple().to_string();
    let stale = [
        auth.join(format!(".cookies.txt.{id}.tmp")),
        auth.join(format!(".cookies.meta.json.{id}.tmp")),
    ];
    let keep = [
        auth.join("cookies.txt"),
        auth.join("accounts.json"),
        auth.join(".cookies.txt.nothex.tmp"),
        auth.join(format!("cookies.txt.{id}.tmp")),
    ];
    for f in stale.iter().chain(&keep) {
        std::fs::write(f, "x").unwrap();
    }
    // A native host in the middle of a write holds the lock: nothing is touched.
    let held = lock_jar(&p, false).unwrap();
    assert!(lock_jar(&p, true).unwrap().is_none());
    assert_eq!(sweep_auth_temps(&p), 0);
    drop(held);
    // On Unix the lock can outlive the drop for a moment: a process that another test starts
    // right then has a copy of the descriptor until it runs its program.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut swept = sweep_auth_temps(&p);
    while swept == 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
        swept = sweep_auth_temps(&p);
    }
    assert_eq!(swept, 2);
    assert!(stale.iter().all(|f| !f.exists()));
    assert!(keep.iter().all(|f| f.exists()));
}

#[test]
fn concurrent_syncs_keep_jar_and_meta_together() {
    let dir = tempfile::tempdir().unwrap();
    let p = std::sync::Arc::new(AppPaths {
        bin_dir: dir.path().join("bin"),
        data_dir: dir.path().join("data"),
        config_dir: dir.path().join("config"),
    });
    let jar = |browser: &str, n: usize| {
        (0..n)
            .map(|i| format!(".{browser}.com\tTRUE\t/\tTRUE\t0\tc{i}\tv\n"))
            .collect::<String>()
    };
    let threads: Vec<_> = [("brave", 3usize), ("edge", 5usize)]
        .into_iter()
        .map(|(browser, n)| {
            let p = p.clone();
            let text = jar(browser, n);
            std::thread::spawn(move || {
                for _ in 0..20 {
                    store_from_extension(&p, &text, &format!("extension:{browser}"), None, false)
                        .unwrap();
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    let info = info(&p).unwrap();
    let expected = match info.origin.as_str() {
        "extension:brave" => 3,
        "extension:edge" => 5,
        other => panic!("{other}"),
    };
    assert_eq!(info.cookie_count, expected, "meta matches the jar");
    let leftovers: Vec<_> = std::fs::read_dir(p.auth_dir())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn clear_waits_for_a_sync_in_progress() {
    let dir = tempfile::tempdir().unwrap();
    let p = AppPaths {
        bin_dir: dir.path().join("bin"),
        data_dir: dir.path().join("data"),
        config_dir: dir.path().join("config"),
    };
    clear(&p).unwrap(); // nothing stored yet
    let jar = ".example.com\tTRUE\t/\tTRUE\t0\tc\tv\n";
    store_from_extension(&p, jar, "extension:brave", None, false).unwrap();
    let sync = lock_jar(&p, false).unwrap().unwrap();
    std::thread::scope(|s| {
        let clearing = s.spawn(|| clear(&p));
        std::thread::sleep(Duration::from_millis(200));
        assert!(!clearing.is_finished(), "it did not wait");
        assert!(p.cookies_file().exists() && meta_file(&p).exists());
        drop(sync);
        clearing.join().unwrap().unwrap();
    });
    assert!(!p.cookies_file().exists() && !meta_file(&p).exists());
}

/// Windows refuses to delete a file another process has open.
#[cfg(windows)]
#[test]
fn dropping_a_copy_in_use_retries_without_blocking() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("copy.txt");
    std::fs::write(&copy, "x").unwrap();
    let in_use = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&copy)
        .unwrap();
    let start = std::time::Instant::now();
    drop(EphemeralJar(Some(copy.clone())));
    assert!(start.elapsed() < Duration::from_millis(40), "it slept");
    assert!(copy.exists());
    drop(in_use);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while copy.exists() {
        assert!(std::time::Instant::now() < deadline, "never deleted");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn periodic_sweep_spares_fresh_copies() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src.txt");
    std::fs::write(&src, "x").unwrap();
    let none = HashSet::new();
    let fresh = ephemeral_copy(&src, tmp.path()).unwrap();
    let running = uuid::Uuid::from_u128(1);
    let in_job = ephemeral_copy(&src, &tmp.path().join(running.to_string())).unwrap();
    let in_done_job = ephemeral_copy(&src, &tmp.path().join("other")).unwrap();
    let [fresh, in_job, in_done_job] =
        [&fresh, &in_job, &in_done_job].map(|copy| copy.path().unwrap());
    let tiny = Duration::from_nanos(1);
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(
        sweep_stale_copies_while_running(tmp.path(), STALE_COPY_AGE, &none),
        0
    );
    assert!(fresh.exists());
    let skip = HashSet::from([running]);
    assert_eq!(sweep_stale_copies_while_running(tmp.path(), tiny, &skip), 2);
    assert!(!fresh.exists() && !in_done_job.exists());
    assert!(in_job.exists(), "a running job keeps its copy");
}

#[test]
fn store_writes_jar_and_meta() {
    let dir = tempfile::tempdir().unwrap();
    let p = AppPaths {
        bin_dir: dir.path().join("bin"),
        data_dir: dir.path().join("data"),
        config_dir: dir.path().join("config"),
    };
    let comment_only = "# only a comment\n";
    assert!(
        store_from_extension(&p, comment_only, "extension:brave", Some("1.4.3"), false).is_err()
    );
    assert!(!p.cookies_file().exists());
    assert_eq!(extension_version(&p), None);
    let info = store_from_extension(&p, VALID, "extension:brave", None, false).unwrap();
    assert_eq!(info.origin, "extension:brave");
    assert_eq!(info.cookie_count, 3);
    assert_eq!(
        extension_version(&p),
        None,
        "an invalid version is not stored"
    );
    let meta = std::fs::read_to_string(meta_file(&p)).unwrap();
    assert!(!meta.contains("extensionVersion"), "{meta}");

    let edge = store_from_extension(&p, VALID, "extension:edge", Some("1.4.1"), false).unwrap();
    assert_eq!(edge.origin, "extension:edge");
    assert_eq!(extension_version(&p).as_deref(), Some("1.4.1"));
    let meta = std::fs::read_to_string(meta_file(&p)).unwrap();
    assert!(meta.contains(r#""extensionVersion":"1.4.1""#), "{meta}");
    // The folder build: no store mark in the meta.
    assert!(!meta.contains("fromStore"), "{meta}");
    assert!(!extension_from_store(&p));

    store_from_extension(&p, VALID, "extension:chrome", Some("1.4.1"), true).unwrap();
    assert!(extension_from_store(&p));
    let meta = std::fs::read_to_string(meta_file(&p)).unwrap();
    assert!(meta.contains(r#""fromStore":true"#), "{meta}");
    // A meta written before ymd recorded it reads as the folder build.
    std::fs::write(
        meta_file(&p),
        r#"{"createdAt":"2026-10-01T00:00:00Z","origin":"extension:brave"}"#,
    )
    .unwrap();
    assert!(!extension_from_store(&p));

    clear(&p).unwrap();
    assert_eq!(extension_version(&p), None);
}

#[test]
fn classify_patterns() {
    let c = |s: &str| classify(s).code;
    assert_eq!(
            c("Extracting cookies from brave\nERROR: Could not copy Chrome cookie database. See  https://github.com/yt-dlp/yt-dlp/issues/7271  for more info"),
            ErrorCode::CookiesLocked
        );
    assert_eq!(
            c("ERROR: Failed to decrypt with DPAPI. See  https://github.com/yt-dlp/yt-dlp/issues/10927  for more info"),
            ErrorCode::CookiesDecrypt
        );
    assert_eq!(
        c("WARNING: cannot decrypt v10 cookies: no key found"),
        ErrorCode::CookiesDecrypt
    );
    assert_eq!(
        c("ERROR: [youtube] x: Sign in to confirm you’re not a bot. Use --cookies-from-browser"),
        ErrorCode::BotCheck
    );
    assert_eq!(
        c("ERROR: [youtube] x: Sign in to confirm your age."),
        ErrorCode::AgeRestricted
    );
    assert_eq!(
        c("ERROR: [youtube] x: Private video. Sign in"),
        ErrorCode::Private
    );
    assert_eq!(
        c("ERROR: [vimeo] x: This video requires login. Use --username"),
        ErrorCode::LoginRequired
    );
    assert_eq!(
            c("ERROR: [generic] Unable to download webpage: <urlopen error [Errno 11001] getaddrinfo failed>"),
            ErrorCode::Network
        );
    assert_eq!(
        c("WARNING: [youtube] x: Unable to download webpage: HTTP Error 429: Too Many Requests\nERROR: [youtube] x: No player URL available"),
        ErrorCode::RateLimited
    );
    assert_eq!(
        c("ERROR: could not find brave cookies database"),
        ErrorCode::Unknown
    );
    assert_eq!(classify("a\nERROR: first\nlater\n").detail, "ERROR: first");
    assert_eq!(classify("a\nb\n").detail, "b");
    let denied = r"ERROR: [Errno 13] Permission denied: 'C:\\Users\\ana\\AppData\\Local\\Cookies'";
    let shown = r"ERROR: [Errno 13] Permission denied: '~\\AppData\\Local\\Cookies'";
    assert_eq!(classify(denied).detail, shown);
}

#[test]
fn refusal_needs_more_than_a_passing_warning() {
    let limited =
        "WARNING: [youtube] x: Unable to download webpage: HTTP Error 429: Too Many Requests";
    // One client was turned away, but the video can be played.
    assert!(refusal("").is_none());
    assert!(refusal(limited).is_none());
    let e = refusal(&format!(
        "{limited}\nWARNING: No video formats found!\nWARNING: Requested format is not available\n"
    ))
    .unwrap();
    assert_eq!(e.code, ErrorCode::RateLimited);
    assert_eq!(e.detail, limited);
    // Nothing says the session is at fault.
    assert!(refusal("WARNING: No video formats found!").is_none());
}
