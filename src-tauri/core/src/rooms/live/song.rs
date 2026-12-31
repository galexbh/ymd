//! The own copy of the song of the room: whether it is there and it is the same recording, and getting
//! it when somebody asks for it. Nothing is downloaded by itself.

use super::{Live, RunId};
use crate::addon::blocking;
use crate::history::songs::Lyrics;
use crate::karaoke::library;
use crate::karaoke::prepare::Given;
use crate::model::{
    CmdResult, CommandError, ErrorCode, Job, JobError, JobId, JobStage, KaraokePrep, KaraokeStage,
    LyricsSource, RoomCopy, RoomSheet,
};
use crate::rooms::copies::{self, Found, Offer};
use crate::rooms::match_up::match_up;
use crate::rooms::parts::Parts;
use crate::rooms::say::Chosen;
use crate::rooms::sheet::Sheet;
use crate::rooms::wrong;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Something of what getting the song takes changed.
pub enum Work {
    Download(Box<Job>),
    Prep(KaraokePrep),
}

/// The song is being downloaded or prepared.
pub(super) struct Getting {
    /// Which song of the room.
    pub number: u32,
    /// Where it is in the catalog, once it is there.
    item: Option<i64>,
    progress: Option<f64>,
    works: mpsc::UnboundedSender<Work>,
}

/// Why the song did not come.
enum Missed {
    /// Somebody stopped it, or the room has another song.
    Canceled,
    Failed(JobError),
}

impl From<CommandError> for Missed {
    fn from(error: CommandError) -> Self {
        let CommandError { code, detail } = error;
        Self::Failed(JobError { code, detail })
    }
}

fn other_version() -> CommandError {
    let why = "it is not the same recording as that of the host";
    CommandError::new(ErrorCode::RoomOtherVersion, why)
}

impl Live {
    /// Every part of the song came: they are read where it may block, unless there is another one
    /// already.
    pub(super) async fn unpacks(self: &Arc<Self>, song: u32, parts: Parts, ms: u64) {
        let now = self.lock().state.song().map(|(number, ..)| number);
        if now != Some(song) {
            return;
        }
        let read = move || parts.whole().and_then(|text| Sheet::read(&text, ms));
        // Without an answer, it is as if it made no sense.
        let sheet = tokio::task::spawn_blocking(read).await.ok().flatten();
        self.happens(|state| state.unpacked(song, sheet));
    }

    /// How the own copy of a song is, for everybody.
    fn copy_is(
        self: &Arc<Self>,
        number: u32,
        copy: RoomCopy,
        item_id: Option<i64>,
        error: Option<JobError>,
    ) {
        self.happens(|state| state.copy(number, copy, item_id, error));
    }

    /// Looks for the own copy, and whether it is the same song.
    pub(super) async fn looks(self: &Arc<Self>) {
        let (number, chosen, sheet, first, had) = {
            let inner = self.lock();
            let song = inner.state.song();
            let Some((number, chosen, Some(sheet))) = song else {
                return;
            };
            let sheet = Arc::clone(sheet);
            (number, chosen.clone(), sheet, inner.chosen, inner.own())
        };
        let me = Arc::clone(self);
        let found = blocking(move || {
            let (history, songs) = (me.env.history(), me.env.songs_dir());
            let items = copies::candidates(history, &chosen, first)?;
            if items.is_empty() {
                return Ok(Found::Missing(copies::in_catalog(history, &chosen)?));
            }
            if had.is_none() {
                me.copy_is(number, RoomCopy::Checking, None, None);
            }
            copies::compare(history, &songs, &items, &sheet)
        });
        let found = found.await.unwrap_or_else(|e| {
            log::warn!("rooms: cannot look for the song: {:?}", e.code);
            Found::Missing(None)
        });
        // Nothing here fails.
        let _ = self.change(|inner| {
            if inner.state.song().is_none_or(|(now, ..)| now != number) {
                return Ok(((), Vec::new()));
            }
            inner.own = match found {
                Found::Ready(own) => Some((number, own)),
                Found::Missing(_) | Found::Other(_) => None,
            };
            let shown = inner.state.room().song.as_ref();
            let before = shown.map(|song| (song.item_id, song.error.clone()));
            // What went wrong was with the entry of then, if there was one.
            let error = |now| before.clone().filter(|(item, _)| *item == now)?.1;
            let (copy, item, error) = match (found, &inner.getting) {
                (Found::Ready(own), _) => (RoomCopy::Ready, Some(own.item_id), None),
                (_, Some(getting)) => {
                    let progress = getting.progress;
                    (RoomCopy::Preparing { progress }, getting.item, None)
                }
                (Found::Other(item), None) => (RoomCopy::Other, Some(item), error(Some(item))),
                (Found::Missing(item), None) => {
                    let error = error(item);
                    // It was prepared once, and nothing of it was kept.
                    let other = |e: &JobError| e.code == ErrorCode::RoomOtherVersion;
                    let copy = if error.as_ref().is_some_and(other) {
                        RoomCopy::Other
                    } else {
                        RoomCopy::Missing
                    };
                    (copy, item, error)
                }
            };
            Ok(((), inner.state.copy(number, copy, item, error)))
        });
    }

    /// The host chooses another song, or none.
    pub fn choose(self: &Arc<Self>, item: Option<i64>, offer: Option<Offer>) -> CmdResult<()> {
        self.change(|inner| {
            let offer = offer.map(|offer| (offer.chosen, offer.sheet, offer.texts));
            let to_do = inner.state.choose(offer)?;
            inner.chosen = item;
            Ok(((), to_do))
        })
    }

    /// What the song is sung with, in the places of the own copy if there is one. May take a while.
    pub fn sheet(&self) -> CmdResult<RoomSheet> {
        let (own, sheet) = {
            let inner = self.lock();
            let sheet = inner.state.song().and_then(|(.., sheet)| sheet.cloned());
            (inner.own(), sheet)
        };
        let sheet = sheet.ok_or_else(|| wrong("the song is not here yet"))?;
        let (later, ms) = own.map_or((0, sheet.ms), |own| (own.later, own.ms));
        let (lines, melody) = sheet.moved(later, ms);
        Ok(RoomSheet {
            ms,
            marks: sheet.marks,
            notes: melody.drawn(&lines, sheet.marks),
            lines,
        })
    }

    // ───────────── Getting it ─────────────

    /// Downloads the song and prepares it, or only what is missing of that. How it goes is told in
    /// the room.
    pub fn get_song(self: &Arc<Self>) -> CmdResult<()> {
        let (works, heard) = mpsc::unbounded_channel();
        let (number, chosen, sheet) = self.change(|inner| {
            let (number, chosen, sheet) = match inner.state.song() {
                Some((number, chosen, Some(sheet))) => (number, chosen.clone(), sheet.clone()),
                _ => return Err(wrong("the song is not here yet")),
            };
            if inner.getting.is_some() {
                return Err(wrong("it is already on its way"));
            }
            match inner.copy_now() {
                RoomCopy::Missing => {}
                RoomCopy::Other => return Err(other_version()),
                _ => return Err(wrong("there is a copy already")),
            }
            inner.getting = Some(Getting {
                number,
                item: None,
                progress: None,
                works,
            });
            let copy = RoomCopy::Preparing { progress: None };
            let to_do = inner.state.copy(number, copy, None, None);
            Ok(((number, chosen, sheet), to_do))
        })?;
        let me = Arc::clone(self);
        tokio::spawn(async move {
            let ended = tokio::select! {
                () = me.ended() => return,
                ended = me.gets(number, chosen, sheet, heard) => ended,
            };
            let is_here = ended.is_ok();
            // Nothing here fails.
            let _ = me.change(|inner| {
                let getting = &mut inner.getting;
                let Some(getting) = getting.take_if(|now| now.number == number) else {
                    return Ok(((), Vec::new()));
                };
                let (copy, error) = match ended {
                    Ok(()) => (RoomCopy::Checking, None),
                    Err(Missed::Canceled) => (RoomCopy::Missing, None),
                    Err(Missed::Failed(e)) if e.code == ErrorCode::RoomOtherVersion => {
                        (RoomCopy::Other, Some(e))
                    }
                    Err(Missed::Failed(e)) => (RoomCopy::Missing, Some(e)),
                };
                Ok(((), inner.state.copy(number, copy, getting.item, error)))
            });
            if is_here {
                me.look.put(());
            }
        });
        Ok(())
    }

    /// Something was downloaded or prepared a little more. It can be of anything.
    pub fn works(&self, work: impl FnOnce() -> Work) {
        if let Some(getting) = &self.lock().getting {
            // Nobody waits for it once it is over.
            let _ = getting.works.send(work());
        }
    }

    async fn gets(
        self: &Arc<Self>,
        number: u32,
        chosen: Chosen,
        sheet: Arc<Sheet>,
        mut works: mpsc::UnboundedReceiver<Work>,
    ) -> Result<(), Missed> {
        let me = Arc::clone(self);
        let wanted = chosen.clone();
        let item = blocking(move || copies::in_catalog(me.env.history(), &wanted)).await?;
        let item_id = match item {
            Some(item_id) => item_id,
            None => {
                let url = copies::address(&chosen)?;
                let job = self.env.download(&url).await?;
                let seq = self.downloaded(number, job, &mut works).await?;
                let me = Arc::clone(self);
                blocking(move || copies::saved(me.env.history(), seq, &chosen)).await?
            }
        };
        self.advances(number, Some(item_id), None);
        let given = Given::new(move |folder, total| {
            let pulse = library::pulse(folder)?;
            let later = match_up(&sheet.loudness, &pulse.loudness).ok_or_else(other_version)?;
            Ok(Lyrics {
                source: LyricsSource::Room,
                marks: sheet.marks,
                reviewed: false,
                lines: sheet.moved(later, total).0,
            })
        });
        let prep = self.karaoke.prepare_with(item_id, given).await?;
        self.prepared(number, prep.run_id, &mut works).await
    }

    /// Waits until the download is over, and gives its number.
    async fn downloaded(
        self: &Arc<Self>,
        number: u32,
        id: JobId,
        works: &mut mpsc::UnboundedReceiver<Work>,
    ) -> Result<u64, Missed> {
        while let Some(work) = works.recv().await {
            let Work::Download(job) = work else {
                continue;
            };
            if job.id != id {
                continue;
            }
            match job.stage {
                JobStage::Done => return Ok(job.seq),
                JobStage::Canceled => return Err(Missed::Canceled),
                JobStage::Error => {
                    let unknown = || wrong("it could not be downloaded").into();
                    return Err(job.error.map_or_else(unknown, Missed::Failed));
                }
                _ => self.advances(number, None, Some(job.progress)),
            }
        }
        Err(Missed::Canceled)
    }

    async fn prepared(
        self: &Arc<Self>,
        number: u32,
        run_id: RunId,
        works: &mut mpsc::UnboundedReceiver<Work>,
    ) -> Result<(), Missed> {
        while let Some(work) = works.recv().await {
            let Work::Prep(prep) = work else {
                continue;
            };
            if prep.run_id != run_id {
                continue;
            }
            match prep.stage {
                KaraokeStage::Done => return Ok(()),
                KaraokeStage::Canceled => return Err(Missed::Canceled),
                KaraokeStage::Error => {
                    let unknown = || wrong("it could not be prepared").into();
                    return Err(prep.error.map_or_else(unknown, Missed::Failed));
                }
                _ => self.advances(number, None, prep.progress),
            }
        }
        Err(Missed::Canceled)
    }

    /// How it goes, and where the song is once it is known.
    fn advances(self: &Arc<Self>, number: u32, item: Option<i64>, progress: Option<f64>) {
        // Nothing here fails.
        let _ = self.change(|inner| {
            let getting = inner.getting.as_mut();
            let Some(getting) = getting.filter(|getting| getting.number == number) else {
                return Ok(((), Vec::new()));
            };
            getting.item = item.or(getting.item);
            getting.progress = progress;
            let copy = RoomCopy::Preparing { progress };
            Ok(((), inner.state.copy(number, copy, getting.item, None)))
        });
    }
}

impl super::Inner {
    fn copy_now(&self) -> RoomCopy {
        let room = self.state.room();
        let me = room
            .people
            .iter()
            .find(|person| person.id == u16::from(room.me));
        me.map_or(RoomCopy::Missing, |me| me.copy)
    }
}
