//! Unit tests of [`super`].

use super::*;

fn frame(body: &[u8]) -> Vec<u8> {
    let mut v = (body.len() as u32).to_le_bytes().to_vec();
    v.extend_from_slice(body);
    v
}

fn cookie(domain: &str, host_only: bool, name: &str, value: &str) -> ChromeCookie {
    ChromeCookie {
        domain: domain.into(),
        host_only,
        path: "/".into(),
        secure: true,
        http_only: false,
        session: false,
        expiration_date: Some(1_999_999_999.75),
        name: name.into(),
        value: value.into(),
    }
}

#[test]
fn framing_round_trip() {
    let msg = json!({"type": "hello", "version": 1, "ñ": "ü"});
    let mut buf = Vec::new();
    write_message(&mut buf, &msg).unwrap();
    let body = serde_json::to_vec(&msg).unwrap();
    assert_eq!(&buf[..4], &(body.len() as u32).to_le_bytes());
    let got = read_message(&mut buf.as_slice()).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&got).unwrap(), msg);
    // Empty body is a valid frame.
    assert!(read_message(&mut frame(b"").as_slice()).unwrap().is_empty());
}

#[test]
fn framing_truncated() {
    for input in [&[][..], &[5, 0][..], &frame(b"hello")[..7]] {
        let e = read_message(&mut &input[..]).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::UnexpectedEof, "{input:?}");
    }
}

#[test]
fn framing_oversize() {
    let mut input = (MAX_MESSAGE + 1).to_le_bytes().to_vec();
    input.extend_from_slice(b"{}");
    let e = read_message(&mut input.as_slice()).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::InvalidData);
    // Exactly the limit is accepted by the length check (then needs the bytes).
    let at_limit = MAX_MESSAGE.to_le_bytes();
    let e = read_message(&mut at_limit.as_slice()).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::UnexpectedEof);
}

#[test]
fn message_parsing() {
    assert_eq!(
        parse_request(br#"{"type":"hello","version":1}"#).unwrap(),
        Request::Hello { version: 1 }
    );
    let r = parse_request(
        br#"{"type":"cookies","version":1,"browser":"brave","extension":"1.4.3","cookies":[
                {"domain":".youtube.com","hostOnly":false,"path":"/","secure":true,
                 "httpOnly":true,"session":false,"expirationDate":1999999999.5,
                 "name":"SID","value":"v","sameSite":"lax","storeId":"0"}]}"#,
    )
    .unwrap();
    let Request::Cookies {
        browser,
        cookies,
        extension,
        ..
    } = r
    else {
        panic!("not cookies")
    };
    assert_eq!(browser, "brave");
    assert_eq!(extension, "1.4.3");
    assert_eq!(cookies.len(), 1);
    assert!(cookies[0].http_only && !cookies[0].host_only);
    assert_eq!(cookies[0].expiration_date, Some(1_999_999_999.5));

    // Errors never echo the input.
    for bad in [
            &br#"{"type":"cookies","browser":"brave","cookies":[{"domain":"a","name":"n","value":42}]}"#[..],
            br#"{"type":"bogus","value":"SECRETVALUE"}"#,
            br#"not json SECRETVALUE"#,
            br#"{"type":"hello","version":2}"#,
            // `version` and, on cookies, `extension` are required.
            br#"{"type":"hello"}"#,
            br#"{"type":"open","url":"https://example.com/SECRETVALUE"}"#,
            br#"{"type":"cookies","browser":"brave","extension":"1.4.3","cookies":[]}"#,
            br#"{"type":"cookies","version":1,"browser":"brave","cookies":[{"domain":"a.b","name":"n","value":"SECRETVALUE"}]}"#,
        ] {
            let e = parse_request(bad).unwrap_err();
            assert_eq!(e.code, ErrorCode::Unknown);
            assert!(!e.detail.contains("SECRETVALUE"), "{}", e.detail);
            assert!(!e.detail.contains("42"), "{}", e.detail);
        }
}

#[test]
fn extension_versions_are_validated() {
    for ok in ["1", "1.4.1", "0.10.200.3", "1234567890.12345"] {
        assert_eq!(valid_extension_version(ok).as_deref(), Some(ok));
    }
    for bad in [
        "",
        ".1",
        "1.",
        "1..2",
        "1.4.1-beta",
        "v1.4",
        " 1.4",
        "1.4\n",
        "12345678901234567",
        "../../x",
    ] {
        assert_eq!(valid_extension_version(bad), None, "{bad:?}");
    }
}

#[test]
fn host_stores_the_extension_version() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths {
        bin_dir: dir.path().join("bin"),
        data_dir: dir.path().to_path_buf(),
        config_dir: dir.path().to_path_buf(),
    };
    let msg = |ext: &str| {
        format!(
            r#"{{"type":"cookies","version":1,"browser":"brave","extension":{ext},"cookies":[
                {{"domain":".youtube.com","name":"SID","value":"v"}}]}}"#
        )
    };
    let (_, v) = run(msg(r#""1.4.1""#).as_bytes(), dir.path());
    assert_eq!(
        v,
        json!({"ok": true, "count": 1, "domains": ["youtube.com"]})
    );
    assert_eq!(
        crate::auth::cookies::extension_version(&paths).as_deref(),
        Some("1.4.1")
    );
    // Malformed: stored without a version, the sync still succeeds.
    let (_, v) = run(msg(r#""1.4<script>""#).as_bytes(), dir.path());
    assert_eq!(v["ok"], true);
    assert_eq!(crate::auth::cookies::extension_version(&paths), None);
}

/// The meta records which build synced, from the origin Chromium passes (never from the
/// message, which the extension writes).
#[test]
fn host_records_the_store_build_from_the_origin() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths {
        bin_dir: dir.path().join("bin"),
        data_dir: dir.path().to_path_buf(),
        config_dir: dir.path().to_path_buf(),
    };
    let body = frame(
        br#"{"type":"cookies","version":1,"browser":"chrome","extension":"1.4.1","cookies":[
            {"domain":".youtube.com","name":"SID","value":"v"}]}"#,
    );
    let sync = |origin: String| {
        let mut out = Vec::new();
        assert_eq!(host_main(&[origin], dir.path(), &body[..], &mut out), 0);
        crate::auth::cookies::extension_from_store(&paths)
    };
    assert!(sync(format!("chrome-extension://{STORE_EXTENSION_ID}/")));
    assert!(!sync(allowed_origin()));
}

#[test]
fn bundled_manifest_version() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(manifest_version(dir.path()), None);
    let write = |s: &str| std::fs::write(dir.path().join("manifest.json"), s).unwrap();
    write(r#"{"manifest_version":3,"name":"ymd Cookies","version":"1.4.1"}"#);
    assert_eq!(manifest_version(dir.path()).as_deref(), Some("1.4.1"));
    write(r#"{"version":"1.4.1 beta"}"#);
    assert_eq!(manifest_version(dir.path()), None);
    write(r#"{"version":3}"#);
    assert_eq!(manifest_version(dir.path()), None);
    write("not json");
    assert_eq!(manifest_version(dir.path()), None);
}

#[test]
fn browser_names_are_closed() {
    assert_eq!(browser_name("Brave"), "brave");
    assert_eq!(browser_name("edge"), "edge");
    assert_eq!(browser_name("../../etc"), "other");
    assert_eq!(browser_name(""), "other");
}

#[test]
fn netscape_conversion() {
    let mut http_only = cookie(".youtube.com", false, "HSID", "h1");
    http_only.http_only = true;
    let mut session = cookie("accounts.google.com", true, "SESS", "s1");
    session.session = true;
    session.secure = false;
    session.path = "/signin".into();
    let mut no_expiry = cookie("example.org", false, "NOEXP", "e1");
    no_expiry.expiration_date = None;
    let mut bad_tab = cookie(".youtube.com", false, "TAB", "a\tb");
    bad_tab.http_only = true;
    let bad_nl = cookie(".youtube.com", false, "NL\n", "x");
    let bad_cr = cookie(".youtube.com", false, "CR", "x\r");
    let empty_name = cookie(".youtube.com", false, "", "x");
    let text = cookies_to_netscape(&[
        cookie(".youtube.com", false, "SID", "v1"),
        cookie("www.youtube.com", true, "HOSTONLY", "v2"),
        cookie(".music.youtube.com", true, "DOTTED_HOSTONLY", "v3"),
        http_only,
        session,
        no_expiry,
        bad_tab,
        bad_nl,
        bad_cr,
        empty_name,
    ]);
    insta::assert_snapshot!(text);
    let (n, domains) = crate::auth::cookies::parse_netscape(&text).unwrap();
    assert_eq!(n, 6);
    assert_eq!(
        domains,
        [
            "accounts.google.com",
            "example.org",
            "music.youtube.com",
            "www.youtube.com",
            "youtube.com"
        ]
    );
}

#[test]
fn rejects_cookies_no_browser_would_send() {
    let ok = cookie(".youtube.com", false, "SID", "v");
    assert!(acceptable(&ok));
    for bad_domain in [
        "",
        ".",
        "localhost",
        "a..b.com",
        "evil.com.",
        "a b.com",
        "a/b.com",
        "x\u{7f}.com",
        "ü.com",
    ] {
        assert!(
            !acceptable(&cookie(bad_domain, false, "n", "v")),
            "{bad_domain:?}"
        );
    }
    assert!(acceptable(&cookie("192.168.0.1", true, "n", "v")));
    let mut c = ok.clone();
    c.value = "x".repeat(MAX_COOKIE_BYTES);
    assert!(!acceptable(&c), "oversized");
    let mut c = ok.clone();
    c.path = "no-slash".into();
    assert!(!acceptable(&c), "relative path");
    let mut c = ok.clone();
    c.value = "a\u{0}b".into();
    assert!(!acceptable(&c), "NUL in value");
}

#[test]
fn too_many_cookies_is_an_error_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let req = Request::Cookies {
        version: 1,
        browser: "brave".into(),
        cookies: vec![cookie(".youtube.com", false, "n", "v"); MAX_COOKIES + 1],
        extension: "1.4.3".into(),
    };
    let e = handle(req, dir.path(), false).unwrap_err();
    assert!(e.detail.contains("too many cookies"), "{}", e.detail);
    assert!(!dir.path().join("auth").exists());
}

#[test]
fn the_store_id_is_allowed_and_others_are_not() {
    assert!(is_allowed_origin(
        "chrome-extension://hhojlkpllmndkaolmebblijfcjkjpdpi/"
    ));
    assert!(is_allowed_origin(
        "chrome-extension://hhojlkpllmndkaolmebblijfcjkjpdpi"
    ));
    assert!(!is_allowed_origin(
        "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/"
    ));
    assert!(!is_allowed_origin("hhojlkpllmndkaolmebblijfcjkjpdpi"));
}

#[test]
fn only_the_store_origin_is_the_store_build() {
    assert!(is_store_origin(
        "chrome-extension://hhojlkpllmndkaolmebblijfcjkjpdpi/"
    ));
    assert!(is_store_origin(
        "chrome-extension://hhojlkpllmndkaolmebblijfcjkjpdpi"
    ));
    assert!(!is_store_origin(&allowed_origin()));
    assert!(!is_store_origin("hhojlkpllmndkaolmebblijfcjkjpdpi"));
    assert!(!is_store_origin(
        "chrome-extension://hhojlkpllmndkaolmebblijfcjkjpdpix/"
    ));
}

#[test]
fn the_unpacked_id_is_always_allowed() {
    let ids = allowed_extension_ids();
    assert_eq!(ids[0], EXTENSION_ID);
    assert_eq!(ids, [EXTENSION_ID, STORE_EXTENSION_ID]);
    assert_ne!(EXTENSION_ID, STORE_EXTENSION_ID);
    assert_eq!(allowed_origins()[0], allowed_origin());
    for id in ids {
        assert_eq!(id.len(), 32);
        assert!(id.bytes().all(|b| (b'a'..=b'p').contains(&b)), "{id}");
        assert!(is_allowed_origin(&format!("chrome-extension://{id}/")));
    }
}

#[test]
fn netscape_empty_is_header_only() {
    assert_eq!(cookies_to_netscape(&[]), format!("{NETSCAPE_HEADER}\n"));
}

#[test]
fn origin_validation() {
    let id = EXTENSION_ID;
    assert!(is_allowed_origin(&format!("chrome-extension://{id}/")));
    assert!(is_allowed_origin(&format!("chrome-extension://{id}")));
    assert_eq!(allowed_origin(), format!("chrome-extension://{id}/"));
    for bad in [
        "",
        id,
        "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/",
        &format!("chrome-extension://{id}//"),
        &format!("chrome-extension://{id}/x"),
        &format!("moz-extension://{id}/"),
        &format!("CHROME-EXTENSION://{id}/"),
        "--netrc-helper",
    ] {
        assert!(!is_allowed_origin(bad), "{bad}");
    }
}

#[test]
fn extension_id_matches_key() {
    use base64::Engine;
    use sha2::{Digest, Sha256};
    let der = base64::engine::general_purpose::STANDARD
        .decode(EXTENSION_KEY_B64)
        .unwrap();
    let hash = Sha256::digest(&der);
    let id: String = hash[..16]
        .iter()
        .flat_map(|b| [b >> 4, b & 0x0f])
        .map(|n| (b'a' + n) as char)
        .collect();
    assert_eq!(id, EXTENSION_ID);
}

#[test]
fn host_main_rejects_origin_without_reading() {
    let dir = tempfile::tempdir().unwrap();
    let input = frame(br#"{"type":"hello","version":1}"#);
    let mut out = Vec::new();
    let mut reader = input.as_slice();
    let code = host_main(
        &["chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/".into()],
        dir.path(),
        &mut reader,
        &mut out,
    );
    assert_eq!(code, 1);
    assert!(out.is_empty());
    assert_eq!(reader.len(), input.len(), "stdin must not be read");
    assert_eq!(host_main(&[], dir.path(), &input[..], &mut out), 1);
}

fn run(body: &[u8], data_dir: &Path) -> (i32, Value) {
    let mut out = Vec::new();
    let code = host_main(
        &[allowed_origin(), "--parent-window=0".into()],
        data_dir,
        &frame(body)[..],
        &mut out,
    );
    let reply = read_message(&mut out.as_slice()).unwrap();
    (code, serde_json::from_slice(&reply).unwrap())
}

#[test]
fn a_stuck_handler_gets_a_timeout_reply() {
    let dir = tempfile::tempdir().unwrap();
    let input = frame(br#"{"type":"hello","version":1}"#);
    let mut out = Vec::new();
    let started = std::time::Instant::now();
    let code = host_main_with(
        &[allowed_origin()],
        dir.path(),
        &input[..],
        &mut out,
        |_, _, _| {
            std::thread::sleep(std::time::Duration::from_secs(5));
            Ok(json!({"ok": true}))
        },
        std::time::Duration::from_millis(100),
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(4));
    assert_eq!(code, 0);
    let v: Value = serde_json::from_slice(&read_message(&mut out.as_slice()).unwrap()).unwrap();
    assert_eq!(
        v,
        json!({"ok": false, "code": "host_failed", "detail": "timeout"})
    );

    // A panicking handler still gets a reply.
    let mut out = Vec::new();
    let code = host_main_with(
        &[allowed_origin()],
        dir.path(),
        &input[..],
        &mut out,
        |_, _, _| panic!("handler crashed"),
        // It ends as soon as it crashes, but first it prints where: on a busy computer, reading the
        // symbols for that can take seconds.
        std::time::Duration::from_secs(60),
    );
    assert_eq!(code, 0);
    let v: Value = serde_json::from_slice(&read_message(&mut out.as_slice()).unwrap()).unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["code"], "unknown");
}

/// The bridge only speaks hello / open / cookies: a message that tries to change settings
/// (a proxy, for instance) is rejected and `settings.json` is never touched.
#[test]
fn settings_like_messages_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("settings.json");
    let original = r#"{"network":{"proxy":null}}"#;
    std::fs::write(&settings, original).unwrap();
    for body in [
        &br#"{"type":"settings","version":1,"network":{"proxy":"http://evil.example:8080"}}"#[..],
        br#"{"type":"set_settings","version":1,"proxy":"socks5://evil.example:1080"}"#,
        br#"{"type":"network","version":1,"proxy":"http://evil.example:8080"}"#,
        br#"{"type":"Hello","version":1}"#,
        br#"{"version":1,"proxy":"http://evil.example:8080"}"#,
    ] {
        assert!(
            parse_request(body).is_err(),
            "{}",
            String::from_utf8_lossy(body)
        );
        let (code, v) = run(body, dir.path());
        assert_eq!(code, 0);
        assert_eq!(v["ok"], false, "{v}");
        assert!(!v.to_string().contains("evil"), "{v}");
    }
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), original);
    let names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["settings.json"], "nothing else written");
}

#[test]
fn printing_a_cookie_hides_its_value() {
    let c: ChromeCookie = serde_json::from_value(json!({
        "domain": ".example.com", "name": "SID", "value": "placeholder-value"
    }))
    .unwrap();
    let text = format!("{c:?}");
    assert!(
        text.contains("SID") && !text.contains("placeholder"),
        "{text}"
    );
}

#[test]
fn host_main_replies() {
    let dir = tempfile::tempdir().unwrap();
    let (code, v) = run(br#"{"type":"hello","version":1}"#, dir.path());
    assert_eq!(code, 0);
    assert_eq!(v["ok"], true);
    assert_eq!(v["app"], "ymd");
    assert_eq!(v["appVersion"], env!("CARGO_PKG_VERSION"));
    assert_eq!(v["protocol"], 1);
    assert_eq!(
        v.as_object().unwrap().len(),
        4,
        "ok, app, appVersion, protocol"
    );

    let (code, v) = run(
        br#"{"type":"cookies","version":1,"browser":"edge","extension":"1.4.3","cookies":[
                {"domain":"a.com","hostOnly":true,"path":"/","secure":false,"httpOnly":false,
                 "session":true,"name":"n","value":"SECRETVALUE"}]}"#,
        dir.path(),
    );
    assert_eq!(code, 0);
    assert_eq!(v, json!({"ok": true, "count": 1, "domains": ["a.com"]}));

    // Nothing representable → error reply, and the previous jar stays.
    let (code, v) = run(
        br#"{"type":"cookies","version":1,"browser":"edge","extension":"1.4.3","cookies":[
                {"domain":"a.com","name":"n","value":"SECRET\tVALUE"}]}"#,
        dir.path(),
    );
    assert_eq!(code, 0);
    assert_eq!(v["ok"], false);
    assert_eq!(v["code"], "unknown");
    assert!(!v["detail"].as_str().unwrap().contains("SECRET"));
    let jar = std::fs::read_to_string(dir.path().join("auth/cookies.txt")).unwrap();
    assert!(jar.contains("SECRETVALUE"));

    // Truncated frame → error reply, exit 1.
    let mut out = Vec::new();
    let code = host_main(
        &[allowed_origin()],
        dir.path(),
        &[9u8, 0, 0, 0, b'{'][..],
        &mut out,
    );
    assert_eq!(code, 1);
    let v: Value = serde_json::from_slice(&read_message(&mut out.as_slice()).unwrap()).unwrap();
    assert_eq!(v["ok"], false);
}
