//! Looking at a link, and the queue of downloads.

use super::{blocking, App, Core, Event};
use crate::diagnostics::{elapsed_ms, wire_name, MSG_PROBE};
use crate::model::{CmdResult, CommandError, Job, JobId, PendingJob, ProbeResult};
use std::sync::Arc;
use std::time::Instant;
use tracing::Instrument;

impl Core {
    pub(super) async fn ask_about(&self, url: &str) -> CmdResult<ProbeResult> {
        let tools = self.tools().await;
        // yt-dlp gets a throwaway copy of the jar (deleted when `_jar` drops).
        let (accounts, paths) = (self.accounts(), self.paths());
        let (auth, _jar) = blocking(move || {
            crate::auth::cookies::ephemeral_args(&accounts.args(None), &paths.tmp_dir())
        })
        .await?;
        let settings = self.settings();
        crate::ytdlp::probe::probe(url, &tools, &settings.network, &auth).await
    }
}

impl App {
    /// What there is to download at `url`.
    pub async fn probe(&self, url: &str) -> CmdResult<ProbeResult> {
        let started = Instant::now();
        let result = self
            .core
            .ask_about(url.trim())
            .instrument(tracing::info_span!("probe"))
            .await;
        // The link itself is never logged.
        match &result {
            Ok(_) => tracing::info!(
                duration_ms = elapsed_ms(started),
                outcome = "ok",
                "{MSG_PROBE}"
            ),
            Err(e) => tracing::warn!(
                duration_ms = elapsed_ms(started),
                outcome = "error",
                error_code = %wire_name(&e.code),
                "{MSG_PROBE}"
            ),
        }
        result
    }

    pub async fn remove_job(&self, id: &JobId) -> CmdResult<()> {
        self.jobs.remove(id).await?;
        self.core.shell.emit(Event::JobRemoved(id));
        Ok(())
    }

    pub fn clear_finished(&self) -> Vec<JobId> {
        let ids = self.jobs.clear_finished();
        for id in &ids {
            self.core.shell.emit(Event::JobRemoved(id));
        }
        ids
    }

    /// Holds queued jobs until `at` (RFC 3339) or, with `None`, clears the schedule and starts
    /// them now. Returns the stored schedule (`None` when `at` already passed).
    pub fn schedule(&self, at: Option<&str>) -> CmdResult<Option<String>> {
        let at = match at.map(str::trim).filter(|s| !s.is_empty()) {
            None => None,
            Some(s) => Some(
                chrono::DateTime::parse_from_rfc3339(s)
                    .map_err(|e| CommandError::unknown(format!("invalid time {s:?}: {e}")))?
                    .with_timezone(&chrono::Utc),
            ),
        };
        self.jobs.set_start_at(at);
        Ok(self.scheduled())
    }

    /// When the queue is to start (RFC 3339, UTC), if it waits.
    pub fn scheduled(&self) -> Option<String> {
        let at = self.jobs.start_at()?;
        Some(at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
    }

    /// Downloads a previous session left unfinished, minus the ones already back in the list.
    pub async fn pending(&self) -> CmdResult<Vec<PendingJob>> {
        let active = self.jobs.ids();
        let mut rows = self.left_unfinished().await?;
        rows.retain(|p| !active.contains(&p.id));
        Ok(rows)
    }

    async fn left_unfinished(&self) -> CmdResult<Vec<PendingJob>> {
        let history = Arc::clone(&self.core.history);
        blocking(move || history.pending_list()).await
    }

    /// Goes on with the given downloads, with their id and number: the ones paused in this
    /// session and the ones a previous session left unfinished (of these, the ones that need a
    /// video password or 2FA code are skipped: those secrets were never stored).
    pub async fn resume(&self, ids: &[JobId]) -> CmdResult<Vec<Job>> {
        let mut jobs = self.jobs.unpause(ids);
        if jobs.len() == ids.len() {
            return Ok(jobs);
        }
        let mut rows = self.left_unfinished().await?;
        rows.retain(|p| ids.contains(&p.id));
        jobs.extend(self.jobs.resume(rows).await);
        Ok(jobs)
    }

    /// Forgets unfinished downloads and deletes their partial files in `tmp/<id>`.
    pub async fn discard_pending(&self, ids: Vec<JobId>) -> CmdResult<()> {
        let active = self.jobs.ids();
        let core = Arc::clone(&self.core);
        blocking(move || {
            let tmp = core.paths().tmp_dir();
            for id in ids.iter().filter(|id| !active.contains(*id)) {
                core.history.pending_delete(id)?;
                crate::tmp::discard_tmp(&tmp, id);
            }
            anyhow::Ok(())
        })
        .await
    }
}
