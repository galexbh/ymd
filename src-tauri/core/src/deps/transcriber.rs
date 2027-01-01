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
pub const VERSION: &str = "v0.2.0";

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

/// The package of the program for `platform`: the systems ymd itself is published for.
pub fn program(platform: Platform) -> Option<(ArchiveKind, Pin)> {
    let (target, kind, bytes, sha256) = match (platform.os, platform.arch) {
        (Os::Windows, Arch::X86_64) => (
            "x86_64-pc-windows-msvc.zip",
            ArchiveKind::Zip,
            2_839_764,
            "ee5a4a5838af97d3a4c97ad2cdb9072efc31d3cfb1a39131e3b9c7545d2dae0e",
        ),
        (Os::Linux, Arch::X86_64) => (
            "x86_64-unknown-linux-gnu.tar.gz",
            ArchiveKind::TarGz,
            2_462_293,
            "af0b44959a3701348ec134ef47f39cf3f48de1399a27d3976e220256189cfe3f",
        ),
        (Os::Macos, Arch::Aarch64) => (
            "aarch64-apple-darwin.tar.gz",
            ArchiveKind::TarGz,
            2_137_401,
            "ea3c7fb2be22c47847bc6ad1d8f15e14dc138251a809d3048ea1eb502c4e149a",
        ),
        (Os::Macos, Arch::X86_64) => (
            "x86_64-apple-darwin.tar.gz",
            ArchiveKind::TarGz,
            2_317_354,
            "938948165b2f872d1afa2eb7dc0dbc4d09982d6c69a9fbf6ab9d671ff1b11877",
        ),
        (Os::Windows | Os::Linux, Arch::Aarch64) => return None,
    };
    let name = format!("{EXE}-{target}");
    let pin = Pin {
        url: format!("https://github.com/{REPO}/releases/download/{VERSION}/{name}").into(),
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
