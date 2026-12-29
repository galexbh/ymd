//! The transcriber: which files ymd takes, and where they end up. It is a program of its own
//! (<https://github.com/Sakuori/ymd-transcribe>) and a speech model that somebody else publishes.
//!
//! Both are pinned: ymd carries their size and their SHA-256, because a checksum published next
//! to a file only proves that the two arrived together. So a new version of either one comes with
//! a new version of ymd, and looking for updates needs no network.

use super::catalog::{Arch, ArchiveKind, Os, Pin, Platform};
use std::path::PathBuf;

pub const EXE: &str = "ymd-transcribe";
pub const REPO: &str = "Sakuori/ymd-transcribe";
/// The release this version of ymd goes with.
const VERSION: &str = "v0.1.1";
/// 0.1.1 only changes something in Windows, and has no package for macOS.
const MACOS_VERSION: &str = "v0.1.0";

/// What there is to transcribe with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transcriber {
    Ready(Engine),
    /// ymd can install it.
    Missing,
    /// There is none for this system.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Engine {
    pub exe: PathBuf,
    pub model: PathBuf,
}

pub fn version(platform: Platform) -> &'static str {
    match platform.os {
        Os::Windows | Os::Linux => VERSION,
        Os::Macos => MACOS_VERSION,
    }
}

/// The package of the program for `platform`: the systems ymd itself is published for.
pub fn program(platform: Platform) -> Option<(ArchiveKind, Pin)> {
    let (target, kind, bytes, sha256) = match (platform.os, platform.arch) {
        (Os::Windows, Arch::X86_64) => (
            "x86_64-pc-windows-msvc.zip",
            ArchiveKind::Zip,
            2_754_931,
            "da9c3a27dfdef0cd3bffa37d40eac7059100e94ad046836983174df6c1ef6dbe",
        ),
        (Os::Linux, Arch::X86_64) => (
            "x86_64-unknown-linux-gnu.tar.gz",
            ArchiveKind::TarGz,
            2_381_634,
            "85a34df63409a627b04e1b32455aaf4f5a903e1437a352255ad88a56c05a10aa",
        ),
        (Os::Macos, Arch::Aarch64) => (
            "aarch64-apple-darwin.tar.gz",
            ArchiveKind::TarGz,
            2_087_321,
            "ed2d44340580a0a3f32ef4b32d7a3877cf30ea825df60495583aad07c7a57140",
        ),
        (Os::Macos, Arch::X86_64) => (
            "x86_64-apple-darwin.tar.gz",
            ArchiveKind::TarGz,
            2_227_393,
            "7c368046de563a4fbfdb68e0ae03512317f4a8531e5ffea67934fde66e82ddf7",
        ),
        (Os::Windows | Os::Linux, Arch::Aarch64) => return None,
    };
    let (name, version) = (format!("{EXE}-{target}"), version(platform));
    let pin = Pin {
        url: format!("https://github.com/{REPO}/releases/download/{version}/{name}").into(),
        name: name.into(),
        bytes,
        sha256: sha256.into(),
    };
    Some((kind, pin))
}

/// Parakeet Ultra, by Moondream on top of a model by NVIDIA (CC BY 4.0), as converted for
/// transcribe.cpp. The commit is part of the address, so what it leads to does not change.
pub fn model() -> Pin {
    let name = "parakeet-ultra-Q8_0.gguf";
    let commit = "a1539be1b849ea7463b88343e5277b373d0c4ea9";
    Pin {
        name: name.into(),
        url: format!(
            "https://huggingface.co/handy-computer/parakeet-ultra-gguf/resolve/{commit}/{name}"
        )
        .into(),
        bytes: 740_363_168,
        sha256: "007a59761e9258779f189df396b50d12b83bb5b79e66df4b955c230d2f2a0a59".into(),
    }
}

/// Whether the model knows a language, given as `es`. Any other comes out as nonsense.
pub fn speaks(language: &str) -> bool {
    const LANGUAGES: [&str; 25] = [
        "bg", "cs", "da", "de", "el", "en", "es", "et", "fi", "fr", "hr", "hu", "it", "lt", "lv",
        "mt", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sv", "uk",
    ];
    LANGUAGES.contains(&language)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pin_is_complete() {
        let platforms = [
            (Os::Windows, Arch::X86_64),
            (Os::Linux, Arch::X86_64),
            (Os::Macos, Arch::Aarch64),
            (Os::Macos, Arch::X86_64),
        ];
        let programs = platforms.map(|(os, arch)| program(Platform { os, arch }).unwrap().1);
        for pin in programs.iter().chain([&model()]) {
            assert!(pin.url.starts_with("https://"), "{pin:?}");
            assert!(pin.url.ends_with(&*pin.name), "{pin:?}");
            assert!(pin.bytes > 1_000_000, "{pin:?}");
            let hex = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
            assert!(
                pin.sha256.len() == 64 && pin.sha256.bytes().all(hex),
                "{pin:?}"
            );
        }
        let arm = Platform {
            os: Os::Windows,
            arch: Arch::Aarch64,
        };
        assert_eq!(program(arm), None);
    }
}
