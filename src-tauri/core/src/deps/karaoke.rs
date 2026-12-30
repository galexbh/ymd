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
    /// ymd can install it. Also when the one there is goes with another version of ymd: each one brings
    /// orders that the one before does not know.
    Missing,
    /// There is none for this system.
    Unavailable,
}

/// What the package of each system is called, its kind, its bytes and its SHA-256. There is none for
/// macOS: the library of the microphone does not open in some of the versions that ymd supports.
fn package(platform: Platform) -> Option<(&'static str, ArchiveKind, u64, &'static str)> {
    match (platform.os, platform.arch) {
        (Os::Windows, Arch::X86_64) => Some((
            "x86_64-pc-windows-msvc.zip",
            ArchiveKind::Zip,
            1_058_331,
            "e72d64f9c6e04c2dfaab28bd12d68c666067b0f62440d312802bb86b77de9cbe",
        )),
        (Os::Linux, Arch::X86_64) => Some((
            "x86_64-unknown-linux-gnu.tar.gz",
            ArchiveKind::TarGz,
            1_046_859,
            "cebe01f8491ee0692a85cf1a0ac567fd8d99cda6c3ff0a3b1775ef956e4a05d8",
        )),
        (Os::Macos, _) | (Os::Windows | Os::Linux, Arch::Aarch64) => None,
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
                let here = arch == Arch::X86_64 && os != Os::Macos;
                let Some((_, pin)) = program(Platform { os, arch }) else {
                    assert!(!here, "{os:?} {arch:?}");
                    continue;
                };
                assert!(here, "{pin:?}");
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
