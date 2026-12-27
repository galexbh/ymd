//! The separator: which files ymd takes, and where they end up. It is two programs that come together
//! (<https://github.com/galexbh/ymd-separate>) and two models that other people made.
//!
//! All of them are pinned, like those of the [transcriber](super::transcriber). The large model
//! needs a graphics card, so it is only downloaded when a person asks for the quality it gives.

use super::catalog::{Arch, ArchiveKind, Os, Pin, Platform};
use std::path::PathBuf;

pub const EXE: &str = "ymd-separate";
/// What works with the large model. The other one runs it.
pub const GPU_EXE: &str = "ymd-separate-gpu";
pub const REPO: &str = "galexbh/ymd-separate";
/// The release of the programs this version of ymd goes with, and the one of the models.
pub const VERSION: &str = "v0.1.0";
const MODELS_VERSION: &str = "models-1";

/// What there is to separate with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Separator {
    Ready(Engine),
    /// ymd can install it.
    Missing,
    /// There is none for this system.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Engine {
    pub exe: PathBuf,
    pub fast: PathBuf,
    /// The large model, if it is there.
    pub best: Option<PathBuf>,
}

/// The package of the programs for `platform`: the systems ymd itself is published for.
pub fn program(platform: Platform) -> Option<(ArchiveKind, Pin)> {
    let (target, kind, bytes, sha256) = match (platform.os, platform.arch) {
        (Os::Windows, Arch::X86_64) => (
            "x86_64-pc-windows-msvc.zip",
            ArchiveKind::Zip,
            24_142_158,
            "a037f886c9c381f99fd8d73add61997045d38d342644b0d52e836446a4afcf26",
        ),
        (Os::Linux, Arch::X86_64) => (
            "x86_64-unknown-linux-gnu.tar.gz",
            ArchiveKind::TarGz,
            26_214_298,
            "5c4f9aa2523778564fb30fabc3ddc554674839c8fe01743b0e9957121adf11cc",
        ),
        (Os::Macos, Arch::Aarch64) => (
            "aarch64-apple-darwin.tar.gz",
            ArchiveKind::TarGz,
            2_730_613,
            "55893ba827a276b7fb7bcb12e4a49b25ed77c90b6b11bacc0dfebd799883682c",
        ),
        (Os::Macos, Arch::X86_64) => (
            "x86_64-apple-darwin.tar.gz",
            ArchiveKind::TarGz,
            3_014_034,
            "f36bd078953f1228ca6c368a1ef4cc8b514058650743e890c1bd85be905b19aa",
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

/// MDX-Net, by KUIELab.
pub fn fast_model() -> Pin {
    model(
        "kuielab-vocals.onnx",
        29_703_204,
        "daba83c2ee1afee9139766ad64c9b6808d6b6f092fff04bed3338be50baac721",
    )
}

/// Mel-Band RoFormer, by Kimberley Jensen.
pub fn best_model() -> Pin {
    model(
        "kim-vocals-q8_0.gguf",
        251_707_680,
        "4c2955171163d92e68dc3c40a71946fd1d75b56331ad6e14027df04771aa6b3d",
    )
}

fn model(name: &'static str, bytes: u64, sha256: &'static str) -> Pin {
    Pin {
        url: format!("https://github.com/{REPO}/releases/download/{MODELS_VERSION}/{name}").into(),
        name: name.into(),
        bytes,
        sha256: sha256.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pin_is_complete() {
        let systems = [
            (Os::Windows, Arch::X86_64),
            (Os::Linux, Arch::X86_64),
            (Os::Macos, Arch::Aarch64),
            (Os::Macos, Arch::X86_64),
        ];
        let programs = systems.map(|(os, arch)| program(Platform { os, arch }).unwrap().1);
        for pin in programs.into_iter().chain([fast_model(), best_model()]) {
            let hex = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
            assert!(pin.url.starts_with("https://"), "{pin:?}");
            assert!(pin.url.ends_with(&*pin.name), "{pin:?}");
            assert!(pin.bytes > 1_000_000, "{pin:?}");
            assert_eq!(pin.sha256.len(), 64, "{pin:?}");
            assert!(pin.sha256.bytes().all(hex), "{pin:?}");
        }
        let arm = Platform {
            os: Os::Linux,
            arch: Arch::Aarch64,
        };
        assert_eq!(program(arm), None);
    }
}
