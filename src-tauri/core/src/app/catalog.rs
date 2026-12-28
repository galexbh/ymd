//! The catalog and the files ymd knows.

use super::{blocking, App};
use crate::history::History;
use crate::model::{CmdResult, OpenTarget};
use crate::{separate, transcribe};
use std::path::Path;
use std::sync::Arc;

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

    /// The path behind `target`, from ymd's own records. `None` for an item ymd does not know.
    /// May block (SQLite, disk).
    pub fn path_of(&self, target: &OpenTarget) -> CmdResult<Option<String>> {
        let (paths, history) = (self.core.paths(), &self.core.history);
        let text = |path: &Path| path.to_string_lossy().into_owned();
        Ok(match target {
            OpenTarget::Job { id } => self.jobs.file_of(id),
            OpenTarget::History { id } => history.file_of(*id)?,
            OpenTarget::Transcript { id } => {
                transcribe::text_of(history, *id)?.as_deref().map(text)
            }
            OpenTarget::Separation { id, output, .. } => separate::file_of(history, *id, *output)?
                .as_deref()
                .map(text),
            OpenTarget::BinDir => Some(text(&paths.bin_dir)),
            OpenTarget::DataDir => Some(text(&paths.data_dir)),
        })
    }
}
