//! What of a folder of tools is of ymd, for who removes ymd ([`crate::app::remove_all`]). Here
//! nothing is deleted.
//!
//! The folder of ymd itself only has what ymd put there. One that the person chose can have anything
//! else, such as an ffmpeg of their own, so there only what ymd wrote down counts.

use super::catalog::{self, Platform};
use super::files::{leftover_of, listed};
use super::manifest::{self, Manifest};
use super::{translator, translator_models};
use crate::model::{DepId, UpdateChannel};
use std::io;
use std::path::{Path, PathBuf};

/// Whose the folder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    /// Where ymd puts its tools if nobody says another thing.
    Ymd,
    /// The one the person chose.
    Person,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Owned {
    /// The files and the folders that go whole.
    pub parts: Vec<PathBuf>,
    /// The folders that go if nothing else is left in them, the inner ones first.
    pub folders: Vec<PathBuf>,
    /// Something of ymd can stay, and nothing says whether it is: a folder without its list, or
    /// another place that the person linked.
    pub unknown: bool,
}

/// What ymd has in `folder`. One that is not there has nothing. May block (disk).
pub fn owned(folder: &Path, whose: Whose) -> io::Result<Owned> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries.collect::<io::Result<Vec<_>>>()?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Owned::default()),
        Err(e) => return Err(e),
    };
    // Where a link leads there can be anything else, like in the one that the person chose.
    let whose = if is_link(folder) {
        Whose::Person
    } else {
        whose
    };
    let manifest = Manifest::read(folder);
    let unknown = manifest.is_none() && !entries.is_empty();
    if unknown && whose == Whose::Person {
        return Ok(Owned {
            unknown,
            ..Owned::default()
        });
    }
    let names = names(&manifest.unwrap_or_default(), whose);
    let is_ours = |name: &str| {
        names.iter().any(|ours| ours == name)
            || leftover_of(name, &names).is_some()
            || name.starts_with(".ymd-work-")
            || manifest::is_its_file(name)
    };
    let mut parts: Vec<PathBuf> = entries
        .iter()
        .filter(|entry| is_ours(&entry.file_name().to_string_lossy()))
        .map(std::fs::DirEntry::path)
        .collect();
    let models = translator::models_dir(folder);
    if is_link(&models) {
        parts.push(models);
        return Ok(Owned {
            parts,
            folders: vec![folder.to_path_buf()],
            unknown: true,
        });
    }
    let pairs = translator_models::MODELS.iter();
    let pairs = pairs.map(|(pair, ..)| models.join(pair));
    parts.extend(pairs.filter(|pair| pair.symlink_metadata().is_ok()));
    Ok(Owned {
        parts,
        folders: vec![models, folder.to_path_buf()],
        unknown: false,
    })
}

fn is_link(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|meta| meta.is_symlink())
}

/// The files that ymd may have put in its folder: those it wrote down and, in its own one, every one
/// that it can install.
fn names(manifest: &Manifest, whose: Whose) -> Vec<String> {
    let written = manifest.deps.values().flat_map(|entry| listed(Some(entry)));
    let mut names: Vec<String> = written.collect();
    if whose == Whose::Ymd {
        // Every channel has the same files.
        let repo = catalog::channel_repo(UpdateChannel::Stable);
        for id in DepId::ALL {
            let spec = catalog::spec(id, Platform::current(), repo);
            names.extend(spec.files());
            names.extend(spec.extra.map(|extra| extra.name.to_string()));
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::exe_name;
    use pretty_assertions::assert_eq;

    fn write(folder: &Path, names: &[&str]) {
        for name in names {
            let file = folder.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"x").unwrap();
        }
    }

    fn note(folder: &Path, id: DepId, files: &[String]) {
        manifest::update(folder, |m| {
            let entry = m.deps.entry(manifest::key(id).into()).or_default();
            entry.files = files.to_vec();
        })
        .unwrap();
    }

    fn names_of(folder: &Path, owned: &Owned) -> Vec<String> {
        let name = |part: &PathBuf| {
            let inside = part.strip_prefix(folder).unwrap();
            inside.to_string_lossy().replace('\\', "/")
        };
        let mut names: Vec<String> = owned.parts.iter().map(name).collect();
        names.sort();
        names
    }

    #[test]
    fn a_file_of_somebody_else_stays() {
        let dir = tempfile::tempdir().unwrap();
        let (tool, other) = (exe_name("yt-dlp"), exe_name("ffmpeg"));
        let leftovers = [format!("{tool}.old"), format!("{tool}.part")];
        write(
            dir.path(),
            &[
                &tool,
                &other,
                &leftovers[0],
                &leftovers[1],
                "holidays.mp4",
                "holidays.mp4.part",
                "ymd-translate-models-1/en-es/model.bin",
                "ymd-translate-models-1/notes.txt",
            ],
        );
        std::fs::create_dir(dir.path().join(".ymd-work-node-1")).unwrap();
        note(dir.path(), DepId::Ytdlp, std::slice::from_ref(&tool));

        let found = owned(dir.path(), Whose::Person).unwrap();
        let ours = [
            ".ymd-manifest.json",
            ".ymd-work-node-1",
            "ymd-translate-models-1/en-es",
            &tool,
            &leftovers[0],
            &leftovers[1],
        ];
        assert_eq!(names_of(dir.path(), &found), ours);
        assert!(!found.unknown);

        // In the one of ymd, its ffmpeg is of ymd too.
        let found = owned(dir.path(), Whose::Ymd).unwrap();
        let found = names_of(dir.path(), &found);
        assert!(found.contains(&other), "{found:?}");
        assert!(!found.iter().any(|name| name.contains("holidays")));
    }

    #[test]
    fn without_the_list_nothing_goes() {
        let dir = tempfile::tempdir().unwrap();
        let tool = exe_name("yt-dlp");
        write(dir.path(), &[&tool]);
        let found = owned(dir.path(), Whose::Person).unwrap();
        assert!(found.unknown && found.parts.is_empty() && found.folders.is_empty());

        // One that says nothing is as good as none.
        write(dir.path(), &[manifest::FILE_NAME]);
        let found = owned(dir.path(), Whose::Person).unwrap();
        assert!(found.unknown && found.parts.is_empty());

        // The one of ymd is known without it.
        let found = owned(dir.path(), Whose::Ymd).unwrap();
        assert_eq!(names_of(dir.path(), &found), [manifest::FILE_NAME, &tool]);
    }

    #[test]
    fn a_folder_that_is_not_there_has_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone");
        for whose in [Whose::Ymd, Whose::Person] {
            assert_eq!(owned(&gone, whose).unwrap(), Owned::default());
        }
        // Nor does an empty one have anything to tell.
        assert!(!owned(dir.path(), Whose::Person).unwrap().unknown);
    }

    #[test]
    fn a_path_in_the_list_leads_nowhere() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("bin");
        write(dir.path(), &["outside.txt", "bin/inside.txt"]);
        let bad = ["../outside.txt", "inside/../inside.txt", ".."].map(String::from);
        note(&folder, DepId::Node, &bad);
        let found = owned(&folder, Whose::Person).unwrap();
        assert_eq!(names_of(&folder, &found), [manifest::FILE_NAME]);
    }

    #[test]
    fn what_is_asked_for_later_is_of_ymd_too() {
        let extra = DepId::ALL.into_iter().find_map(|id| {
            let repo = catalog::channel_repo(UpdateChannel::Stable);
            catalog::spec(id, Platform::current(), repo).extra
        });
        let Some(extra) = extra else { return };
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), &[&*extra.name]);
        let found = owned(dir.path(), Whose::Ymd).unwrap();
        assert_eq!(names_of(dir.path(), &found), [&*extra.name]);
    }
}
