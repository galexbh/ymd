//! The real `ymd` binary as a native-messaging host
//! (contract: `website/src/content/docs/desarrollo/puente-de-cookies.md`).
//! `YMD_DATA_DIR` points the host at a temp dir instead of the user's app data.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use ymd_lib::auth::native_host::EXTENSION_ID;

const YMD: &str = env!("CARGO_BIN_EXE_ymd");

fn frame(v: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(v).unwrap();
    let mut out = (body.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(&body);
    out
}

/// Run the host with `origin`, feed `input`, return (exit code, raw stdout).
fn run(origin: &str, data_dir: &Path, input: &[u8]) -> (i32, Vec<u8>) {
    run_env(origin, data_dir, input, &[])
}

fn run_env(origin: &str, data_dir: &Path, input: &[u8], env: &[(&str, &str)]) -> (i32, Vec<u8>) {
    let mut child = Command::new(YMD)
        .arg(origin)
        .arg("--parent-window=0")
        .env("YMD_DATA_DIR", data_dir)
        .env_remove("YMD_JAR_KEY")
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // The host may exit without reading (wrong origin): ignore a broken pipe.
    let _ = child.stdin.take().unwrap().write_all(input);
    let mut out = Vec::new();
    child.stdout.take().unwrap().read_to_end(&mut out).unwrap();
    let status = child.wait().unwrap();
    (status.code().unwrap_or(-1), out)
}

fn reply(out: &[u8]) -> Value {
    assert!(out.len() >= 4, "no reply: {out:?}");
    let len = u32::from_le_bytes(out[..4].try_into().unwrap()) as usize;
    assert_eq!(out.len(), 4 + len, "exactly one message");
    serde_json::from_slice(&out[4..]).unwrap()
}

fn origin() -> String {
    format!("chrome-extension://{EXTENSION_ID}/")
}

#[test]
fn hello() {
    let dir = tempfile::tempdir().unwrap();
    let (code, out) = run(
        &origin(),
        dir.path(),
        &frame(&json!({"type": "hello", "version": 1})),
    );
    assert_eq!(code, 0);
    assert_eq!(
        reply(&out),
        json!({"ok": true, "app": "ymd", "appVersion": env!("CARGO_PKG_VERSION"), "protocol": 1})
    );
    // Without a trailing slash too.
    let (code, out) = run(
        &format!("chrome-extension://{EXTENSION_ID}"),
        dir.path(),
        &frame(&json!({"type": "hello", "version": 1})),
    );
    assert_eq!(code, 0);
    assert_eq!(reply(&out)["ok"], true);
    assert!(!dir.path().join("auth").exists(), "hello writes nothing");
}

#[test]
fn cookies_are_stored() {
    let dir = tempfile::tempdir().unwrap();
    let msg = json!({
        "type": "cookies", "version": 1, "browser": "brave", "extension": "1.4.3",
        "cookies": [
            {"domain": ".youtube.com", "hostOnly": false, "path": "/", "secure": true,
             "httpOnly": true, "session": false, "expirationDate": 1999999999.9,
             "name": "SID", "value": "synthetic-sid", "sameSite": "no_restriction"},
            {"domain": "www.youtube.com", "hostOnly": true, "path": "/", "secure": true,
             "httpOnly": false, "session": true, "name": "PREF", "value": "f6=8"},
            {"domain": ".google.com", "hostOnly": false, "path": "/", "secure": false,
             "httpOnly": false, "session": false, "expirationDate": 1800000000,
             "name": "BAD", "value": "line\nbreak"}
        ]
    });
    let (code, out) = run(&origin(), dir.path(), &frame(&msg));
    assert_eq!(code, 0);
    assert_eq!(
        reply(&out),
        json!({"ok": true, "count": 2, "domains": ["www.youtube.com", "youtube.com"]})
    );

    let jar = dir.path().join("auth").join("cookies.txt");
    assert_eq!(
        std::fs::read_to_string(&jar).unwrap(),
        "# Netscape HTTP Cookie File\n\
         #HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t1999999999\tSID\tsynthetic-sid\n\
         www.youtube.com\tFALSE\t/\tTRUE\t0\tPREF\tf6=8\n"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&jar), 0o600);
        assert_eq!(mode(&dir.path().join("auth/cookies.meta.json")), 0o600);
        assert_eq!(mode(&dir.path().join("auth")), 0o700);
    }
    let meta: Value = serde_json::from_slice(
        &std::fs::read(dir.path().join("auth").join("cookies.meta.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(meta["origin"], "extension:brave");
    assert!(meta["createdAt"].as_str().is_some());
    // No temp files left behind (the jar lock file stays, empty).
    let mut names: Vec<String> = std::fs::read_dir(dir.path().join("auth"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [".cookies.lock", "cookies.meta.json", "cookies.txt"],
        "{names:?}"
    );

    // The sync is logged to the local log file: counts only, never names or values.
    let logs: Vec<std::path::PathBuf> = std::fs::read_dir(dir.path().join("logs"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(logs.len(), 1, "{logs:?}");
    let log = std::fs::read_to_string(&logs[0]).unwrap();
    let event: Value = serde_json::from_str(
        log.lines()
            .find(|l| l.contains("cookie sync finished"))
            .expect("cookie sync event"),
    )
    .unwrap();
    assert_eq!(event["fields"]["received"], 3);
    assert_eq!(event["fields"]["stored"], 2);
    assert_eq!(event["fields"]["outcome"], "ok");
    assert_eq!(event["span"]["name"], "cookie_sync");
    assert_eq!(event["span"]["browser"], "brave");
    for secret in ["synthetic-sid", "SID", "PREF", "youtube.com", "f6=8"] {
        assert!(
            !log.contains(secret),
            "{secret} in the log:
{log}"
        );
    }
}

#[test]
fn cookies_are_sealed_at_rest_when_a_key_is_available() {
    let dir = tempfile::tempdir().unwrap();
    let key = [9u8; 32];
    let msg = json!({
        "type": "cookies", "version": 1, "browser": "chrome", "extension": "1.4.3",
        "cookies": [{"domain": ".youtube.com", "hostOnly": false, "path": "/", "secure": true,
            "httpOnly": true, "session": false, "expirationDate": 1999999999,
            "name": "SID", "value": "synthetic-sealed-value"}]
    });
    let (code, out) = run_env(
        &origin(),
        dir.path(),
        &frame(&msg),
        &[("YMD_JAR_KEY", &hex::encode(key))],
    );
    assert_eq!(code, 0);
    assert_eq!(reply(&out)["count"], 1);
    let bytes = std::fs::read(dir.path().join("auth").join("cookies.txt")).unwrap();
    assert!(ymd_lib::auth::jar::is_sealed(&bytes));
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(!has(b"synthetic-sealed-value") && !has(b"SID") && !has(b"youtube"));
    let plain = ymd_lib::auth::jar::open(&key, &bytes).unwrap();
    assert_eq!(
        String::from_utf8(plain).unwrap(),
        "# Netscape HTTP Cookie File\n\
         #HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t1999999999\tSID\tsynthetic-sealed-value\n"
    );
}

/// A keychain that fails for a moment must not turn an encrypted jar into a plain one.
#[test]
fn a_sealed_jar_is_not_replaced_by_a_plain_one() {
    let dir = tempfile::tempdir().unwrap();
    let key = hex::encode([9u8; 32]);
    let msg = json!({
        "type": "cookies", "version": 1, "browser": "chrome", "extension": "1.4.3",
        "cookies": [{"domain": ".youtube.com", "hostOnly": false, "path": "/", "secure": true,
            "httpOnly": true, "session": false, "expirationDate": 1999999999,
            "name": "SID", "value": "synthetic-value"}]
    });
    let send = |env: &[(&str, &str)]| {
        let (code, out) = run_env(&origin(), dir.path(), &frame(&msg), env);
        assert_eq!(code, 0);
        reply(&out)
    };
    let jar = dir.path().join("auth").join("cookies.txt");
    assert_eq!(send(&[("YMD_JAR_KEY", &key)])["ok"], true);
    let sealed = std::fs::read(&jar).unwrap();

    let refused = send(&[]);
    assert_eq!(refused["ok"], false, "{refused}");
    assert!(refused["detail"].as_str().unwrap().contains("keychain"));
    assert_eq!(std::fs::read(&jar).unwrap(), sealed, "left as it was");

    // The key is back: the next sync works again.
    assert_eq!(send(&[("YMD_JAR_KEY", &key)])["ok"], true);
}

#[test]
fn open_hands_a_valid_link_to_ymd() {
    let dir = tempfile::tempdir().unwrap();
    let record = dir.path().join("launched.txt");
    let record_s = record.to_string_lossy().into_owned();
    let url = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
    let (code, out) = run_env(
        &origin(),
        dir.path(),
        &frame(&json!({"type": "open", "version": 1, "url": url})),
        &[("YMD_TEST_OPEN_RECORD", &record_s)],
    );
    assert_eq!(code, 0);
    assert_eq!(reply(&out), json!({"ok": true}));
    assert_eq!(
        std::fs::read_to_string(&record).unwrap(),
        format!("--open-url {url}")
    );
    assert!(!dir.path().join("auth").exists(), "open writes no cookies");
}

#[test]
fn open_refuses_a_non_web_link_and_launches_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let record = dir.path().join("launched.txt");
    let record_s = record.to_string_lossy().into_owned();
    for url in [
        "file:///C:/Windows/system32/calc.exe",
        "javascript:alert(1)",
        "https://u:p@a.com/",
    ] {
        let (code, out) = run_env(
            &origin(),
            dir.path(),
            &frame(&json!({"type": "open", "version": 1, "url": url})),
            &[("YMD_TEST_OPEN_RECORD", &record_s)],
        );
        assert_eq!(code, 0);
        let r = reply(&out);
        assert_eq!(r["ok"], false, "{url}");
        assert_eq!(r["code"], "unsupported_url");
        assert!(!record.exists(), "{url} launched something");
    }
}

#[test]
fn wrong_origin_exits_1_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let msg = json!({"type": "cookies", "version": 1, "browser": "brave", "extension": "1.4.3", "cookies": [
        {"domain": "a.com", "hostOnly": true, "name": "n", "value": "v"}]});
    for bad in [
        "chrome-extension://abcdefghijklmnopabcdefghijklmnop/".to_string(),
        format!("chrome-extension://{EXTENSION_ID}/evil"),
    ] {
        let (code, out) = run(&bad, dir.path(), &frame(&msg));
        assert_eq!(code, 1, "{bad}");
        assert!(out.is_empty(), "{bad}");
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn bad_message_gets_error_reply() {
    let dir = tempfile::tempdir().unwrap();
    let (code, out) = run(&origin(), dir.path(), &frame(&json!({"type": "nope"})));
    assert_eq!(code, 0);
    let v = reply(&out);
    assert_eq!(v["ok"], false);
    assert_eq!(v["code"], "unknown");

    // Oversize length prefix: error reply, exit 1.
    let (code, out) = run(&origin(), dir.path(), &u32::MAX.to_le_bytes());
    assert_eq!(code, 1);
    assert_eq!(reply(&out)["ok"], false);
}
