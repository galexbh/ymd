//! The program of Karaoke: which file ymd takes, and where it ends up. It gets a song ready to be
//! sung and plays it (<https://github.com/Sakuori/ymd-karaoke>).
//!
//! It is pinned, like the [transcriber](super::transcriber). It brings no model: the voice comes
//! from the separator, and what it says from the transcriber.

use super::catalog::{Arch, ArchiveKind, Os, Pin, Platform};
use std::path::PathBuf;

pub const EXE: &str = "ymd-karaoke";
pub const REPO: &str = "Sakuori/ymd-karaoke";
/// The release this version of ymd goes with.
pub const VERSION: &str = "v0.1.0";

/// What there is to sing with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Karaoke {
    Ready(PathBuf),
    /// ymd can install it.
    Missing,
    /// There is none for this system.
    Unavailable,
}

/// What the package of each system is called, its kind, its bytes and its SHA-256. The program has
/// no release yet: until it does there is nothing to take, and ymd offers nothing to install.
fn package(platform: Platform) -> Option<(&'static str, ArchiveKind, u64, &'static str)> {
    match (platform.os, platform.arch) {
        (Os::Windows | Os::Linux | Os::Macos, Arch::X86_64 | Arch::Aarch64) => None,
    }
}

/// The package of the program for `platform`.
pub fn program(platform: Platform) -> Option<(ArchiveKind, Pin)> {
    let (target, kind, bytes, sha256) = package(platform)?;
    let name = format!("{EXE}-{target}");
    let pin = Pin {
        url: format!("https://github.com/{REPO}/releases/download/{VERSION}/{name}").into(),
        name: name.into(),
        bytes,
        sha256: sha256.into(),
    };
    Some((kind, pin))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pin_is_complete() {
        for os in [Os::Windows, Os::Linux, Os::Macos] {
            for arch in [Arch::X86_64, Arch::Aarch64] {
                let Some((_, pin)) = program(Platform { os, arch }) else {
                    continue;
                };
                let hex = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
                assert!(pin.url.starts_with("https://"), "{pin:?}");
                assert!(pin.url.ends_with(&*pin.name), "{pin:?}");
                assert!(pin.bytes > 1_000_000, "{pin:?}");
                assert_eq!(pin.sha256.len(), 64, "{pin:?}");
                assert!(pin.sha256.bytes().all(hex), "{pin:?}");
            }
        }
    }
}
