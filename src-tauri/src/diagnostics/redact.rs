//! Scrubs secrets and personal data out of log text.
//!
//! Applied to every record the log writer receives (see `logging::RedactingWriter`) and once
//! more to every line that goes into a diagnostics export. It works on plain text and on
//! JSON-escaped text (a log line is JSON: `C:\\Users\\ana`, `\"secret\"`), never introduces
//! quotes or backslashes (so a JSON line stays valid), and is idempotent.
//!
//! What goes: the value after secret-bearing yt-dlp flags (`--video-password`, `--twofactor`,
//! `--netrc-cmd`, `--cookies`, `--password`, `--username`, `--proxy`, …), every link except its
//! scheme (the servers ymd itself downloads tools from keep host and path), the video ids, server
//! names and file names yt-dlp quotes in its errors, the user's home folder (→ `~`),
//! `Bearer`/`Basic` credentials and cookie / auth headers, cookie- or token-named values
//! (`SID=…`, `access_token=…`), the keys of Telegram bots, Netscape cookie-jar values, and long base64/hex runs (≥ 32
//! characters with a digit; UUIDs are kept so job ids still correlate).
//!
//! It fails closed: if a pattern ever did not compile, the whole text would be redacted.

use regex::{Captures, Regex};
use std::sync::LazyLock;

pub const REDACTED: &str = "[redacted]";

/// yt-dlp flags whose value is a secret, a credential or a personal file path.
const SECRET_FLAGS: &str = "--video-password|--twofactor|--netrc-cmd|--netrc-location|\
--cookies-from-browser|--cookies|--password|--username|--ap-password|--ap-username|\
--client-certificate-password|--client-certificate-key|--add-headers?|--proxy|-p|-u|-2";

/// Servers ymd talks to for its own needs (tools and updates): their links say nothing about
/// what the user downloads, and a failed update is hard to diagnose without them.
const OWN_HOSTS: &[&str] = &["github.com", "api.github.com", "nodejs.org"];

/// `None` for an invalid pattern, which makes [`redact`] drop the text instead of leaking it.
fn re(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}

/// The key of a Telegram bot, also as part of an address.
static BOT_KEY: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"[0-9]{5,20}(?::|%3[Aa])[A-Za-z0-9_-]{30,}"));
/// `--flag "value"` / `["--flag", "value"]` (also JSON-escaped quotes).
static FLAG_DQUOTED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    re(&format!(
        r#"(?P<pre>^|[^\w-])(?P<flag>{SECRET_FLAGS})(?P<sep>(?:\\?["'])?(?:\s*[,=]\s*|\s+))(?P<q>\\?")(?:[^"\\]|\\[^"])*(?P<q2>\\?")"#
    ))
});
/// `--flag 'value'`.
static FLAG_SQUOTED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    re(&format!(
        r#"(?P<pre>^|[^\w-])(?P<flag>{SECRET_FLAGS})(?P<sep>(?:\\?["'])?(?:\s*[,=]\s*|\s+))'[^'\\]*'"#
    ))
});
/// `--flag value` / `--flag=value`.
static FLAG_BARE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    re(&format!(
        r#"(?P<pre>^|[^\w-])(?P<flag>{SECRET_FLAGS})(?P<sep>(?:\\?["'])?(?:\s*[,=]\s*|\s+))(?P<val>[^\s"',\]\\]+)"#
    ))
});
/// `scheme://…`, see [`redact_url`].
static URL: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r#"(?P<scheme>\b[a-zA-Z][a-zA-Z0-9+.-]*://)(?P<rest>[^\s"'<>\\]+)"#));
/// The video id in yt-dlp's `ERROR: [site] <id>: …` (the generic extractor's may have spaces).
static VIDEO_ID: LazyLock<Option<Regex>> = LazyLock::new(|| {
    re(r#"(?P<pre>\b(?:ERROR|WARNING): \[(?:generic\] [^"\r\n]+?|[\w:.+-]+\] [^\s"]+?)): "#)
});
/// `HTTPSConnection(host='…'`, `Failed to resolve '…'`: the site's server in network errors.
static SERVER_NAME: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r#"(?i)(?P<pre>(?:\bhost=|\bresolve )\\?['"])[^'"\\]+"#));
/// A path as Python quotes it: with `"` when it has a `'`, and `\"` once inside JSON. The last two
/// are for one that was cut, without its closing quote.
const QUOTED: &str = r#"(?:'(?:[^'\\\r\n]|\\\\'|\\.)*'|\\"(?:[^"\\\r\n]|\\[^"])*\\"|"(?:[^"\\\r\n]|\\.)*"|\\?"(?:[^"\\\r\n]|\\[^"])*|'(?:[^"\\\r\n]|\\.)*)"#;
/// `[Errno 13] Permission denied: '<path>'`, or `'<path>' -> '<path>'` when a rename fails: the
/// file is named after the video.
static OS_ERROR_PATH: LazyLock<Option<Regex>> = LazyLock::new(|| {
    re(&format!(
        r#"(?P<pre>\[(?:Errno|WinError) \d+\][^"\r\n]*?[: ]b?)(?P<a>{QUOTED})(?:(?P<to> -> b?)(?P<b>{QUOTED}))?"#
    ))
});

/// The same [`QUOTED`] text with nothing inside. It may have lost its closing quote.
fn blank(quoted: &str) -> String {
    let open = if quoted.starts_with('\\') { 2 } else { 1 };
    let Some((quote, rest)) = quoted.split_at_checked(open) else {
        return String::new();
    };
    let close = if rest.ends_with(quote) { quote } else { "" };
    format!("{quote}{REDACTED}{close}")
}

/// `C:\Users\<name>` in any form: `\`, `\\` (JSON) or `/`.
static WIN_HOME: LazyLock<Option<Regex>> = LazyLock::new(|| {
    re(
        r#"(?i)\b[a-z]:(?:\\\\|\\|/)(?:users|documents and settings)(?:\\\\|\\|/)[^\\/"'<>|:*?\r\n]+"#,
    )
});
/// `/home/<name>`, `/Users/<name>`, `/var/home/<name>`.
static UNIX_HOME: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r#"(?P<pre>^|[\s"'=(\[:,;])(?:/var)?/(?:home|Users)/[^/\s"'<>\\]+"#));
/// `Bearer xyz`, `Basic xyz`.
static AUTH_SCHEME: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r#"(?i)\b(?P<k>bearer|basic)\s+[A-Za-z0-9._~+/=-]+"#));
/// `Cookie: …`, `Authorization: …` headers (up to the end of the line / string).
static HEADERS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    re(
        r#"(?i)\b(?P<k>set-cookie|cookie|authorization|proxy-authorization|x-youtube-identity-token)(?P<sep>\\?"?\s*:\s*\\?"?)[^\r\n"\\]+"#,
    )
});
/// Cookie- and token-named values: `SID=…`, `"access_token":"…"`, `password: …`.
static NAMED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    re(
        r#"(?i)\b(?P<k>SID|HSID|SSID|APISID|SAPISID|__Secure-[\w-]+|__Host-[\w-]+|LOGIN_INFO|VISITOR_INFO1_LIVE|VISITOR_PRIVACY_METADATA|NID|sessionid|session_id|session_token|sessid|csrftoken|xsrf[\w-]*|access_token|refresh_token|id_token|auth_token|token|api_?key|client_secret|secret|password|passwd|pwd|sig|signature)(?P<sep>\\?"?\s*[=:]\s*\\?"?)[^\s;&"',\\]+"#,
    )
});
/// Netscape cookie-jar line: 6 tab-separated fields, then the value (raw tabs).
static JAR_LINE_RAW: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"(?m)(?P<head>^(?:[^\t\r\n]*\t){6})[^\t\r\n]+"));
/// The same line JSON-escaped (`\t`).
static JAR_LINE_ESCAPED: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r#"(?P<head>(?:[^\s"\\]*\\t){6})(?:[^\s"\\]|\\[^tn"])+"#));
/// Candidate secret runs; filtered in code (needs a digit, ≥ 32, not a UUID).
static LONG_RUN: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"[A-Za-z0-9+_=-]{32,}"));
static UUID: LazyLock<Option<Regex>> = LazyLock::new(|| {
    re(r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$")
});

/// This user's home folder, for homes outside the usual places (e.g. `/data/ana`).
static HOME: LazyLock<Option<String>> = LazyLock::new(|| {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var(var)
        .ok()
        .map(|h| h.trim_end_matches(['/', '\\']).to_string())
        .filter(|h| h.len() > 3)
});

/// Redacts `text` (see the module docs), including this user's own home folder.
pub fn redact(text: &str) -> String {
    redact_with_home(text, HOME.as_deref())
}

/// [`redact`] with an explicit home folder (tests; `None` = generic patterns only).
pub fn redact_with_home(text: &str, home: Option<&str>) -> String {
    apply(text, home).unwrap_or_else(|| REDACTED.to_string())
}

/// A link reduced to its scheme; one of [`OWN_HOSTS`] only loses its query and fragment.
fn redact_url(scheme: &str, rest: &str) -> String {
    let base = rest.split(['?', '#']).next().unwrap_or_default();
    let authority = base.split('/').next().unwrap_or_default();
    if !OWN_HOSTS.contains(&authority) {
        return format!("{scheme}{REDACTED}");
    }
    if base.len() == rest.len() {
        format!("{scheme}{rest}")
    } else {
        format!("{scheme}{base}?{REDACTED}")
    }
}

/// Every rule in order; `None` when a pattern is not available.
fn apply(text: &str, home: Option<&str>) -> Option<String> {
    let mut s = text.to_string();
    s = BOT_KEY.as_ref()?.replace_all(&s, REDACTED).into_owned();
    // Flags first: their values may be paths or URLs the later rules would only half-clean.
    s = FLAG_DQUOTED
        .as_ref()?
        .replace_all(&s, |c: &Captures| {
            format!(
                "{}{}{}{}{REDACTED}{}",
                &c["pre"], &c["flag"], &c["sep"], &c["q"], &c["q2"]
            )
        })
        .into_owned();
    s = FLAG_SQUOTED
        .as_ref()?
        .replace_all(&s, |c: &Captures| {
            format!("{}{}{}'{REDACTED}'", &c["pre"], &c["flag"], &c["sep"])
        })
        .into_owned();
    s = FLAG_BARE
        .as_ref()?
        .replace_all(&s, |c: &Captures| {
            if c["val"].starts_with("[redacted") {
                return c[0].to_string();
            }
            format!("{}{}{}{REDACTED}", &c["pre"], &c["flag"], &c["sep"])
        })
        .into_owned();
    s = URL
        .as_ref()?
        .replace_all(&s, |c: &Captures| redact_url(&c["scheme"], &c["rest"]))
        .into_owned();
    s = VIDEO_ID
        .as_ref()?
        .replace_all(&s, |c: &Captures| {
            let site = c["pre"].split_inclusive("] ").next().unwrap_or_default();
            format!("{site}{REDACTED}: ")
        })
        .into_owned();
    s = SERVER_NAME
        .as_ref()?
        .replace_all(&s, |c: &Captures| format!("{}{REDACTED}", &c["pre"]))
        .into_owned();
    s = OS_ERROR_PATH
        .as_ref()?
        .replace_all(&s, |c: &Captures| {
            let part = |name| c.name(name).map_or("", |m| m.as_str());
            let (a, to, b) = (blank(part("a")), part("to"), blank(part("b")));
            format!("{}{a}{to}{b}", &c["pre"])
        })
        .into_owned();
    if let Some(home) = home.filter(|h| !h.is_empty()) {
        s = s.replace(home, "~");
        let escaped = home.replace('\\', "\\\\");
        if escaped != home {
            s = s.replace(&escaped, "~");
        }
    }
    s = WIN_HOME.as_ref()?.replace_all(&s, "~").into_owned();
    s = UNIX_HOME
        .as_ref()?
        .replace_all(&s, |c: &Captures| format!("{}~", &c["pre"]))
        .into_owned();
    s = AUTH_SCHEME
        .as_ref()?
        .replace_all(&s, |c: &Captures| format!("{} {REDACTED}", &c["k"]))
        .into_owned();
    s = HEADERS
        .as_ref()?
        .replace_all(&s, |c: &Captures| {
            format!("{}{}{REDACTED}", &c["k"], &c["sep"])
        })
        .into_owned();
    s = NAMED
        .as_ref()?
        .replace_all(&s, |c: &Captures| {
            format!("{}{}{REDACTED}", &c["k"], &c["sep"])
        })
        .into_owned();
    s = JAR_LINE_RAW
        .as_ref()?
        .replace_all(&s, |c: &Captures| format!("{}{REDACTED}", &c["head"]))
        .into_owned();
    s = JAR_LINE_ESCAPED
        .as_ref()?
        .replace_all(&s, |c: &Captures| format!("{}{REDACTED}", &c["head"]))
        .into_owned();
    let uuid = UUID.as_ref()?;
    s = LONG_RUN
        .as_ref()?
        .replace_all(&s, |c: &Captures| {
            let run = &c[0];
            if uuid.is_match(run) || !run.bytes().any(|b| b.is_ascii_digit()) {
                run.to_string()
            } else {
                REDACTED.to_string()
            }
        })
        .into_owned();
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn r(s: &str) -> String {
        redact_with_home(s, None)
    }

    #[test]
    fn secret_flag_values_go() {
        assert_eq!(
            r("yt-dlp --video-password hunter2 https://x.com/v"),
            "yt-dlp --video-password [redacted] https://[redacted]"
        );
        assert_eq!(r("--twofactor=123456"), "--twofactor=[redacted]");
        assert_eq!(
            r(r#"--netrc-cmd "C:\Program Files\ymd\ymd.exe" --netrc-helper {}"#),
            r#"--netrc-cmd "[redacted]" --netrc-helper {}"#
        );
        assert_eq!(r("--cookies '/tmp/jar.txt'"), "--cookies '[redacted]'");
        assert_eq!(
            r("--cookies-from-browser firefox:default"),
            "--cookies-from-browser [redacted]"
        );
        assert_eq!(r("-u ana -p s3cret"), "-u [redacted] -p [redacted]");
        assert_eq!(r(r#"--password "two words""#), r#"--password "[redacted]""#);
    }

    #[test]
    fn secret_flags_in_argv_lists_and_json() {
        // Rust Debug of a Vec<String>
        assert_eq!(
            r(r#"["--video-password", "hunter2", "--twofactor", "999"]"#),
            r#"["--video-password", "[redacted]", "--twofactor", "[redacted]"]"#
        );
        // the same inside a JSON log line (escaped quotes)
        assert_eq!(
            r(r#"{"msg":"[\"--video-password\", \"hunter2\"]"}"#),
            r#"{"msg":"[\"--video-password\", \"[redacted]\"]"}"#
        );
        // escaped backslashes inside the quoted value
        assert_eq!(
            r(r#"\"--cookies\", \"C:\\\\tmp\\\\jar.txt\""#),
            r#"\"--cookies\", \"[redacted]\""#
        );
    }

    /// The proxy reveals the user's network setup: its value never reaches a log.
    #[test]
    fn proxy_value_goes() {
        assert_eq!(r("--proxy socks5h://127.0.0.1:1080"), "--proxy [redacted]");
        assert_eq!(r("--proxy=http://gw:8080"), "--proxy=[redacted]");
        assert_eq!(
            r(r#"["-4", "--proxy", "socks5://[::1]:1080", "--socket-timeout", "5"]"#),
            r#"["-4", "--proxy", "[redacted]", "--socket-timeout", "5"]"#
        );
        assert_eq!(
            r(r#"{"argv":"[\"--proxy\", \"http://proxy.example.com:3128\"]"}"#),
            r#"{"argv":"[\"--proxy\", \"[redacted]\"]"}"#
        );
        // Other flags that merely start with the word stay.
        assert_eq!(r("--proxy-headers ok"), "--proxy-headers ok");
    }

    /// Telegram takes it in the address of every request.
    #[test]
    fn the_key_of_a_bot_goes() {
        let key = "123456789:AAExampleExampleExample-Example_Exa";
        assert_eq!(
            r(&format!("the key {key} is wrong")),
            "the key [redacted] is wrong"
        );
        assert_eq!(
            r(&format!("POST /bot{key}/getMe")),
            "POST /bot[redacted]/getMe"
        );
        let escaped = key.replace(':', "%3A");
        assert_eq!(r(&format!("/bot{escaped}/getMe")), "/bot[redacted]/getMe");
        assert_eq!(r("at 12345:67 of 2026-12-28"), "at 12345:67 of 2026-12-28");
    }

    #[test]
    fn flags_inside_words_are_not_touched() {
        assert_eq!(r("yt-dlp-p ok"), "yt-dlp-p ok");
        assert_eq!(r("--no-password-check x"), "--no-password-check x");
        assert_eq!(r("set-up value"), "set-up value");
    }

    /// The docs promise that logs don't store links: only the scheme is left.
    #[test]
    fn links_go() {
        for url in [
            "https://www.youtube.com/watch?v=abc&token=zzz",
            "https://youtu.be/abc",
            "https://ana:pw@example.com/x",
            "https://ana@github.com/x",
            "https://github.com.example.org/x",
        ] {
            assert_eq!(r(&format!("{url} done")), "https://[redacted] done");
        }
        assert_eq!(
            r(r#"{"detail":"ERROR: https://x.com/v?sig=1\" end"}"#),
            r#"{"detail":"ERROR: https://[redacted]\" end"}"#
        );
    }

    /// Where ymd gets its tools from is not private and explains a failed update.
    #[test]
    fn links_of_the_tool_servers_keep_host_and_path() {
        let api = "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";
        assert_eq!(r(api), api);
        assert_eq!(
            r("https://github.com/yt-dlp/x.exe?sig=1#frag"),
            "https://github.com/yt-dlp/x.exe?[redacted]"
        );
    }

    /// What yt-dlp's own errors say about the video: id, site server, file named after it.
    #[test]
    fn ytdlp_errors_do_not_name_the_video() {
        assert_eq!(
            r("ERROR: [youtube] dQw4w9WgXcQ: Private video. Sign in: see below"),
            "ERROR: [youtube] [redacted]: Private video. Sign in: see below"
        );
        assert_eq!(
            r("ERROR: [generic] my holiday clip: Unable to download webpage"),
            "ERROR: [generic] [redacted]: Unable to download webpage"
        );
        assert_eq!(
            r("HTTPSConnection(host='site.example', port=443): Failed to resolve 'site.example' ([Errno 11001] getaddrinfo failed)"),
            "HTTPSConnection(host='[redacted]', port=443): Failed to resolve '[redacted]' ([Errno 11001] getaddrinfo failed)"
        );
        let raw = r"ERROR: unable to open for writing: [Errno 13] Permission denied: 'D:\\clips\\My Holiday [abc].mp4.part'";
        let want = "ERROR: unable to open for writing: [Errno 13] Permission denied: '[redacted]'";
        assert_eq!(r(raw), want);
        // cut short, and inside a JSON line (backslashes doubled again, `\"` as the quote)
        assert_eq!(r(&raw[..raw.len() - 12]), want.trim_end_matches('\''));
        let json = serde_json::json!({ "d": raw.replace('\'', "\"") }).to_string();
        let back: serde_json::Value = serde_json::from_str(&r(&json)).unwrap();
        assert_eq!(back["d"], want.replace('\'', "\""));
        // A rename names two files, and Python changes quotes for a title with an apostrophe.
        for (raw, want) in [
            (
                r"[WinError 32] In use: 'D:\\tmp\\a b.mp4' -> 'D:\\clips\\My Holiday.mp4'",
                "[WinError 32] In use: '[redacted]' -> '[redacted]'",
            ),
            (
                r#"[Errno 13] Permission denied: "D:\\clips\\Ana's day.mp4""#,
                r#"[Errno 13] Permission denied: "[redacted]""#,
            ),
            (
                r#"[Errno 13] Permission denied: "/clips/Ana's d"#,
                r#"[Errno 13] Permission denied: "[redacted]"#,
            ),
            (
                r"[WinError 3] Le chemin d'accès est introuvable: 'D:\\clips\\Fête.mp4'",
                "[WinError 3] Le chemin d'accès est introuvable: '[redacted]'",
            ),
        ] {
            assert_eq!(r(raw), want);
            let json = serde_json::json!({ "d": raw, "n": 1 }).to_string();
            let back: serde_json::Value = serde_json::from_str(&r(&json)).unwrap();
            assert_eq!(back, serde_json::json!({ "d": want, "n": 1 }));
        }
        // An error that names no file, at the end of a JSON string.
        let plain = r#"{"d":"[Errno 28] No space left on device","n":"it's"}"#;
        assert_eq!(r(plain), plain);
        // A message without an id keeps its text.
        let plain = "ERROR: [youtube] No supported JavaScript runtime could be found";
        assert_eq!(r(plain), plain);
    }

    #[test]
    fn every_pattern_compiles() {
        assert!(apply("x", None).is_some());
    }

    #[test]
    fn home_folders_become_tilde() {
        assert_eq!(
            r(r"C:\Users\Ana María\Videos\clip.mp4"),
            r"~\Videos\clip.mp4"
        );
        assert_eq!(
            r(r#"{"path":"C:\\Users\\ana\\AppData\\Roaming\\com.ymd.app"}"#),
            r#"{"path":"~\\AppData\\Roaming\\com.ymd.app"}"#
        );
        assert_eq!(r("d:/users/ana/x"), "~/x");
        assert_eq!(r("open /home/ana/Videos/a.mp4"), "open ~/Videos/a.mp4");
        assert_eq!(r(r#"path="/Users/ana/Library/x""#), r#"path="~/Library/x""#);
        assert_eq!(r("/var/home/ana/x"), "~/x");
        // not a home: left alone
        assert_eq!(r("/usr/home-made/x"), "/usr/home-made/x");
    }

    #[test]
    fn explicit_home_is_replaced_too() {
        assert_eq!(
            redact_with_home("/data/ana/Videos/a.mp4", Some("/data/ana")),
            "~/Videos/a.mp4"
        );
        assert_eq!(
            redact_with_home(r#"{"p":"E:\\me\\x"}"#, Some(r"E:\me")),
            r#"{"p":"~\\x"}"#
        );
    }

    #[test]
    fn tokens_and_cookies_go() {
        assert_eq!(
            r("Authorization: Bearer abc.def-ghi"),
            "Authorization: [redacted]"
        );
        assert_eq!(r("using bearer abc.def"), "using bearer [redacted]");
        assert_eq!(r("Cookie: SID=1; HSID=2"), "Cookie: [redacted]");
        assert_eq!(
            r("SID=abcdef; __Secure-3PSID=xyz"),
            "SID=[redacted]; __Secure-3PSID=[redacted]"
        );
        assert_eq!(
            r(r#"{"access_token":"t0k"}"#),
            r#"{"access_token":"[redacted]"}"#
        );
        assert_eq!(
            r(r#"{\"password\": \"pw\"}"#),
            r#"{\"password\": \"[redacted]\"}"#
        );
        assert_eq!(r("api_key=XYZ&a=1"), "api_key=[redacted]&a=1");
    }

    #[test]
    fn netscape_jar_values_go() {
        assert_eq!(
            r(".youtube.com\tTRUE\t/\tTRUE\t1999999999\tSID\tsecretvalue"),
            ".youtube.com\tTRUE\t/\tTRUE\t1999999999\tSID\t[redacted]"
        );
        assert_eq!(
            r(r#""line":".youtube.com\tTRUE\t/\tTRUE\t1999999999\tPREF\tf6=8""#),
            r#""line":".youtube.com\tTRUE\t/\tTRUE\t1999999999\tPREF\t[redacted]""#
        );
    }

    #[test]
    fn long_runs_go_but_uuids_and_words_stay() {
        let hex = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        assert_eq!(r(&format!("sha256 {hex}")), "sha256 [redacted]");
        let b64 = "QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo0MjQyNDI0Mg==";
        assert_eq!(r(&format!("key {b64} end")), "key [redacted] end");
        let uuid = "3f2a8d5e-1b2c-4d3e-8f9a-0b1c2d3e4f5a";
        assert_eq!(r(&format!("job {uuid}")), format!("job {uuid}"));
        let word = "Supercalifragilisticexpialidocious_and_more";
        assert_eq!(r(word), word);
        assert_eq!(r("short1234"), "short1234");
    }

    #[test]
    fn idempotent_and_json_safe() {
        let line = r#"{"fields":{"message":"spawn","argv":"[\"--video-password\", \"pw\", \"--cookies\", \"C:\\\\Users\\\\ana\\\\jar.txt\", \"https://x.com/v?t=1\"]","detail":"Cookie: SID=1"},"span":{"id":"3f2a8d5e-1b2c-4d3e-8f9a-0b1c2d3e4f5a"}}"#;
        let once = r(line);
        assert_eq!(r(&once), once, "idempotent");
        let v: serde_json::Value = serde_json::from_str(&once).expect("still valid JSON");
        let argv = v["fields"]["argv"].as_str().unwrap();
        assert!(!argv.contains("pw\""), "{argv}");
        assert!(!argv.contains("ana"), "{argv}");
        assert!(!argv.contains("t=1"), "{argv}");
        assert_eq!(v["fields"]["detail"], "Cookie: [redacted]");
        assert_eq!(v["span"]["id"], "3f2a8d5e-1b2c-4d3e-8f9a-0b1c2d3e4f5a");
    }

    #[test]
    fn plain_text_is_unchanged() {
        let s = "stage finished: downloading took 1234 ms (outcome ok)";
        assert_eq!(r(s), s);
        assert_eq!(r(""), "");
    }
}
