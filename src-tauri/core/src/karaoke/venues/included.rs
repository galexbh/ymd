//! The drawings that come with Karaoke: three stages, and the two characters that act in them.
//!
//! They are inside `ymd-karaoke` and not in ymd, so only who sings downloads them. Where each piece is
//! in them is in the window: it goes with the only version of the program that ymd takes.

use super::trial;
use crate::addon::program::Failure;
use crate::karaoke::skins;
use crate::model::IncludedArt;
use std::future::Future;
use std::path::Path;

/// All of them, and the file that the program leaves for each one.
const FILES: [(IncludedArt, &str); 11] = [
    (IncludedArt::TheaterSky, "theater-sky.webp"),
    (IncludedArt::TheaterDrape, "theater-drape.webp"),
    (IncludedArt::TheaterProps, "theater-props.webp"),
    (IncludedArt::PatioSky, "patio-sky.webp"),
    (IncludedArt::PatioDrape, "patio-drape.webp"),
    (IncludedArt::PatioProps, "patio-props.webp"),
    (IncludedArt::TerraceSky, "terrace-sky.webp"),
    (IncludedArt::TerraceDrape, "terrace-drape.webp"),
    (IncludedArt::TerraceProps, "terrace-props.webp"),
    (IncludedArt::Kiri, "kiri.webp"),
    (IncludedArt::Amate, "amate.webp"),
];
/// Bytes of the largest one.
const ART_MAX: u64 = 200_000;

/// All the drawings. They are kept in memory once they were asked for: they weigh 241 KB.
pub struct Included(Vec<(IncludedArt, Vec<u8>)>);

impl Included {
    pub fn get(&self, art: IncludedArt) -> Option<Vec<u8>> {
        let found = self.0.iter().find(|(one, _)| *one == art);
        found.map(|(_, file)| file.clone())
    }
}

/// Leaves all of them in `out`, a folder that is there and has nothing.
pub async fn leave(
    exe: &Path,
    out: &Path,
    limit: impl Future<Output = ()>,
    cancel: impl Future<Output = ()>,
) -> Result<(), Failure> {
    let mut command = crate::process::command(exe);
    command.args(["art", "--protocol", "1", "--out"]).arg(out);
    trial::run(command, limit, &mut None, cancel).await
}

/// What the program left in `out`. May block (disk).
pub fn read(out: &Path) -> Result<Included, Failure> {
    let files = FILES.iter().map(|(art, name)| {
        let file = skins::read(&out.join(name), ART_MAX).ok();
        let file = file.filter(|file| is_webp(file));
        let file = file.ok_or_else(|| trial::failed(&format!("left no {name}")))?;
        Ok((*art, file))
    });
    files.collect::<Result<_, _>>().map(Included)
}

/// Whether it is a whole WebP, by what its header says.
fn is_webp(file: &[u8]) -> bool {
    let (Some(riff), Some(size), Some(webp)) = (file.get(..4), file.get(4..8), file.get(8..12))
    else {
        return false;
    };
    let whole = <[u8; 4]>::try_from(size)
        .ok()
        .and_then(|size| usize::try_from(u32::from_le_bytes(size)).ok())
        .and_then(|size| size.checked_add(8));
    riff == b"RIFF" && webp == b"WEBP" && whole == Some(file.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn webp(what: &[u8]) -> Vec<u8> {
        let size = u32::try_from(what.len() + 4).unwrap();
        [b"RIFF", &size.to_le_bytes()[..], b"WEBP", what].concat()
    }

    #[test]
    fn all_of_them_have_to_be_there_and_whole() {
        let dir = tempfile::tempdir().unwrap();
        for (_, name) in FILES {
            std::fs::write(dir.path().join(name), webp(name.as_bytes())).unwrap();
        }
        let all = read(dir.path()).ok().unwrap();
        for (art, name) in FILES {
            assert_eq!(all.get(art).unwrap(), webp(name.as_bytes()));
        }
        let kiri = dir.path().join("kiri.webp");
        let half = &webp(b"half")[..14];
        for wrong in [&b""[..], b"RIFF", half, b"<svg onload=\"a\"/>"] {
            std::fs::write(&kiri, wrong).unwrap();
            assert!(read(dir.path()).is_err(), "{wrong:?}");
        }
        std::fs::write(&kiri, webp(&vec![0; 200_000])).unwrap();
        assert!(read(dir.path()).is_err());
        std::fs::remove_file(&kiri).unwrap();
        assert!(read(dir.path()).is_err());
    }

    /// The window asks for them by these names, that are also those of the files.
    #[test]
    fn a_drawing_is_called_as_its_file() {
        for (art, name) in FILES {
            let said = serde_json::to_value(art).unwrap();
            assert_eq!(format!("{}.webp", said.as_str().unwrap()), name);
        }
        for other in ["\"theater\"", "\"../kiri\"", "\"Kiri\""] {
            assert!(
                serde_json::from_str::<IncludedArt>(other).is_err(),
                "{other}"
            );
        }
    }
}
