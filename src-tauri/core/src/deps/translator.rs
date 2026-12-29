//! The translator: which files ymd takes, and where they end up. It is a program of its own
//! (<https://github.com/Sakuori/ymd-translate>) and a model for each direction between English and
//! another language, which are those of Firefox. Any other two languages go through English.
//!
//! All of them are pinned, like those of the [transcriber](super::transcriber). A model is only
//! downloaded when something needs it.

use super::catalog::{Arch, ArchiveKind, Os, Pin, Platform};
use super::translator_models::MODELS;
use std::path::{Path, PathBuf};

pub const EXE: &str = "ymd-translate";
pub const REPO: &str = "Sakuori/ymd-translate";
/// The release of the program this version of ymd goes with, and the one of the models.
const VERSION: &str = "v0.1.1";
/// 0.1.1 only changes something in Windows, and has no package for macOS.
const MACOS_VERSION: &str = "v0.1.0";
const MODELS_VERSION: &str = "models-1";

/// Every model translates to or from this language.
const PIVOT: &str = "en";

/// What there is to translate with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Translator {
    Ready(Engine),
    /// ymd can install it.
    Missing,
    /// There is none for this system.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Engine {
    pub exe: PathBuf,
    /// Folder with a folder for each model, such as `en-es`.
    pub models: PathBuf,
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
            369_453,
            "daf6110ba036afd34af0ef02b35a0936f53fd4f8d218f4f3bd1c7b7a22ebc7be",
        ),
        (Os::Linux, Arch::X86_64) => (
            "x86_64-unknown-linux-gnu.tar.gz",
            ArchiveKind::TarGz,
            412_334,
            "1a44c162c6d8717400330d251b840f312f2d203816bd94ca646756f9bc567d52",
        ),
        (Os::Macos, Arch::Aarch64) => (
            "aarch64-apple-darwin.tar.gz",
            ArchiveKind::TarGz,
            369_316,
            "0dafaf5dd1d685211b3c97c04002f4c8a03ead0ffb64843378c5a00225160695",
        ),
        (Os::Macos, Arch::X86_64) => (
            "x86_64-apple-darwin.tar.gz",
            ArchiveKind::TarGz,
            388_159,
            "5209aefd7f9e59e9555987f7afaf8b4a729a6e36965fc16b573e9b0053ebfafc",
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

/// The package of the model that translates `pair`, such as `en-es`.
pub fn model(pair: &str) -> Option<Pin> {
    let (_, bytes, sha256) = MODELS.iter().find(|(known, ..)| *known == pair)?;
    let name = format!("{pair}.tar.gz");
    Some(Pin {
        url: format!("https://github.com/{REPO}/releases/download/{MODELS_VERSION}/{name}").into(),
        name: name.into(),
        bytes: *bytes,
        sha256: (*sha256).into(),
    })
}

/// The files in the package of a model. Chinese and Japanese have words of their own.
pub fn files(pair: &str) -> Vec<String> {
    let own = matches!(pair, "en-ja" | "en-zh").then_some("target.spm");
    // The last one says whose they are.
    let files = ["model.bin", "words.bin", "source.spm", "README.txt"];
    files.into_iter().chain(own).map(str::to_string).collect()
}

/// Where the models go. The name says which ones they are, so those of another version of ymd are
/// never taken for them.
pub fn models_dir(bin_dir: &Path) -> PathBuf {
    bin_dir.join(format!("{EXE}-{MODELS_VERSION}"))
}

/// The models that are there, in order. They are put there whole.
pub fn installed(models: &Path) -> Vec<String> {
    let pairs = MODELS.iter().map(|(pair, ..)| *pair);
    let there = |pair: &&str| models.join(pair).join("model.bin").is_file();
    pairs.filter(there).map(str::to_string).collect()
}

/// Whether there is a model with this name.
fn has(pair: &str) -> bool {
    MODELS.iter().any(|(known, ..)| *known == pair)
}

/// Whether it translates a language, given as `es`.
pub fn knows(language: &str) -> bool {
    language == PIVOT || has(&format!("{PIVOT}-{language}"))
}

/// The languages it knows.
pub fn languages() -> impl Iterator<Item = &'static str> {
    let others = MODELS
        .iter()
        .filter_map(|(pair, ..)| pair.strip_prefix("en-"));
    std::iter::once(PIVOT).chain(others)
}

/// The models between two languages it knows.
pub fn route(from: &str, to: &str) -> Vec<String> {
    let pair = |from: &str, to: &str| format!("{from}-{to}");
    if from == PIVOT || to == PIVOT {
        vec![pair(from, to)]
    } else {
        vec![pair(from, PIVOT), pair(PIVOT, to)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_complete(pin: &Pin) -> bool {
        let hex = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
        pin.url.starts_with("https://")
            && pin.url.ends_with(&*pin.name)
            && pin.bytes > 100_000
            && pin.sha256.len() == 64
            && pin.sha256.bytes().all(hex)
    }

    #[test]
    fn every_pin_is_complete() {
        for (os, arch) in [
            (Os::Windows, Arch::X86_64),
            (Os::Linux, Arch::X86_64),
            (Os::Macos, Arch::Aarch64),
            (Os::Macos, Arch::X86_64),
        ] {
            let (_, pin) = program(Platform { os, arch }).unwrap();
            assert!(is_complete(&pin), "{pin:?}");
        }
        for (pair, ..) in MODELS {
            let pin = model(pair).unwrap();
            assert!(is_complete(&pin), "{pin:?}");
        }
    }

    #[test]
    fn every_language_goes_both_ways() {
        assert_eq!(languages().count(), 37);
        for language in languages().skip(1) {
            assert!(has(&format!("{language}-en")), "{language}");
        }
        assert!(knows("en") && knows("es") && !knows("mt") && !knows("../en"));
        assert_eq!(route("en", "es"), ["en-es"]);
        assert_eq!(route("fr", "es"), ["fr-en", "en-es"]);
        assert_eq!(model("../en"), None);
    }
}
