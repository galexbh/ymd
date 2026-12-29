//! The files on their way to Telegram.
//!
//! - One at a time, in the order they were asked for, and apart from the downloads: neither waits
//!   for the other. Asking again for a file that is on its way returns the run it already has.
//! - `queued → preparing → sending → done`. Without a connection it is `waiting`, and tries again
//!   by itself, each time after a longer pause. It does not when Telegram had the whole file and
//!   did not answer: it could arrive twice.
//! - Asked again after a failure, a long audio goes on from the part that is missing.
//! - A run is in the list while there is something to do or to say about it, and leaving it is what
//!   stops the work, as in `separate`.
//! - What it makes on the way, a cover or the parts of a long audio, is in a folder of `tmp/` that
//!   goes when the run ends.

use super::api::Failure;
use super::{error, media, Key, Telegram};
use crate::addon::files::Stamp;
use crate::addon::runs::{self, Job, Started, Ticket};
use crate::addon::{blocking, changed, Gone, Stop, SHUTDOWN_LIMIT};
use crate::diagnostics::{elapsed_ms, wire_name};
use crate::history::Recording;
use crate::model::{
    CmdResult, CommandError, ErrorCode, JobId, MediaKind, TelegramSend, TelegramSendStage as Stage,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

/// How far a run got: with the same file, another one goes on from there.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Sent {
    of: Stamp,
    parts: usize,
    done: usize,
}

impl Job for TelegramSend {
    fn run_id(&self) -> JobId {
        self.run_id
    }
    fn item_id(&self) -> i64 {
        self.item_id
    }
    fn end(&mut self, how: Result<(), Stop>) {
        self.stage = match how {
            Ok(()) => {
                self.progress = None;
                Stage::Done
            }
            Err(Stop::Canceled) => Stage::Canceled,
            Err(Stop::Failed(e)) => {
                self.progress = None;
                self.error = Some(runs::reason(e, ErrorCode::TelegramFailed));
                Stage::Error
            }
        };
    }
}

/// What a run works on.
struct Task {
    run_id: JobId,
    item: Recording,
    /// Folder of its own, for whatever it leaves on the way.
    dir: PathBuf,
    /// Nobody is looking at the window to ask for it again: without a connection it waits for as
    /// long as it takes.
    patient: bool,
    gone: Gone,
}

impl Telegram {
    pub fn sends(&self) -> Vec<TelegramSend> {
        self.runs.list()
    }

    /// Folders in `tmp/` that are in use.
    pub fn ids(&self) -> HashSet<JobId> {
        self.runs.ids()
    }

    /// Queues a file of the catalog, or returns the run it already has.
    pub async fn send(self: &Arc<Self>, item_id: i64) -> CmdResult<TelegramSend> {
        self.dispatch(item_id, JobId::new_v4(), false).await
    }

    /// The same, for a run whose number is known before it begins, to follow it from there.
    pub(super) async fn dispatch(
        self: &Arc<Self>,
        item_id: i64,
        run_id: JobId,
        patient: bool,
    ) -> CmdResult<TelegramSend> {
        let me = Arc::clone(self);
        let item = blocking(move || Ok(me.env.history().recording(item_id)?))
            .await?
            .ok_or_else(|| changed("it is no longer in the catalog"))?;
        let send = TelegramSend {
            run_id,
            item_id: item.id,
            title: item.title.clone(),
            stage: Stage::Queued,
            progress: None,
            parts: 1,
            error: None,
        };
        // With the list held: turning it off takes away what is in it.
        let ticket = || self.chat().map(|_| runs::take_ticket(&self.turn));
        let (gone, ticket) = match self.runs.start(&send, ticket) {
            Started::New(gone, ticket) => (gone, ticket),
            Started::Joined(send) => return Ok(send),
            Started::Closed => {
                let why = "there is no account to send it to";
                return Err(CommandError::new(ErrorCode::TelegramKey, why));
            }
        };
        let task = Task {
            run_id: send.run_id,
            item,
            dir: self.env.tmp_dir().join(send.run_id.to_string()),
            patient,
            gone,
        };
        tokio::spawn(Arc::clone(self).run(Arc::new(task), ticket));
        Ok(send)
    }

    /// Stops a run, or forgets one that failed.
    pub fn cancel_send(&self, run_id: &JobId) {
        self.runs.take_out(|send| send.run_id == *run_id);
    }

    /// Stops the runs whose entry is no longer in the catalog. May block (SQLite).
    pub fn forget_gone(&self) {
        let orphans = self.runs.orphans(self.env.history());
        self.runs.take_out(|send| orphans.contains(&send.item_id));
    }

    /// Stops everything and waits, not for long, until nothing is on its way.
    pub async fn shutdown(&self) {
        self.hush();
        self.runs.close();
        self.stop_linking();
        self.runs.take_out(|_| true);
        let idle = tokio::time::timeout(SHUTDOWN_LIMIT, self.turn.acquire());
        if idle.await.is_err() {
            log::warn!("telegram: closing without waiting any longer");
        }
    }

    async fn run(self: Arc<Self>, task: Arc<Task>, ticket: Ticket) {
        let turn = tokio::select! {
            turn = ticket => turn,
            () = task.gone.clone().wait() => return,
        };
        let started = Instant::now();
        // In a task of its own, so that a panic ends the run like any other failure.
        let (me, its) = (Arc::clone(&self), Arc::clone(&task));
        let work = tokio::spawn(async move { me.work(&its).await });
        let result = work
            .await
            .unwrap_or_else(|e| Err(CommandError::unknown(e).into()));
        crate::tmp::remove_dir_retrying(&task.dir).await;
        drop(turn);
        let (outcome, code) = match &result {
            Ok(()) => ("done", String::new()),
            Err(Stop::Canceled) => ("canceled", String::new()),
            Err(Stop::Failed(e)) => ("error", wire_name(&e.code)),
        };
        tracing::info!(
            duration_ms = elapsed_ms(started),
            outcome,
            error_code = code,
            "telegram send finished"
        );
        self.runs.finish(&task.run_id, result);
    }

    /// Everything from the file to the last of its parts.
    async fn work(self: &Arc<Self>, task: &Arc<Task>) -> Result<(), Stop> {
        let (run_id, path) = (&task.run_id, Path::new(&task.item.filepath));
        self.runs
            .advance(run_id, |send| send.stage = Stage::Preparing)?;
        let chat = self.chat().ok_or(Stop::Canceled)?;
        let (me, its) = (Arc::clone(self), Arc::clone(task));
        let stamp = blocking(move || {
            // It could leave before the run was in the list, for `forget_gone` to find it.
            if me.env.history().recording(its.item.id)?.is_none() {
                return Ok(None);
            }
            let file = Path::new(&its.item.filepath);
            let stamp = Stamp::of(file).map_err(|e| changed(&e.kind().to_string()))?;
            if !file.is_file() {
                return Err(changed("it is not a file"));
            }
            std::fs::create_dir_all(&its.dir).map_err(CommandError::unknown)?;
            Ok(Some(stamp))
        });
        let stamp = stamp.await?.ok_or(Stop::Canceled)?;
        let size = stamp.size();
        if size > media::FILE_LIMIT && task.item.kind == MediaKind::Video {
            return Err(error(Failure::TooLarge).into());
        }
        let key = self.key().await?;
        let tools = self.env.tools().await;
        let gone = || task.gone.clone().wait();
        let (kind, about) = (task.item.kind, media::look(path, &tools, gone()).await?);
        let picture = media::picture(path, kind, &about, &task.dir, &tools, gone()).await?;
        let parts = match size > media::FILE_LIMIT {
            true => media::cut(path, size, about.duration, &task.dir, &tools, gone).await?,
            false => Vec::new(),
        };
        let files = match parts.is_empty() {
            true => vec![path],
            false => parts.iter().map(PathBuf::as_path).collect(),
        };
        let original = media::Original {
            path,
            title: &task.item.title,
            kind,
            about,
            picture,
            english: self.env.english(),
        };
        let count = files.len();
        // What an earlier run had sent, if it is still the same file in the same parts.
        let already = self.runs.with(run_id, |_, sent| *sent).flatten();
        let already = already.filter(|s| s.of == stamp && s.parts == count);
        let already = already.map_or(0, |s| s.done);
        self.runs.advance(run_id, |send| {
            send.stage = Stage::Sending;
            send.progress = Some(already as f64 / count as f64);
            send.parts = u32::try_from(count).unwrap_or(u32::MAX);
        })?;
        for (n, file) in files.into_iter().enumerate().skip(already) {
            let part = (count > 1).then_some((n, count));
            let parcel = media::parcel(file, &original, part, chat);
            // Each part weighs about the same.
            let done = move |share: f64| (n as f64 + share) / count as f64;
            tokio::select! {
                sent = self.deliver(task, &key, &parcel, done) => sent?,
                () = gone() => return Err(Stop::Canceled),
            }
            let sent = Sent {
                of: stamp,
                parts: count,
                done: n + 1,
            };
            self.runs.with(run_id, |_, so_far| *so_far = Some(sent));
        }
        Ok(())
    }

    /// Sends a file, and again when it did not get there.
    async fn deliver(
        &self,
        task: &Task,
        key: &Key,
        parcel: &super::api::Parcel<'_>,
        done: impl Fn(f64) -> f64,
    ) -> Result<(), Stop> {
        let (api, run_id) = (self.api()?, &task.run_id);
        let size = tokio::fs::metadata(parcel.file).await;
        let size = size.map_or(1, |file| file.len().max(1));
        let tries = if task.patient {
            usize::MAX
        } else {
            self.pace.tries
        };
        let mut waits = self.pace.waits().take(tries);
        loop {
            let mut shown = -1.0;
            let progress = |bytes: u64| {
                let percent = (done(bytes as f64 / size as f64) * 100.0).floor();
                if percent > shown {
                    shown = percent;
                    // Canceled, this ends in a moment.
                    let _ = self
                        .runs
                        .advance(run_id, |send| send.progress = Some(percent / 100.0));
                }
            };
            let failure = match api.send(key, parcel, progress).await {
                Ok(()) => return Ok(()),
                Err(failure) => failure,
            };
            let pause = match &failure {
                Failure::Unreachable { whole: false, .. } => waits.next(),
                Failure::Wait(asked) if *asked <= self.pace.longest => {
                    waits.next().map(|wait| wait.max(*asked))
                }
                _ => None,
            };
            let Some(pause) = pause else {
                return Err(error(failure).into());
            };
            self.runs.advance(run_id, |send| {
                send.stage = Stage::Waiting;
                send.progress = None;
            })?;
            tokio::time::sleep(pause).await;
            self.runs.advance(run_id, |send| {
                send.stage = Stage::Sending;
                send.progress = Some(done(0.0));
            })?;
        }
    }
}
