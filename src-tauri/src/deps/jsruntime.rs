//! JS runtime detection for yt-dlp-ejs. Owner: A.
//! Priority: managed Node.js in bin dir, then node, deno, bun, qjs on the system.
//!
//! Supported ranges come from the yt-dlp wiki page "EJS"
//! (<https://github.com/yt-dlp/yt-dlp/wiki/EJS>, checked 2026-10): Deno >= 2.3.0,
//! Node >= 22.0.0, Bun 1.2.11 ..= 1.3.14 (deprecated), QuickJS >= 2023-12-09 (QuickJS-NG: any).
//! Runtimes outside those ranges are left out of the result, because yt-dlp would refuse them.

use super::manager::{on_system, HOMEBREW};
use super::version::{self, Probe, Tool};
use crate::model::{JsRuntimeInfo, JsRuntimeName};
use std::path::{Path, PathBuf};

pub const DENO_MIN: &str = "2.3.0";
pub const NODE_MIN: &str = "22.0.0";
pub const BUN_MIN: &str = "1.2.11";
pub const BUN_MAX: &str = "1.3.14";
pub const QUICKJS_MIN: &str = "2023-12-09";

/// Whether yt-dlp supports this runtime version. Unknown versions get the benefit of the doubt.
pub fn supported(name: JsRuntimeName, version: Option<&str>) -> bool {
    let Some(v) = version else {
        return true;
    };
    match name {
        JsRuntimeName::Deno => version::at_least(v, DENO_MIN),
        JsRuntimeName::Node => version::at_least(v, NODE_MIN),
        JsRuntimeName::Bun => version::at_least(v, BUN_MIN) && version::at_least(BUN_MAX, v),
        // `parse` tags QuickJS-NG versions with `ng-`; every NG release is supported.
        JsRuntimeName::Quickjs => v.starts_with("ng-") || version::at_least(v, QUICKJS_MIN),
    }
}

struct Candidate {
    name: JsRuntimeName,
    path: PathBuf,
    managed: bool,
}

fn probe_spec(name: JsRuntimeName) -> (&'static [&'static str], Tool) {
    match name {
        JsRuntimeName::Deno => (&["--version"], Tool::Deno),
        JsRuntimeName::Node => (&["--version"], Tool::Node),
        JsRuntimeName::Bun => (&["--version"], Tool::Bun),
        // Both QuickJS flavours print their version in the help banner.
        JsRuntimeName::Quickjs => (&["-h"], Tool::Quickjs),
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Logs `msg` the first time this process sees it: detection runs again and again, a skipped
/// runtime is worth one line (a new path or version is a new line). Returns whether it logged.
fn log_once(msg: String) -> bool {
    static SEEN: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::LazyLock::new(Default::default);
    let mut seen = SEEN.lock().unwrap_or_else(|p| p.into_inner());
    if seen.len() >= 256 {
        seen.clear();
    }
    let new = !seen.contains(&msg);
    if new {
        log::info!("{msg}");
        seen.insert(msg);
    }
    new
}

/// The runtimes there are, highest priority first. It looks through the whole `PATH` and the folders
/// of `homebrew`, so it blocks.
fn candidates(bin_dir: &Path, homebrew: &[impl AsRef<Path>]) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    let managed_node = bin_dir.join(crate::paths::exe_name("node"));
    if managed_node.is_file() {
        candidates.push(Candidate {
            name: JsRuntimeName::Node,
            path: managed_node.clone(),
            managed: true,
        });
    }
    for (exe, name) in [
        ("node", JsRuntimeName::Node),
        ("deno", JsRuntimeName::Deno),
        ("bun", JsRuntimeName::Bun),
        ("qjs", JsRuntimeName::Quickjs),
    ] {
        let ours = |path: &Path| name == JsRuntimeName::Node && same_file(path, &managed_node);
        if let Some(path) = on_system(exe, homebrew, ours) {
            candidates.push(Candidate {
                name,
                path,
                managed: false,
            });
        }
    }
    candidates
}

/// All runtimes found, highest priority first.
pub async fn detect(bin_dir: &Path) -> Vec<JsRuntimeInfo> {
    let bin_dir = bin_dir.to_path_buf();
    let found = tokio::task::spawn_blocking(move || candidates(&bin_dir, HOMEBREW)).await;
    let candidates = found.unwrap_or_else(|e| {
        log::error!("looking for JS runtimes: {e}");
        Vec::new()
    });

    let probes = candidates.iter().map(|c| {
        let (args, tool) = probe_spec(c.name);
        version::probe(&c.path, args, tool)
    });
    let results = futures_util::future::join_all(probes).await;

    candidates
        .into_iter()
        .zip(results)
        .filter_map(|(c, probe)| {
            let version = match probe {
                Probe::Version(v) => v,
                Probe::Failed(e) => {
                    log_once(format!("skipping JS runtime {}: {e}", c.path.display()));
                    return None;
                }
            };
            if !supported(c.name, version.as_deref()) {
                log_once(format!(
                    "skipping JS runtime {} {:?}: version not supported by yt-dlp",
                    c.path.display(),
                    version
                ));
                return None;
            }
            Some(JsRuntimeInfo {
                name: c.name,
                path: c.path.to_string_lossy().into_owned(),
                version,
                managed: c.managed,
            })
        })
        .collect()
}

/// The `--js-runtimes` value for yt-dlp, e.g. `node:C:\Program Files\nodejs\node.exe`.
pub fn ytdlp_arg(rt: &JsRuntimeInfo) -> String {
    let name = match rt.name {
        JsRuntimeName::Deno => "deno",
        JsRuntimeName::Node => "node",
        JsRuntimeName::Bun => "bun",
        JsRuntimeName::Quickjs => "quickjs",
    };
    format!("{name}:{}", rt.path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use JsRuntimeName::*;

    #[test]
    fn minimum_versions() {
        assert!(supported(Deno, Some("2.9.7")));
        assert!(supported(Deno, Some("2.3.0")));
        assert!(!supported(Deno, Some("2.2.15")));
        assert!(!supported(Deno, Some("1.46.3")));
        assert!(supported(Node, Some("22.0.0")));
        assert!(supported(Node, Some("24.15.0")));
        assert!(!supported(Node, Some("20.18.1")));
        assert!(supported(Bun, Some("1.2.11")));
        assert!(supported(Bun, Some("1.3.14")));
        assert!(!supported(Bun, Some("1.2.10")));
        assert!(!supported(Bun, Some("1.4.2")));
        assert!(supported(Quickjs, Some("2024-01-13")));
        assert!(!supported(Quickjs, Some("2021-03-27")));
        assert!(supported(Quickjs, Some("ng-0.5.0")));
        assert!(supported(Node, None));
    }

    #[test]
    fn skipped_runtimes_are_logged_once() {
        let msg = format!("skipping JS runtime test-{}", uuid::Uuid::new_v4());
        assert!(log_once(msg.clone()));
        assert!(!log_once(msg.clone()));
        assert!(log_once(format!("{msg} 2")), "a change logs again");
    }

    #[test]
    fn arg_format() {
        let rt = JsRuntimeInfo {
            name: Quickjs,
            path: "/usr/bin/qjs".into(),
            version: None,
            managed: false,
        };
        assert_eq!(ytdlp_arg(&rt), "quickjs:/usr/bin/qjs");
    }

    /// All of them are in a folder that is not on `PATH`, as that of Homebrew is not for an app
    /// opened from Finder.
    #[test]
    fn runtimes_are_looked_for_where_the_tools_are() {
        let dir = tempfile::tempdir().unwrap();
        let (bin, homebrew) = (dir.path().join("bin"), dir.path().join("homebrew"));
        std::fs::create_dir(&homebrew).unwrap();
        let exes = ["node", "deno", "bun", "qjs"];
        let place = |exe: &str| homebrew.join(crate::paths::exe_name(exe));
        for exe in exes {
            std::fs::write(place(exe), b"").unwrap();
        }
        let found = candidates(&bin, &[&homebrew]);
        let names: Vec<_> = found.iter().map(|c| c.name).collect();
        assert_eq!(names, [Node, Deno, Bun, Quickjs]);
        for (exe, found) in exes.into_iter().zip(&found) {
            // This computer may have some of them, and `PATH` goes first.
            let expected = which::which(exe).unwrap_or_else(|_| place(exe));
            assert_eq!((&found.path, found.managed), (&expected, false));
        }
    }

    #[tokio::test]
    async fn detect_on_empty_bin_dir_never_reports_managed() {
        let dir = tempfile::tempdir().unwrap();
        let found = detect(dir.path()).await;
        assert!(found.iter().all(|r| !r.managed));
        for r in &found {
            assert!(supported(r.name, r.version.as_deref()));
        }
    }
}
