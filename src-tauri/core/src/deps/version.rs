//! Running a tool to read its version, and parsing each tool's version banner. Owner: A.

use crate::process::run::{self, Failure};
use std::path::Path;
use std::time::Duration;

/// Which banner format to expect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Ytdlp,
    Ffmpeg,
    Deno,
    Node,
    Bun,
    Quickjs,
    Aria2c,
    AtomicParsley,
    Transcriber,
    Translator,
    Separator,
    Karaoke,
}

pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

fn first_line(out: &str) -> Option<String> {
    out.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| l.chars().take(64).collect())
}

/// The word after `prefix` on the first line that starts with it.
fn word_after<'a>(out: &'a str, prefix: &str) -> Option<&'a str> {
    out.lines()
        .find_map(|l| l.strip_prefix(prefix)?.split_whitespace().next())
}

/// Real banner: `AtomicParsley version: 20240608.083822.0 1ed9031f... (utf16)`; the release tag
/// is `20240608.083822.1ed9031`, so that form is rebuilt when the commit is there.
fn atomicparsley(out: &str) -> Option<String> {
    let (_, rest) = out.split_once("AtomicParsley version")?;
    let rest = rest.strip_prefix(':').unwrap_or(rest);
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let mut words = rest.split_whitespace();
    let version = words.next()?;
    let is_number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let is_commit = |s: &str| {
        (7..=40).contains(&s.len()) && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    };
    let mut parts = version.split('.');
    if let (Some(date), Some(time), Some(build), None, Some(commit)) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        words.next().filter(|w| is_commit(w)),
    ) {
        if [date, time, build].into_iter().all(is_number) {
            return Some(format!("{date}.{time}.{}", &commit[..7]));
        }
    }
    Some(version.to_string())
}

/// `QuickJS version 2025-04-26` or `QuickJS-ng version 0.10.0` (→ `ng-0.10.0`).
fn quickjs(out: &str) -> Option<String> {
    out.split("QuickJS").skip(1).find_map(|rest| {
        let (prefix, rest) = match rest.strip_prefix("-ng") {
            Some(rest) => ("ng-", rest),
            None => ("", rest),
        };
        let version = rest.strip_prefix(" version ")?.split_whitespace().next()?;
        Some(format!("{prefix}{version}"))
    })
}

/// The first `1.2.3…` in `line`, without what comes before it in its word (`v`).
fn semver(line: &str) -> Option<&str> {
    line.split_whitespace().find_map(|word| {
        let version = &word[word.find(|c: char| c.is_ascii_digit())?..];
        let mut parts = version.splitn(3, '.');
        let is_number = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        let valid = parts.next().is_some_and(is_number)
            && parts.next().is_some_and(|s| !s.is_empty() && is_number(s))
            && parts
                .next()
                .is_some_and(|s| s.starts_with(|c: char| c.is_ascii_digit()));
        valid.then_some(version)
    })
}

/// Extract a clean version string from a tool's `--version`-style output.
pub fn parse(tool: Tool, output: &str) -> Option<String> {
    match tool {
        Tool::Ytdlp => first_line(output),
        Tool::Ffmpeg => word_after(output, "ffmpeg version ")
            .or_else(|| word_after(output, "ffprobe version "))
            .map(str::to_string),
        Tool::Deno => word_after(output, "deno ").map(str::to_string),
        Tool::Aria2c => word_after(output, "aria2 version ").map(str::to_string),
        Tool::AtomicParsley => atomicparsley(output),
        Tool::Quickjs => quickjs(output),
        Tool::Node
        | Tool::Bun
        | Tool::Transcriber
        | Tool::Translator
        | Tool::Separator
        | Tool::Karaoke => semver(&first_line(output)?).map(str::to_string),
    }
}

/// Numeric components of a version (`2.9.7` → `[2,9,7]`, `2024-01-13` → `[2024,1,13]`).
pub fn numbers(version: &str) -> Vec<u64> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .take(3)
        .filter_map(|s| s.parse().ok())
        .collect()
}

/// `a >= b` comparing the leading numeric components.
pub fn at_least(version: &str, min: &str) -> bool {
    numbers(version) >= numbers(min)
}

/// Normalized release tag / version for equality checks (`v2.9.7`, `release-1.37.0` → bare).
pub fn normalize_tag(tag: &str) -> &str {
    let t = tag.trim();
    let t = t.strip_prefix("release-").unwrap_or(t);
    t.strip_prefix('v').unwrap_or(t)
}

/// Outcome of running a tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    Version(Option<String>),
    /// Could not be started, or did not answer within the timeout.
    Failed(String),
}

/// Run `exe args...` (no shell, no console window) and parse its version.
pub async fn probe(exe: &Path, args: &[&str], tool: Tool) -> Probe {
    probe_with_timeout(exe, args, tool, PROBE_TIMEOUT).await
}

/// [`probe`] with the time it may take. One that doesn't answer goes down with all it started.
pub async fn probe_with_timeout(exe: &Path, args: &[&str], tool: Tool, limit: Duration) -> Probe {
    let args: Vec<String> = args.iter().map(ToString::to_string).collect();
    let out = match run::output(exe, &args, Vec::new(), limit, std::future::pending()).await {
        Ok(out) => out,
        Err(Failure::Start(exe, e)) => return Probe::Failed(format!("could not run {exe}: {e}")),
        Err(e) => return Probe::Failed(e.to_string()),
    };
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push('\n');
    text.push_str(&out.stderr);
    Probe::Version(parse(tool, &text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/deps/versions")
            .join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// Fixtures are real output captured on Windows from the binaries ymd installs (yt-dlp,
    /// ffmpeg, ffprobe, deno, aria2c, AtomicParsley) and from node/bun; `qjs*.txt` and
    /// `ffmpeg-brew.txt` reproduce the upstream banner formats (QuickJS help, Homebrew build).
    #[test]
    fn real_outputs() {
        let cases = [
            (Tool::Ytdlp, "yt-dlp.txt", "2026.08.19"),
            (Tool::Ffmpeg, "ffmpeg.txt", "N-127256-g538d10d187-20261008"),
            (Tool::Ffmpeg, "ffprobe.txt", "N-127256-g538d10d187-20261008"),
            (Tool::Deno, "deno.txt", "2.9.7"),
            (Tool::Node, "node.txt", "24.15.0"),
            (Tool::Bun, "bun.txt", "1.4.2"),
            (Tool::Aria2c, "aria2c.txt", "1.37.0"),
            (
                Tool::AtomicParsley,
                "atomicparsley.txt",
                "20240608.083822.1ed9031",
            ),
            (Tool::Quickjs, "qjs.txt", "2024-01-13"),
            (Tool::Quickjs, "qjs-ng.txt", "ng-0.10.1"),
            (Tool::Ffmpeg, "ffmpeg-brew.txt", "7.1.1"),
        ];
        for (tool, file, want) in cases {
            assert_eq!(parse(tool, &fixture(file)).as_deref(), Some(want), "{file}");
        }
        // Without the commit hash, fall back to the bare version token.
        assert_eq!(
            parse(
                Tool::AtomicParsley,
                "AtomicParsley version: 20210715.151551.e7ad03a"
            )
            .as_deref(),
            Some("20210715.151551.e7ad03a")
        );
    }

    #[test]
    fn tolerates_what_surrounds_the_version() {
        for (tool, out, want) in [
            // A warning on stderr comes before or after the banner.
            (Tool::Deno, "warn: x\ndeno 2.9.7 (stable)", "2.9.7"),
            (Tool::Aria2c, "aria2 version 1.37.0\r\nCopyright", "1.37.0"),
            (Tool::Node, "v24.15.0\r\n", "24.15.0"),
            (Tool::Node, "Node.js v24.15.0-rc.1", "24.15.0-rc.1"),
            (Tool::Transcriber, "ymd-transcribe 0.1.0\n", "0.1.0"),
            (Tool::Translator, "ymd-translate 0.1.0\n", "0.1.0"),
            (Tool::Separator, "ymd-separate 0.1.0\n", "0.1.0"),
            (Tool::Karaoke, "ymd-karaoke 0.1.0\n", "0.1.0"),
            (Tool::AtomicParsley, "AtomicParsley version 0.9.6", "0.9.6"),
            (
                Tool::AtomicParsley,
                "AtomicParsley version: 20240608.083822.0 abc (utf16)",
                "20240608.083822.0",
            ),
            (
                Tool::Quickjs,
                "usage\nQuickJS version 2025-04-26\n",
                "2025-04-26",
            ),
        ] {
            assert_eq!(parse(tool, out).as_deref(), Some(want), "{out:?}");
        }
    }

    #[test]
    fn garbage_does_not_parse() {
        for out in ["ffmpeg version ", "ffmpeg version", "not ffmpeg version 7"] {
            assert_eq!(parse(Tool::Ffmpeg, out), None, "{out:?}");
        }
        for out in ["1.2", "1..3", "v1.x.3", "ñ1", "24"] {
            assert_eq!(parse(Tool::Node, out), None, "{out:?}");
        }
        for out in ["AtomicParsley version", "AtomicParsley versions 1"] {
            assert_eq!(parse(Tool::AtomicParsley, out), None, "{out:?}");
        }
        assert_eq!(parse(Tool::Quickjs, "QuickJS"), None);
        assert_eq!(parse(Tool::Ffmpeg, "command not found"), None);
        assert_eq!(parse(Tool::Deno, ""), None);
        assert_eq!(parse(Tool::Ytdlp, "\n\n"), None);
        assert_eq!(parse(Tool::Node, "hello"), None);
    }

    #[test]
    fn comparisons() {
        assert!(at_least("2.9.7", "2.3.0"));
        assert!(at_least("2.3.0", "2.3.0"));
        assert!(!at_least("2.2.12", "2.3.0"));
        assert!(!at_least("20.18.1", "22.0.0"));
        assert!(at_least("22.0.0", "22.0.0"));
        assert!(at_least("2024-01-13", "2023-12-09"));
        assert!(!at_least("2021-03-27", "2023-12-09"));
        assert!(at_least("1.3.14", "1.3.14") && !at_least("1.3.14", "1.3.15"));
    }

    #[test]
    fn tags() {
        assert_eq!(normalize_tag("v2.9.7"), "2.9.7");
        assert_eq!(normalize_tag("release-1.37.0"), "1.37.0");
        assert_eq!(normalize_tag("2026.08.19"), "2026.08.19");
    }

    #[tokio::test]
    async fn probe_missing_exe_fails() {
        let p = probe(
            Path::new("definitely-not-a-real-tool-ymd"),
            &["--version"],
            Tool::Deno,
        )
        .await;
        assert!(matches!(p, Probe::Failed(_)));
    }
}
