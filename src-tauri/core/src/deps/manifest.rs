//! `bin_dir/.ymd-manifest.json`: what ymd installed (tag, revision, verified) per dep, so
//! updates compare release identities instead of guessing from `--version`. Holds nothing
//! secret. Owner: A.

use crate::model::DepId;
use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const FILE_NAME: &str = ".ymd-manifest.json";

/// Serializes read-modify-write cycles across concurrent installs in this process.
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// Release tag (`2026.08.19`, `v2.9.7`, `latest`).
    pub tag: String,
    /// Identity compared for updates (tag, or `tag@<asset upload time>` for rolling tags).
    pub revision: String,
    pub asset: String,
    pub verified: bool,
    pub installed_at: String,
    /// File names written into the bin dir.
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub deps: BTreeMap<String, Entry>,
}

pub fn key(id: DepId) -> &'static str {
    match id {
        DepId::Ytdlp => "ytdlp",
        DepId::Ffmpeg => "ffmpeg",
        DepId::Node => "node",
        DepId::Aria2c => "aria2c",
        DepId::Atomicparsley => "atomicparsley",
        DepId::Transcriber => "transcriber",
        DepId::Translator => "translator",
        DepId::Separator => "separator",
        DepId::Karaoke => "karaoke",
    }
}

pub fn path(bin_dir: &Path) -> PathBuf {
    bin_dir.join(FILE_NAME)
}

/// Where it is written before it takes its place.
fn draft() -> String {
    format!("{FILE_NAME}.tmp")
}

/// Whether the file `name` is the manifest, or one that was being written.
pub fn is_its_file(name: &str) -> bool {
    name == FILE_NAME || name == draft()
}

impl Manifest {
    /// Missing or corrupt manifests read as empty: the binaries themselves are the truth. To
    /// change it, see [`update`].
    pub fn load(bin_dir: &Path) -> Self {
        Self::read(bin_dir).unwrap_or_default()
    }

    /// [`Manifest::load`], for who has to know whether there is one that says something.
    pub fn read(bin_dir: &Path) -> Option<Self> {
        let bytes = std::fs::read(path(bin_dir)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn save(&self, bin_dir: &Path) -> anyhow::Result<()> {
        std::fs::create_dir_all(bin_dir)?;
        let tmp = bin_dir.join(draft());
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        // Or a power cut could leave it empty, and then ymd would not know its own tools.
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path(bin_dir))?;
        Ok(())
    }

    pub fn get(&self, id: DepId) -> Option<&Entry> {
        self.deps.get(key(id))
    }
}

/// The manifest, read in order to change it. One that can't be read right now is an error: saving
/// over it would forget every other tool. A damaged one says nothing, so it starts again.
fn read_to_change(bin_dir: &Path) -> anyhow::Result<Manifest> {
    let file = path(bin_dir);
    let bytes = match std::fs::read(&file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Manifest::default()),
        Err(e) => return Err(e).with_context(|| format!("reading {}", file.display())),
    };
    Ok(serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        log::warn!(
            "tools: {} is damaged, starting a new one: {e}",
            file.display()
        );
        Manifest::default()
    }))
}

/// Load, apply `f`, save — under the process-wide manifest lock.
pub fn update(bin_dir: &Path, f: impl FnOnce(&mut Manifest)) -> anyhow::Result<()> {
    let _guard = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut m = read_to_change(bin_dir)?;
    m.version = 1;
    f(&mut m);
    m.save(bin_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(tag: &str) -> Entry {
        Entry {
            tag: tag.into(),
            revision: tag.into(),
            asset: "yt-dlp.exe".into(),
            verified: true,
            installed_at: "2026-10-09T00:00:00Z".into(),
            files: vec!["yt-dlp.exe".into()],
        }
    }

    #[test]
    fn round_trip_and_update() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Manifest::load(dir.path()), Manifest::default());
        update(dir.path(), |m| {
            m.deps.insert(key(DepId::Ytdlp).into(), entry("2026.08.19"));
        })
        .unwrap();
        update(dir.path(), |m| {
            m.deps.insert(key(DepId::Node).into(), entry("v24.21.0"));
        })
        .unwrap();
        let m = Manifest::load(dir.path());
        assert_eq!(m.version, 1);
        assert_eq!(m.get(DepId::Ytdlp), Some(&entry("2026.08.19")));
        assert_eq!(m.get(DepId::Node).unwrap().tag, "v24.21.0");
        assert_eq!(m.get(DepId::Ffmpeg), None);
        let text = std::fs::read_to_string(path(dir.path())).unwrap();
        assert!(text.contains("\"installedAt\""), "{text}");
    }

    #[test]
    fn one_that_cannot_be_read_is_not_written_over() {
        let dir = tempfile::tempdir().unwrap();
        // Something is there and it isn't a file that can be read.
        std::fs::create_dir(path(dir.path())).unwrap();
        update(dir.path(), |m| {
            m.deps.insert(key(DepId::Node).into(), entry("v24.21.0"));
        })
        .unwrap_err();
        assert!(!dir.path().join(format!("{FILE_NAME}.tmp")).exists());
    }

    #[test]
    fn a_failed_save_leaves_the_one_there_was() {
        let dir = tempfile::tempdir().unwrap();
        let add = |id: DepId, tag: &str| {
            update(dir.path(), |m| {
                m.deps.insert(key(id).into(), entry(tag));
            })
        };
        add(DepId::Ytdlp, "2026.08.19").unwrap();
        // It can't be written: there is a folder with the name it is written under.
        std::fs::create_dir(dir.path().join(format!("{FILE_NAME}.tmp"))).unwrap();
        add(DepId::Node, "v24.21.0").unwrap_err();
        let m = Manifest::load(dir.path());
        assert_eq!(m.get(DepId::Ytdlp), Some(&entry("2026.08.19")));
        assert_eq!(m.get(DepId::Node), None);
    }

    #[test]
    fn corrupt_manifest_reads_empty() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(path(dir.path()), b"{not json").unwrap();
        assert_eq!(Manifest::load(dir.path()), Manifest::default());
    }

    #[test]
    fn keys_match_ipc_tags() {
        for id in DepId::ALL {
            assert_eq!(serde_json::to_value(id).unwrap(), key(id));
        }
    }
}
