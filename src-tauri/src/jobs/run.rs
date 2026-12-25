//! One download, from the free slot to its end: the yt-dlp process, its output and what it
//! leaves behind.

use super::output::read_lines;
use super::tmp::{job_dir, remove_dir_retrying};
use super::{blocking, now, JobManager, EMIT_INTERVAL, STDERR_TAIL};
use crate::diagnostics::{elapsed_ms, kind_name, stage_name, wire_name, MSG_JOB, MSG_STAGE};
use crate::model::{ErrorCode, JobError, JobId, JobStage, Preset};
use crate::process;
use crate::ytdlp::progress::{self, Event, SavedFile};
use crate::ytdlp::{args, errors};
use futures_util::FutureExt;
use std::collections::VecDeque;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::mpsc;
use tracing::Instrument;

enum Outcome {
    Done,
    Canceled,
    Failed(JobError),
}

impl JobManager {
    pub(super) async fn run(self: Arc<Self>, id: JobId) {
        let span = {
            let g = self.lock();
            let (preset, kind) = g
                .jobs
                .get(&id)
                .map(|e| (e.job.preset_id.as_str(), kind_name(e.job.kind)))
                .unwrap_or_default();
            tracing::info_span!("job", id = %id, preset, kind)
        };
        async move {
            // Frees the slot (and fails the job) even if something below panics.
            let _guard = RunGuard {
                mgr: self.clone(),
                id,
            };
            tracing::info!("job started");
            let outcome = AssertUnwindSafe(self.execute(&id))
                .catch_unwind()
                .await
                .unwrap_or_else(|panic| Outcome::Failed(panic_error(panic.as_ref())));
            // Interrupted by ymd quitting: keep `tmp/<id>` (the `.part` files) and the pending row.
            let keep = self.is_exiting() && !matches!(outcome, Outcome::Done);
            if !keep {
                let dir = job_dir(&self.env.tmp_dir(), &id);
                if !remove_dir_retrying(&dir).await {
                    self.lock().leftovers.push(dir);
                }
            }
            let me = Arc::clone(&self);
            let finished = blocking(move || me.finish(&id, outcome, keep));
            if let Err(panic) = AssertUnwindSafe(finished).catch_unwind().await {
                tracing::error!(detail = %panic_error(panic.as_ref()).detail, "job finish failed");
            }
        }
        .instrument(span)
        .await
    }

    async fn execute(&self, id: &JobId) -> Outcome {
        let (req, output_dir, cancel) = {
            let g = self.lock();
            let Some(e) = g.jobs.get(id) else {
                return Outcome::Canceled;
            };
            if e.cancel_requested {
                return Outcome::Canceled;
            }
            (
                Arc::clone(&e.req),
                PathBuf::from(&e.job.output_dir),
                Arc::clone(&e.cancel),
            )
        };
        let settings = self.env.settings();
        let Some(preset) = settings.presets.iter().find(|p| p.id == req.preset_id) else {
            return Outcome::Failed(JobError {
                code: ErrorCode::Unknown,
                detail: format!("unknown preset: {}", req.preset_id),
            });
        };
        let tools = self.env.tools().await;
        let Some(ytdlp) = tools.ytdlp.as_deref() else {
            return Outcome::Failed(JobError {
                code: ErrorCode::BinaryMissing,
                detail: "yt-dlp is not installed".into(),
            });
        };
        let tmp_dir = job_dir(&self.env.tmp_dir(), id);
        for dir in [&tmp_dir, &output_dir] {
            if let Err(e) = tokio::fs::create_dir_all(dir).await {
                return Outcome::Failed(io_job_error(&e, dir));
            }
        }
        let archive_file = settings
            .use_download_archive
            .then(|| self.env.archive_file());
        // yt-dlp rewrites the `--cookies` jar on exit: give it a copy inside the job's tmp dir
        // (removed with it) so it never clobbers cookies synced while the job ran.
        let auth = {
            let (env, req, dir) = (Arc::clone(&self.env), Arc::clone(&req), tmp_dir.clone());
            blocking(move || crate::auth::cookies::ephemeral_args(&env.auth_args(&req), &dir)).await
        };
        let (auth_args, _jar) = match auth {
            Ok(v) => v,
            Err(e) => {
                return Outcome::Failed(JobError {
                    code: e.code,
                    detail: e.detail,
                })
            }
        };
        let argv = args::download_args(&args::DownloadSpec {
            url: &req.url,
            preset,
            tools: &tools,
            output_dir,
            tmp_dir,
            filename_template: &settings.filename_template,
            playlist_items: req.playlist_items.as_deref(),
            archive_file,
            use_aria2c: settings.use_aria2c,
            limit_rate_mbps: settings.limit_rate_mbps,
            clip: req.clip,
            network: &settings.network,
            auth_args,
        });
        drop(req);

        if self.lock().jobs.get(id).is_none_or(|e| e.cancel_requested) {
            return Outcome::Canceled;
        }
        let mut child = match process::command(ytdlp)
            .args(&argv)
            .envs(args::child_env(&tools))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                let mut err = io_job_error(&e, ytdlp);
                if e.kind() == std::io::ErrorKind::NotFound {
                    err.code = ErrorCode::BinaryMissing;
                }
                return Outcome::Failed(err);
            }
        };

        let (tx, mut rx) = mpsc::unbounded_channel::<(bool, String)>();
        if let Some(out) = child.stdout.take() {
            read_lines(out, false, tx.clone());
        }
        if let Some(err) = child.stderr.take() {
            read_lines(err, true, tx);
        }

        let preset = Arc::new(preset.clone());
        let mut tail: VecDeque<String> = VecDeque::with_capacity(STDERR_TAIL);
        // The output normally ends with yt-dlp. If something it started outlives it and keeps
        // the pipes open, only `PIPE_GRACE` is waited after the exit.
        let mut exited = None;
        let mut grace = std::pin::pin!(tokio::time::sleep(process::PIPE_GRACE));
        loop {
            tokio::select! {
                biased;
                _ = cancel.notified() => {
                    process::kill_tree(&mut child).await;
                    return Outcome::Canceled;
                }
                msg = rx.recv() => match msg {
                    Some((is_stderr, line)) => match progress::parse_line(&line) {
                        Some(Event::File(file)) => self.file_saved(id, &preset, file).await,
                        Some(ev) => self.apply(id, ev),
                        None if is_stderr && !line.trim().is_empty() => {
                            if tail.len() == STDERR_TAIL {
                                tail.pop_front();
                            }
                            tail.push_back(line);
                        }
                        None => {}
                    },
                    None => break,
                },
                status = child.wait(), if exited.is_none() => {
                    exited = Some(status);
                    grace
                        .as_mut()
                        .reset(tokio::time::Instant::now() + process::PIPE_GRACE);
                }
                () = &mut grace, if exited.is_some() => {
                    tracing::warn!("yt-dlp exited but its output is still open; not waiting");
                    break;
                }
            }
        }
        let status = match exited {
            Some(status) => status,
            None => tokio::select! {
                biased;
                _ = cancel.notified() => {
                    process::kill_tree(&mut child).await;
                    return Outcome::Canceled;
                }
                status = child.wait() => status,
            },
        };
        match status {
            Ok(s) if s.success() => Outcome::Done,
            Ok(s) => {
                let stderr = tail.into_iter().collect::<Vec<_>>().join("\n");
                let mut err = errors::to_job_error(&stderr);
                if err.detail.is_empty() {
                    err.detail = format!("yt-dlp exited with {s}");
                }
                Outcome::Failed(err)
            }
            Err(e) => Outcome::Failed(JobError {
                code: ErrorCode::Unknown,
                detail: e.to_string(),
            }),
        }
    }

    /// Notes the file on the job, emits it and records it.
    async fn file_saved(&self, id: &JobId, preset: &Arc<Preset>, file: SavedFile) {
        let job = {
            let mut g = self.lock();
            let Some(e) = g.jobs.get_mut(id) else { return };
            e.job.filepath = Some(file.path.clone());
            e.last_emit = Some(Instant::now());
            e.job.clone()
        };
        self.env.emit(&job);
        let (env, preset) = (Arc::clone(&self.env), Arc::clone(preset));
        blocking(move || env.saved(&job, &preset, &file)).await;
    }

    /// Applies one parsed event and emits (throttled unless the change is significant).
    fn apply(&self, id: &JobId, ev: Event) {
        let mut stage_ended: Option<(JobStage, u64)> = None;
        let emit = {
            let mut g = self.lock();
            let Some(e) = g.jobs.get_mut(id) else { return };
            if e.cancel_requested || e.job.stage.is_terminal() {
                return;
            }
            let before = e.job.stage;
            let job = &mut e.job;
            let mut force = false;
            match ev {
                Event::Progress {
                    stage,
                    downloaded,
                    total,
                    speed,
                    eta,
                    fraction,
                } => {
                    force |= job.stage != stage;
                    job.stage = stage;
                    if let Some(f) = fraction {
                        job.progress = f;
                    }
                    job.downloaded_bytes = downloaded.or(job.downloaded_bytes);
                    job.total_bytes = total.or(job.total_bytes);
                    job.speed = speed;
                    job.eta = eta;
                }
                Event::Stage(stage) => {
                    force |= job.stage != stage;
                    job.stage = stage;
                    job.speed = None;
                    job.eta = None;
                }
                // Handled by `file_saved`, which also records it.
                Event::File(_) => return,
                Event::Title(title) => {
                    force |= job.title.as_deref() != Some(title.as_str());
                    job.title = Some(title);
                }
                Event::PlaylistItem { index, count } => {
                    if job.playlist_index != Some(index) || job.playlist_count != Some(count) {
                        force = true;
                        job.progress = 0.0;
                        job.downloaded_bytes = None;
                        job.total_bytes = None;
                    }
                    job.playlist_index = Some(index);
                    job.playlist_count = Some(count);
                }
            }
            if e.job.stage != before {
                let since = e.stage_since.replace(Instant::now());
                stage_ended = Some((before, since.map_or(0, elapsed_ms)));
            }
            let due = e.last_emit.is_none_or(|t| t.elapsed() >= EMIT_INTERVAL);
            if force || due {
                e.last_emit = Some(Instant::now());
                Some(e.job.clone())
            } else {
                None
            }
        };
        if let Some((stage, duration_ms)) = stage_ended {
            tracing::info!(
                stage = stage_name(stage),
                duration_ms,
                outcome = "ok",
                "{MSG_STAGE}"
            );
        }
        if let Some(job) = emit {
            self.env.emit(&job);
        }
    }

    fn finish(&self, id: &JobId, outcome: Outcome, keep_pending: bool) {
        let (job, last_stage, stage_ms, total_ms) = {
            let mut g = self.lock();
            let Some(e) = g.jobs.get_mut(id) else { return };
            let last_stage = e.job.stage;
            let stage_ms = e.stage_since.take().map_or(0, elapsed_ms);
            let total_ms = e.started.map_or(0, elapsed_ms);
            let job = &mut e.job;
            job.speed = None;
            job.eta = None;
            job.finished_at = Some(now());
            match outcome {
                Outcome::Done => {
                    job.stage = JobStage::Done;
                    job.progress = 1.0;
                }
                Outcome::Canceled => job.stage = JobStage::Canceled,
                Outcome::Failed(mut err) => {
                    job.stage = JobStage::Error;
                    err.detail = errors::cap_detail(&err.detail);
                    job.error = Some(err);
                }
            }
            e.last_emit = Some(Instant::now());
            let snapshot = (e.job.clone(), last_stage, stage_ms, total_ms);
            g.end(id);
            snapshot
        };
        let outcome = stage_name(job.stage);
        tracing::info!(
            stage = stage_name(last_stage),
            duration_ms = stage_ms,
            outcome = if job.stage == JobStage::Done {
                "ok"
            } else {
                outcome
            },
            "{MSG_STAGE}"
        );
        match &job.error {
            Some(err) => tracing::warn!(
                duration_ms = total_ms,
                outcome,
                error_code = %wire_name(&err.code),
                detail = %truncate(&err.detail, 300),
                "{MSG_JOB}"
            ),
            None => tracing::info!(duration_ms = total_ms, outcome, "{MSG_JOB}"),
        }
        self.env.emit(&job);
        if !keep_pending {
            self.env.pending_delete(id);
        }
        self.evict();
    }
}

fn io_job_error(e: &std::io::Error, what: &Path) -> JobError {
    let code = match (e.kind(), e.raw_os_error()) {
        (std::io::ErrorKind::PermissionDenied, _) => ErrorCode::PermissionDenied,
        (_, Some(28)) if cfg!(unix) => ErrorCode::DiskFull,
        (_, Some(112)) if cfg!(windows) => ErrorCode::DiskFull,
        _ => ErrorCode::Unknown,
    };
    JobError {
        code,
        detail: format!("{}: {e}", what.display()),
    }
}

/// At most `max` characters (logs keep error lines short).
pub(super) fn truncate(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

/// A panic payload as a job error (the message only; it never holds a secret).
pub(super) fn panic_error(panic: &(dyn std::any::Any + Send)) -> JobError {
    let msg = panic
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".into());
    JobError {
        code: ErrorCode::Unknown,
        detail: errors::cap_detail(&format!("internal error: {msg}")),
    }
}

/// Held by a running job: when it goes (normally or while unwinding from a panic) the slot is
/// freed and, if the job never reached a terminal state, it is failed and its row forgotten.
struct RunGuard {
    mgr: Arc<JobManager>,
    id: JobId,
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        let mgr = &self.mgr;
        let failed = {
            let mut g = mgr.lock();
            g.running = g.running.saturating_sub(1);
            let job = g.jobs.get_mut(&self.id).and_then(|e| {
                if e.job.stage.is_terminal() {
                    return None;
                }
                e.job.stage = JobStage::Error;
                e.job.speed = None;
                e.job.eta = None;
                e.job.finished_at = Some(now());
                e.job.error = Some(JobError {
                    code: ErrorCode::Unknown,
                    detail: "internal error: the download stopped unexpectedly".into(),
                });
                Some(e.job.clone())
            });
            if job.is_some() {
                g.end(&self.id);
            }
            job
        };
        // Nothing here may panic again (a panic while unwinding aborts the process).
        let _ = std::panic::catch_unwind(AssertUnwindSafe(|| {
            if let Some(job) = failed {
                mgr.env.emit(&job);
                if !mgr.is_exiting() {
                    mgr.env.pending_delete(&self.id);
                }
                mgr.evict();
            }
            if tokio::runtime::Handle::try_current().is_ok() {
                mgr.pump();
            }
        }));
    }
}
