//! The catalog and the files ymd knows.

use super::{blocking, App, Event};
use crate::history::History;
use crate::model::{CmdResult, CommandError, OpenTarget};
use crate::{separate, transcribe};
use std::path::Path;
use std::sync::Arc;

/// How the system shows what a button opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    /// With the app the person has for it.
    Opened(String),
    /// Picked out in the folder it is in.
    InItsFolder(String),
}

impl App {
    /// Runs a change that takes entries out of the catalog, and stops what was being made
    /// from them.
    pub async fn forget(
        &self,
        change: impl FnOnce(&History) -> anyhow::Result<()> + Send + 'static,
    ) -> CmdResult<()> {
        let core = Arc::clone(&self.core);
        blocking(move || {
            let changed = change(&core.history);
            core.forget_gone();
            changed
        })
        .await
    }

    /// Runs a change of what is in the albums. The songs say which ones they are in, so their list is
    /// another one too.
    pub async fn change_albums(
        &self,
        change: impl FnOnce(&History) -> anyhow::Result<()> + Send + 'static,
    ) -> CmdResult<()> {
        let core = Arc::clone(&self.core);
        blocking(move || change(&core.history)).await?;
        self.core.shell.emit(Event::KaraokeSongs);
        Ok(())
    }

    /// What to show for `target`, from ymd's own records. An error for an item ymd does not know.
    /// May block (SQLite, disk).
    pub fn shown(&self, target: &OpenTarget) -> CmdResult<Shown> {
        let path = self
            .path_of(target)?
            .ok_or_else(|| CommandError::unknown("there is nothing to open for this item"))?;
        Ok(match target {
            OpenTarget::Separation { folder: true, .. }
            | OpenTarget::CaptionedVideo { folder: true, .. } => Shown::InItsFolder(path),
            _ => Shown::Opened(path),
        })
    }

    fn path_of(&self, target: &OpenTarget) -> CmdResult<Option<String>> {
        let (paths, history) = (self.core.paths(), &self.core.history);
        let text = |path: &Path| path.to_string_lossy().into_owned();
        Ok(match target {
            OpenTarget::Job { id } => self.jobs.file_of(id),
            OpenTarget::History { id } => history.file_of(*id)?,
            OpenTarget::Transcript { id } => {
                transcribe::text_of(history, *id)?.as_deref().map(text)
            }
            OpenTarget::CaptionedVideo { id, language, .. } => {
                let made = transcribe::video_of(history, *id, language.as_deref())?;
                made.as_deref().map(text)
            }
            OpenTarget::Separation { id, output, .. } => separate::file_of(history, *id, *output)?
                .as_deref()
                .map(text),
            OpenTarget::BinDir => Some(text(&paths.bin_dir)),
            OpenTarget::DataDir => Some(text(&paths.data_dir)),
        })
    }
}
