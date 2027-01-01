//! The drawings that come with Karaoke: three stages, and the two characters that act in them.
//!
//! They are inside `ymd-karaoke` and not in ymd, so only who sings downloads them. Where each piece is
//! in them is in the window: it goes with the only version of the program that ymd takes.
//!
//! They are asked for on their own: who sings does not wait for what somebody else is drawing.

use super::skins::program::{self, Desk};
use super::skins::{self, locked, SkinEnv};
use crate::addon::{blocking, SHUTDOWN_LIMIT};
use crate::model::{CmdResult, ErrorCode, IncludedArt, JobId};
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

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

/// The bytes of each one.
struct All(Vec<(IncludedArt, Vec<u8>)>);

impl All {
    fn get(&self, art: IncludedArt) -> Option<Vec<u8>> {
        let found = self.0.iter().find(|(one, _)| *one == art);
        found.map(|(_, file)| file.clone())
    }
}

pub struct Included {
    desk: Desk,
    /// All of them, once one was asked for: they weigh 241 KB.
    all: Mutex<Option<Arc<All>>>,
}

impl Included {
    pub fn new(env: Arc<dyn SkinEnv>) -> Arc<Self> {
        Arc::new(Self {
            desk: Desk::new(env, ErrorCode::KaraokeFailed),
            all: Mutex::default(),
        })
    }

    /// See [`Desk::never_hurry`].
    #[cfg(feature = "test-support")]
    pub fn never_hurry(&self) {
        self.desk.never_hurry();
    }

    /// One of them. The program leaves all of them the first time.
    pub async fn get(&self, art: IncludedArt) -> CmdResult<Vec<u8>> {
        self.desk.program().await?;
        let all = match self.kept() {
            Some(all) => all,
            None => self.take_out().await?,
        };
        all.get(art)
            .ok_or_else(|| program::left(ErrorCode::KaraokeFailed, "other drawings"))
    }

    fn kept(&self) -> Option<Arc<All>> {
        locked(&self.all).clone()
    }

    async fn take_out(&self) -> CmdResult<Arc<All>> {
        let seat = self.desk.sit().await?;
        // Whoever was waited for could be asking for the same.
        if let Some(all) = self.kept() {
            return Ok(all);
        }
        let all = seat.in_a_folder(|out| async {
            seat.leave("art", &out).await?;
            blocking(move || read(&out)).await
        });
        let all = Arc::new(all.await?);
        *locked(&self.all) = Some(Arc::clone(&all));
        Ok(all)
    }

    /// Folders in `tmp/` that are in use.
    pub fn ids(&self) -> HashSet<JobId> {
        self.desk.ids()
    }

    /// Whether the program of Karaoke is at work, so its files have to stay as they are.
    pub fn needs_karaoke(&self) -> bool {
        self.desk.is_busy()
    }

    /// Stops everything and waits, not for long, until nothing is running.
    pub async fn shutdown(&self) {
        self.desk.close();
        let idle = self.desk.idle();
        if tokio::time::timeout(SHUTDOWN_LIMIT, idle).await.is_err() {
            log::warn!("included drawings: closing without waiting any longer");
        }
    }
}

/// What the program left in `out`. May block (disk).
fn read(out: &Path) -> CmdResult<All> {
    let files = FILES.iter().map(|(art, name)| {
        let file = skins::read(&out.join(name), ART_MAX).ok();
        let file = file.filter(|file| is_webp(file));
        let odd = || program::left(ErrorCode::KaraokeFailed, &format!("no {name}"));
        Ok((*art, file.ok_or_else(odd)?))
    });
    files.collect::<Result<_, _>>().map(All)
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
