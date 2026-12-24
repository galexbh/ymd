//! Native-messaging host for the ymd Cookies extension. Contract:
//! `website/src/content/docs/desarrollo/puente-de-cookies.md`
//! (<https://galexbh.github.io/ymd/desarrollo/puente-de-cookies/>).
//!
//! The browser launches `ymd chrome-extension://<id>/ [--parent-window=N]` once per
//! `chrome.runtime.sendNativeMessage` call. [`host_main`] checks the origin, reads exactly one
//! length-prefixed JSON message from stdin, writes exactly one reply to stdout and returns the
//! exit code. It runs before Tauri starts (see `ymd_lib::maybe_run_native_host`).
//!
//! Cookie values never reach a log line or an error detail.

use crate::model::{CommandError, ErrorCode};
use crate::paths::AppPaths;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{self, Read, Write};
use std::path::Path;

/// Native host name registered with the browsers.
pub const HOST_NAME: &str = "com.ymd.cookies";
/// Extension ID, fixed by the manifest `key` ([`EXTENSION_KEY_B64`]).
pub const EXTENSION_ID: &str = "gicaphbpepkphmeciigjhdpnbcaflfgd";
/// Public key (SPKI DER, base64) from the extension manifest. The ID is derived from it.
pub const EXTENSION_KEY_B64: &str = "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAleZOXLWNeehtpLVMJ3N2+P25O02a6I+9f2iACBHuQDaqRH6x2PFX8QIRBjGk5Ab8y4kTlJq72+2/NmQ+AUJ93dRt4HZNxBIKlxz2J/pd2o+krs3Xjx8qNX318pb40jmn5Y8gb4IKrKITa26Qm3fuT0cIY0WvoK0qSLynK/wI1FznJ0nELbiDwrnvYHeuEjzUouDF/H1QzzsbtfNp22X0UdiXFTQQjb1k0LgF9rlQCS2OPAgj3JCxxEPYOp7UW+6Cn3/BsHcRPgHEZ/HIYSlJTtNUdSB7cOwzRhvTcRRMQdjEUvTx/T+0dA4n8/0CgShKSk5mPBAauwQfh+OByGarPwIDAQAB";
/// Protocol version spoken by this host.
pub const PROTOCOL: u32 = 1;
/// Largest inbound message accepted (the browser caps host → extension at 1 MiB, and
/// extension → host at 64 MiB; a cookie jar is far below this).
pub const MAX_MESSAGE: u32 = 16 * 1024 * 1024;
/// Most cookies accepted in one message: a real jar for a handful of sites holds a few hundred.
pub const MAX_COOKIES: usize = 10_000;
/// Browsers cap a cookie's name + value at 4096 bytes (RFC 6265 §6.1 minimum, Chromium's limit).
const MAX_COOKIE_BYTES: usize = 4096;
const MAX_PATH_BYTES: usize = 1024;

const NETSCAPE_HEADER: &str = "# Netscape HTTP Cookie File";
const BROWSERS: [&str; 7] = [
    "brave", "chrome", "edge", "chromium", "vivaldi", "opera", "other",
];

/// ID the Chrome Web Store assigned to the extension (its own key, so it differs from the
/// unpacked [`EXTENSION_ID`]). Both builds can talk to ymd.
pub const STORE_EXTENSION_ID: &str = "hhojlkpllmndkaolmebblijfcjkjpdpi";

/// Public Chrome Web Store page of [`STORE_EXTENSION_ID`] (mirrored by `STORE_URL` in
/// `src/screens/settings/extension.ts`).
pub const STORE_LISTING_URL: &str =
    "https://chromewebstore.google.com/detail/ymd-cookies/hhojlkpllmndkaolmebblijfcjkjpdpi";

/// Every extension ID allowed to talk to the host: the unpacked one, then the store one.
pub fn allowed_extension_ids() -> Vec<&'static str> {
    vec![EXTENSION_ID, STORE_EXTENSION_ID]
}

/// `chrome-extension://<EXTENSION_ID>/`, the unpacked extension's origin.
pub fn allowed_origin() -> String {
    format!("chrome-extension://{EXTENSION_ID}/")
}

/// The origins listed in the host manifest (`allowed_origins`).
pub fn allowed_origins() -> Vec<String> {
    allowed_extension_ids()
        .into_iter()
        .map(|id| format!("chrome-extension://{id}/"))
        .collect()
}

/// The extension ID in a `chrome-extension://<id>/` origin (trailing slash optional).
fn origin_id(arg: &str) -> Option<&str> {
    arg.strip_prefix("chrome-extension://")
        .map(|rest| rest.strip_suffix('/').unwrap_or(rest))
}

/// True when `arg` is an allowed extension's origin (with or without the trailing slash).
pub fn is_allowed_origin(arg: &str) -> bool {
    origin_id(arg).is_some_and(|id| allowed_extension_ids().contains(&id))
}

/// True when `arg` is the Chrome Web Store build's origin ([`STORE_EXTENSION_ID`]).
pub fn is_store_origin(arg: &str) -> bool {
    origin_id(arg) == Some(STORE_EXTENSION_ID)
}

// ───────────────────────────── framing ─────────────────────────────

/// Read one message: little-endian u32 length, then that many bytes.
///
/// Errors: `UnexpectedEof` when the stream ends early, `InvalidData` when the length exceeds
/// [`MAX_MESSAGE`] (nothing past the length prefix is read in that case).
pub fn read_message<R: Read>(r: &mut R) -> io::Result<Vec<u8>> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len);
    if len > MAX_MESSAGE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("message of {len} bytes exceeds the {MAX_MESSAGE}-byte limit"),
        ));
    }
    let mut buf = vec![0u8; len as usize];
    r.read_exact(&mut buf)?;
    Ok(buf)
}

/// Write one message (length prefix + JSON) and flush.
pub fn write_message<W: Write>(w: &mut W, msg: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(msg).map_err(io::Error::other)?;
    let len = u32::try_from(body.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "message too large"))?;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(&body)?;
    w.flush()
}

// ───────────────────────────── messages ─────────────────────────────

/// Mirrors `chrome.cookies.Cookie` (only the fields ymd needs).
#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChromeCookie {
    pub domain: String,
    #[serde(default)]
    pub host_only: bool,
    #[serde(default = "root_path")]
    pub path: String,
    #[serde(default)]
    pub secure: bool,
    #[serde(default)]
    pub http_only: bool,
    #[serde(default)]
    pub session: bool,
    #[serde(default)]
    pub expiration_date: Option<f64>,
    pub name: String,
    pub value: String,
}

/// By hand so that printing a cookie never shows its value.
impl std::fmt::Debug for ChromeCookie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChromeCookie")
            .field("domain", &self.domain)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

fn root_path() -> String {
    "/".into()
}

/// Extension → host messages.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Request {
    Hello {
        version: u32,
    },
    Cookies {
        version: u32,
        browser: String,
        cookies: Vec<ChromeCookie>,
        /// Manifest version of the sending extension (`chrome.runtime.getManifest().version`).
        /// A malformed one is not stored ([`valid_extension_version`]).
        extension: String,
    },
    /// «Descargar con ymd»: open `url` in ymd's Recibir (never downloads by itself).
    Open {
        version: u32,
        url: String,
    },
}

impl Request {
    fn version(&self) -> u32 {
        match self {
            Request::Hello { version }
            | Request::Cookies { version, .. }
            | Request::Open { version, .. } => *version,
        }
    }
}

/// Parse a message body. The error detail never quotes the input (it may hold cookie values).
pub fn parse_request(body: &[u8]) -> Result<Request, CommandError> {
    let req: Request = serde_json::from_slice(body).map_err(|e| {
        let kind = match e.classify() {
            serde_json::error::Category::Io => "io",
            serde_json::error::Category::Syntax => "syntax",
            serde_json::error::Category::Data => "unexpected shape",
            serde_json::error::Category::Eof => "truncated",
        };
        CommandError::unknown(format!(
            "invalid message ({kind} at line {} column {})",
            e.line(),
            e.column()
        ))
    })?;
    let v = req.version();
    if v > PROTOCOL {
        return Err(CommandError::unknown(format!(
            "protocol version {v} is newer than {PROTOCOL}; update ymd"
        )));
    }
    Ok(req)
}

/// Longest extension version accepted (Chromium allows four dot-separated integers).
const MAX_VERSION_LEN: usize = 16;

/// An extension manifest version as ymd stores it: digits and dots only, starting and ending
/// with a digit, at most [`MAX_VERSION_LEN`] bytes. Anything else is `None` (ignored).
pub fn valid_extension_version(raw: &str) -> Option<String> {
    let ok = !raw.is_empty()
        && raw.len() <= MAX_VERSION_LEN
        && raw.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && !raw.starts_with('.')
        && !raw.ends_with('.')
        && !raw.contains("..");
    ok.then(|| raw.to_string())
}

/// The `version` of the extension bundled in `dir` (`<dir>/manifest.json`), when it is there
/// and well formed.
pub fn manifest_version(dir: &Path) -> Option<String> {
    let bytes = std::fs::read(dir.join("manifest.json")).ok()?;
    let manifest: Value = serde_json::from_slice(&bytes).ok()?;
    valid_extension_version(manifest.get("version")?.as_str()?)
}

fn error_reply(e: &CommandError) -> Value {
    json!({"ok": false, "code": e.code, "detail": e.detail})
}

fn hello_reply() -> Value {
    json!({
        "ok": true,
        "app": "ymd",
        "appVersion": env!("CARGO_PKG_VERSION"),
        "protocol": PROTOCOL,
    })
}

/// Map the extension's browser name to the closed set of the contract.
fn browser_name(raw: &str) -> &'static str {
    let lower = raw.trim().to_ascii_lowercase();
    BROWSERS
        .iter()
        .copied()
        .find(|b| *b == lower)
        .unwrap_or("other")
}

// ───────────────────────────── Netscape conversion ─────────────────────────────

fn has_control(s: &str) -> bool {
    s.chars().any(char::is_control)
}

/// A cookie domain as browsers store it: a hostname (letters, digits, `-`, `_`, dots) of at
/// most 253 bytes with at least one dot, or an IPv4 literal.
fn valid_domain(bare: &str) -> bool {
    !bare.is_empty()
        && bare.len() <= 253
        && bare.contains('.')
        && !bare.ends_with('.')
        && !bare.contains("..")
        && bare
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// Whether a cookie can be written: a sane domain and path, no control characters, and within
/// the sizes a browser would ever hand out. Anything else is skipped, never repaired.
fn acceptable(c: &ChromeCookie) -> bool {
    let bare = c.domain.trim().trim_start_matches('.');
    valid_domain(bare)
        && !c.name.is_empty()
        && c.name.len() + c.value.len() <= MAX_COOKIE_BYTES
        && c.path.len() <= MAX_PATH_BYTES
        && (c.path.is_empty() || c.path.starts_with('/'))
        && ![c.path.as_str(), c.name.as_str(), c.value.as_str()]
            .iter()
            .any(|s| has_control(s))
}

/// Pure: `chrome.cookies` records → Netscape cookies.txt (header first, one line per cookie).
///
/// Cookies that fail [`acceptable`] (control characters, an odd domain or path, an empty
/// name, oversized) are skipped: the format can't carry them, or no browser would send them.
pub fn cookies_to_netscape(cookies: &[ChromeCookie]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(64 + cookies.len() * 96);
    out.push_str(NETSCAPE_HEADER);
    out.push('\n');
    for c in cookies {
        if !acceptable(c) {
            continue;
        }
        let bare = c.domain.trim().trim_start_matches('.');
        let (domain, subdomains) = if c.host_only {
            (bare.to_string(), "FALSE")
        } else {
            (format!(".{bare}"), "TRUE")
        };
        let expiry = match (c.session, c.expiration_date) {
            (false, Some(t)) if t.is_finite() && t > 0.0 => t.floor() as u64,
            _ => 0,
        };
        let path = if c.path.is_empty() { "/" } else { &c.path };
        let flag = |b: bool| if b { "TRUE" } else { "FALSE" };
        if c.http_only {
            out.push_str("#HttpOnly_");
        }
        let _ = writeln!(
            out,
            "{domain}\t{subdomains}\t{path}\t{}\t{expiry}\t{}\t{}",
            flag(c.secure),
            c.name,
            c.value
        );
    }
    out
}

// ───────────────────────────── host ─────────────────────────────

/// `from_store`: the caller is the Chrome Web Store build (from the origin Chromium passes).
fn handle(req: Request, data_dir: &Path, from_store: bool) -> Result<Value, CommandError> {
    match req {
        Request::Hello { .. } => Ok(hello_reply()),
        Request::Open { url, .. } => {
            let url = crate::open_url::valid_open_url(&url).ok_or_else(|| {
                CommandError::new(
                    ErrorCode::UnsupportedUrl,
                    "only http(s) web links can be opened",
                )
            })?;
            crate::open_url::launch(&url)
                .map_err(|e| CommandError::unknown(format!("cannot start ymd: {e}")))?;
            log::info!("cookie bridge: opened a link from the browser");
            Ok(json!({"ok": true}))
        }
        Request::Cookies {
            browser,
            cookies,
            extension,
            ..
        } => {
            let browser = browser_name(&browser);
            let span = tracing::info_span!("cookie_sync", browser);
            let _entered = span.enter();
            let started = std::time::Instant::now();
            let received = cookies.len();
            let result = store_cookies(data_dir, browser, &cookies, &extension, from_store);
            // Counts only: never a cookie name, value or domain.
            match &result {
                Ok((stored, _)) => tracing::info!(
                    received,
                    stored,
                    duration_ms = crate::diagnostics::elapsed_ms(started),
                    outcome = "ok",
                    "{}",
                    crate::diagnostics::MSG_COOKIES
                ),
                Err(e) => tracing::warn!(
                    received,
                    duration_ms = crate::diagnostics::elapsed_ms(started),
                    outcome = "error",
                    error_code = %crate::diagnostics::wire_name(&e.code),
                    "{}",
                    crate::diagnostics::MSG_COOKIES
                ),
            }
            result.map(|(count, domains)| json!({"ok": true, "count": count, "domains": domains}))
        }
    }
}

/// Stores the cookies sent by the extension; returns (cookies stored, their domains).
fn store_cookies(
    data_dir: &Path,
    browser: &str,
    cookies: &[ChromeCookie],
    extension: &str,
    from_store: bool,
) -> Result<(u32, Vec<String>), CommandError> {
    if cookies.len() > MAX_COOKIES {
        return Err(CommandError::unknown(format!(
            "too many cookies in one message ({}, at most {MAX_COOKIES})",
            cookies.len()
        )));
    }
    let text = cookies_to_netscape(cookies);
    let paths = AppPaths {
        bin_dir: data_dir.join("bin"),
        data_dir: data_dir.to_path_buf(),
        config_dir: data_dir.to_path_buf(),
    };
    let extension = valid_extension_version(extension);
    let info = crate::auth::cookies::store_from_extension(
        &paths,
        &text,
        &format!("extension:{browser}"),
        extension.as_deref(),
        from_store,
    )?;
    Ok((info.cookie_count, info.domains))
}

/// Run the host. `args[0]` is the caller origin; the rest (`--parent-window=N`) is ignored.
/// Returns the process exit code: 0 after a reply (even an error reply), 1 when the origin is
/// not allowed (nothing is read or written) or the reply cannot be written.
pub fn host_main<R: Read, W: Write>(args: &[String], data_dir: &Path, stdin: R, stdout: W) -> i32 {
    host_main_with(args, data_dir, stdin, stdout, handle, HANDLE_TIMEOUT)
}

/// Longest a message may take to handle (e.g. a keychain prompt nobody answers) before the
/// host gives up with `{ok:false, code:"host_failed", detail:"timeout"}`: the browser would
/// otherwise wait on a host process that never exits.
pub const HANDLE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// [`host_main`] with the request handler and its time limit injected (tests).
pub fn host_main_with<R, W, H>(
    args: &[String],
    data_dir: &Path,
    mut stdin: R,
    mut stdout: W,
    handler: H,
    timeout: std::time::Duration,
) -> i32
where
    R: Read,
    W: Write,
    H: FnOnce(Request, &Path, bool) -> Result<Value, CommandError> + Send + 'static,
{
    let Some(origin) = args.first().filter(|o| is_allowed_origin(o)) else {
        log::warn!("cookie bridge: rejected origin {:?}", args.first());
        return 1;
    };
    let from_store = is_store_origin(origin);
    let (reply, code) = match read_message(&mut stdin) {
        Ok(body) => match parse_request(&body) {
            Ok(req) => match run_with_watchdog(req, data_dir, from_store, handler, timeout) {
                Some(Ok(v)) => (v, 0),
                Some(Err(e)) => (error_reply(&e), 0),
                None => {
                    log::warn!("cookie bridge: request timed out");
                    (
                        json!({"ok": false, "code": "host_failed", "detail": "timeout"}),
                        0,
                    )
                }
            },
            Err(e) => (error_reply(&e), 0),
        },
        Err(e) => (
            error_reply(&CommandError::new(ErrorCode::Unknown, e.to_string())),
            1,
        ),
    };
    match write_message(&mut stdout, &reply) {
        Ok(()) => code,
        Err(_) => 1,
    }
}

/// Runs `handler` on a worker thread; `None` when it did not finish within `timeout` (the
/// worker is left behind: the host process exits right after replying).
fn run_with_watchdog<H>(
    req: Request,
    data_dir: &Path,
    from_store: bool,
    handler: H,
    timeout: std::time::Duration,
) -> Option<Result<Value, CommandError>>
where
    H: FnOnce(Request, &Path, bool) -> Result<Value, CommandError> + Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = data_dir.to_path_buf();
    std::thread::spawn(move || {
        let _ = tx.send(handler(req, &dir, from_store));
    });
    match rx.recv_timeout(timeout) {
        Ok(result) => Some(result),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
        // The handler panicked.
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Some(Err(CommandError::unknown(
            "the request could not be handled",
        ))),
    }
}

#[cfg(test)]
mod tests {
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
            std::time::Duration::from_secs(5),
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
}
