//! The files on their way to Telegram.
//!
//! - One at a time, in the order they were asked for, and apart from the downloads: neither waits
//!   for the other. Asking again for a file that is on its way returns the run it already has.
//! - `queued → preparing → sending → done`. Without a connection it is `waiting`, and tries again
//!   by itself, each time after a longer pause. It does not when Telegram had the whole file and
//!   did not answer: it could arrive twice.
//! - What is too large for the bot goes straight to Telegram's servers, if there are the data for it.
//!   When Telegram does not take them any more, an audio goes in parts, as without them.
//! - Asked again after a failure, a long audio goes on from the part that is missing.
//! - A run is in the list while there is something to do or to say about it, and leaving it is what
//!   stops the work, as in `separate`.
//! - What ymd makes from a file for the chat ([`Piece`]) goes the same way, and gets in the same line.
//!   Only the chat follows it: for the window there is nothing on its way.
//! - What it makes on the way, a cover or the parts of a long audio, is in a folder of `tmp/` that
//!   goes when the run ends.

use super::api::{Button, Failure};
use super::direct::Upload;
use super::parcel::Parcel;
use super::{error, media, InUse, Key, Lease, Telegram};
use crate::addon::files::Stamp;
use crate::addon::media::About;
use crate::addon::runs::{self, Job, Started, Ticket};
use crate::addon::{blocking, changed, Gone, Stop, SHUTDOWN_LIMIT};
use crate::deps::Tools;
use crate::diagnostics::{elapsed_ms, wire_name};
use crate::history::Recording;
use crate::model::{
    CmdResult, CommandError, ErrorCode, JobId, MediaKind, TelegramApi, TelegramSend,
    TelegramSendStage as Stage,
};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// How far a run got: with the same file, another one goes on from there.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Sent {
    of: Stamp,
    parts: usize,
    done: usize,
}

/// A file on its way.
#[derive(Clone)]
pub(super) struct Sending {
    pub send: TelegramSend,
    path: PathBuf,
    /// It is the one of the catalog, and not something that was made from it.
    pub whole: bool,
}

impl Job for Sending {
    fn run_id(&self) -> JobId {
        self.send.run_id
    }
    fn item_id(&self) -> i64 {
        self.send.item_id
    }
    fn end(&mut self, how: Result<(), Stop>) {
        let send = &mut self.send;
        send.stage = match how {
            Ok(()) => {
                send.progress = None;
                Stage::Done
            }
            Err(Stop::Canceled) => Stage::Canceled,
            Err(Stop::Failed(e)) => {
                send.progress = None;
                send.error = Some(runs::reason(e, ErrorCode::TelegramFailed));
                Stage::Error
            }
        };
    }
    fn same(&self, other: &Self) -> bool {
        self.item_id() == other.item_id() && self.path == other.path
    }
}

/// A file to send, that comes from one of the catalog.
pub(super) struct Piece {
    pub path: PathBuf,
    /// What its name is taken from.
    pub name: PathBuf,
    pub title: String,
    /// Nothing if it goes as a document.
    pub kind: Option<MediaKind>,
    pub under: Under,
}

/// The buttons under a file.
pub(super) enum Under {
    /// To ask for it in another format: it is the one of the catalog. With the preset that always
    /// gives the same, if it was asked for with one of them.
    Formats(Recording, Option<String>),
    These(Vec<Vec<Button>>),
}

/// What a run works on.
struct Task {
    run_id: JobId,
    /// The entry of the catalog.
    item: i64,
    piece: Piece,
    /// Folder of its own, for whatever it leaves on the way.
    dir: PathBuf,
    /// Nobody is looking at the window to ask for it again: without a connection it waits for as
    /// long as it takes.
    patient: bool,
    gone: Gone,
}

/// How a file gets there.
enum Way {
    /// The Bot API, which is enough for most.
    Bot,
    /// Straight to Telegram's servers, with the data of the app. With what there is of a file that
    /// was cut half way.
    Direct(Lease, Option<Upload>),
}

impl Way {
    fn limits(&self) -> media::Limits {
        match self {
            Self::Bot => media::BOT,
            Self::Direct(..) => media::DIRECT,
        }
    }

    /// Bytes that are not sent again.
    fn sent(&self) -> u64 {
        match self {
            Self::Direct(_, Some(upload)) => upload.sent(),
            _ => 0,
        }
    }
}

impl Telegram {
    pub fn sends(&self) -> Vec<TelegramSend> {
        let runs = self.runs.list().into_iter();
        runs.filter(|run| run.whole).map(|run| run.send).collect()
    }

    /// A file on its way, whatever it is.
    pub(super) fn sending(&self, run_id: &JobId) -> Option<TelegramSend> {
        self.runs.with(run_id, |run, _| run.send.clone())
    }

    /// Folders in `tmp/` that are in use.
    pub fn ids(&self) -> HashSet<JobId> {
        let mut ids = self.runs.ids();
        ids.extend(self.errands());
        ids
    }

    /// Queues a file of the catalog, or returns the run it already has.
    pub async fn send(self: &Arc<Self>, item_id: i64) -> CmdResult<TelegramSend> {
        self.dispatch(item_id, JobId::new_v4(), false, None).await
    }

    /// The same, for a run whose number is known before it begins, to follow it from there.
    pub(super) async fn dispatch(
        self: &Arc<Self>,
        item_id: i64,
        run_id: JobId,
        patient: bool,
        usual: Option<String>,
    ) -> CmdResult<TelegramSend> {
        let me = Arc::clone(self);
        let item = blocking(move || Ok(me.env.history().recording(item_id)?))
            .await?
            .ok_or_else(|| changed("it is no longer in the catalog"))?;
        let path = PathBuf::from(&item.filepath);
        let piece = Piece {
            name: path.clone(),
            path,
            title: item.title.clone(),
            kind: Some(item.kind),
            under: Under::Formats(item, usual),
        };
        self.set_out(item_id, run_id, patient, piece)
    }

    /// The same for something that was made from the entry `item` of the catalog.
    pub(super) fn dispatch_piece(
        self: &Arc<Self>,
        item: i64,
        piece: Piece,
    ) -> CmdResult<TelegramSend> {
        self.set_out(item, JobId::new_v4(), true, piece)
    }

    fn set_out(
        self: &Arc<Self>,
        item: i64,
        run_id: JobId,
        patient: bool,
        piece: Piece,
    ) -> CmdResult<TelegramSend> {
        let send = TelegramSend {
            run_id,
            item_id: item,
            title: piece.title.clone(),
            stage: Stage::Queued,
            progress: None,
            parts: 1,
            error: None,
        };
        let sending = Sending {
            send,
            path: piece.path.clone(),
            whole: matches!(piece.under, Under::Formats(..)),
        };
        // With the list held: turning it off takes away what is in it.
        let ticket = || self.chat().map(|_| runs::take_ticket(&self.turn));
        let (gone, ticket) = match self.runs.start(&sending, ticket) {
            Started::New(gone, ticket) => (gone, ticket),
            Started::Joined(sending) => return Ok(sending.send),
            Started::Closed => {
                let why = "there is no account to send it to";
                return Err(CommandError::new(ErrorCode::TelegramKey, why));
            }
        };
        let task = Task {
            run_id,
            item,
            piece,
            dir: self.env.tmp_dir().join(run_id.to_string()),
            patient,
            gone,
        };
        tokio::spawn(Arc::clone(self).run(Arc::new(task), ticket));
        Ok(sending.send)
    }

    /// Stops a run, or forgets one that failed.
    pub fn cancel_send(&self, run_id: &JobId) {
        self.runs.take_out(|run| run.send.run_id == *run_id);
    }

    /// Stops the runs whose entry is no longer in the catalog. May block (SQLite).
    pub fn forget_gone(&self) {
        let orphans = self.runs.orphans(self.env.history());
        self.runs
            .take_out(|run| orphans.contains(&run.send.item_id));
    }

    /// Changes a send at work and announces it. Canceled, it goes no further.
    fn advance(&self, run_id: &JobId, change: impl FnOnce(&mut TelegramSend)) -> Result<(), Stop> {
        self.runs.advance(run_id, |run| change(&mut run.send))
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
        let app = self.state().session.as_mut().and_then(|s| s.app.take());
        if let Some(goodbye) = app.and_then(InUse::leave) {
            goodbye.say().await;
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
        let (run_id, path) = (&task.run_id, task.piece.path.as_path());
        self.advance(run_id, |send| send.stage = Stage::Preparing)?;
        let (me, its) = (Arc::clone(self), Arc::clone(task));
        let stamp = blocking(move || {
            // It could leave before the run was in the list, for `forget_gone` to find it.
            if me.env.history().recording(its.item)?.is_none() {
                return Ok(None);
            }
            let file = its.piece.path.as_path();
            let stamp = Stamp::of(file).map_err(|e| changed(&e.kind().to_string()))?;
            if !file.is_file() {
                return Err(changed("it is not a file"));
            }
            std::fs::create_dir_all(&its.dir).map_err(CommandError::unknown)?;
            Ok(Some(stamp))
        });
        let stamp = stamp.await?.ok_or(Stop::Canceled)?;
        let kind = task.piece.kind;
        if stamp.size() > self.limits().file && kind != Some(MediaKind::Audio) {
            return Err(error(Failure::TooLarge).into());
        }
        let key = self.key().await?;
        let tools = self.env.tools().await;
        let gone = || task.gone.clone().wait();
        let (about, picture) = match kind {
            Some(kind) => {
                let about = media::look(path, &tools, gone()).await?;
                let picture = media::picture(path, kind, &about, &task.dir, &tools, gone());
                let picture = picture.await?;
                (about, picture)
            }
            None => (About::default(), None),
        };
        let original = media::Original {
            path,
            name: &task.piece.name,
            title: &task.piece.title,
            kind,
            about,
            picture,
            english: self.env.english(),
        };
        loop {
            let sent = match self.way(stamp.size()).await {
                Ok(way) => {
                    self.hand_over(task, &key, &original, stamp, &tools, way)
                        .await
                }
                Err(e) => Err(e.into()),
            };
            match sent {
                // There are other data by now, or without them an audio can still get there.
                Err(Stop::Failed(e))
                    if e.code == ErrorCode::TelegramApi
                        && (kind == Some(MediaKind::Audio)
                            || self.status().api == TelegramApi::On) => {}
                ended => return ended,
            }
        }
    }

    /// How a file of `size` gets there: with the bot alone, unless it is too large for it and there
    /// is another way.
    async fn way(self: &Arc<Self>, size: u64) -> CmdResult<Way> {
        if size <= media::BOT.file || self.status().api != TelegramApi::On {
            return Ok(Way::Bot);
        }
        Ok(Way::Direct(self.app().await?, None))
    }

    /// Sends a file, in as many parts as it takes.
    async fn hand_over(
        self: &Arc<Self>,
        task: &Task,
        key: &Key,
        original: &media::Original<'_>,
        stamp: Stamp,
        tools: &Tools,
        mut way: Way,
    ) -> Result<(), Stop> {
        let chat = self.chat().ok_or(Stop::Canceled)?;
        let gone = || task.gone.clone().wait();
        let (run_id, path, size) = (&task.run_id, original.path, stamp.size());
        let (limits, duration) = (way.limits(), original.about.duration);
        let parts = match size > limits.file {
            true if original.kind != Some(MediaKind::Audio) => {
                return Err(error(Failure::TooLarge).into());
            }
            true => media::cut(path, size, limits, duration, &task.dir, tools, gone).await?,
            false => Vec::new(),
        };
        let files = match parts.is_empty() {
            true => vec![path],
            false => parts.iter().map(PathBuf::as_path).collect(),
        };
        let count = files.len();
        // What an earlier run had sent, if it is still the same file in the same parts.
        let already = self.runs.with(run_id, |_, sent| *sent).flatten();
        let already = already.filter(|s| s.of == stamp && s.parts == count);
        let already = already.map_or(0, |s| s.done);
        self.advance(run_id, |send| {
            send.stage = Stage::Sending;
            send.progress = Some(already as f64 / count as f64);
            send.parts = u32::try_from(count).unwrap_or(u32::MAX);
        })?;
        for (n, file) in files.into_iter().enumerate().skip(already) {
            let part = (count > 1).then_some((n, count));
            let mut parcel = media::parcel(file, original, part, chat);
            if n + 1 == count {
                parcel.buttons = match &task.piece.under {
                    Under::Formats(item, usual) => self.buttons_of(item, usual.as_deref()).await,
                    Under::These(buttons) => buttons.clone(),
                };
            }
            // Each part weighs about the same.
            let done = move |share: f64| (n as f64 + share) / count as f64;
            tokio::select! {
                sent = self.deliver(task, key, &parcel, &mut way, done) => sent?,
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
        self: &Arc<Self>,
        task: &Task,
        key: &Key,
        parcel: &Parcel<'_>,
        way: &mut Way,
        done: impl Fn(f64) -> f64 + Sync,
    ) -> Result<(), Stop> {
        let run_id = &task.run_id;
        let size = tokio::fs::metadata(parcel.file).await;
        let size = size.map_or(1, |file| file.len().max(1));
        let tries = if task.patient {
            usize::MAX
        } else {
            self.pace.tries
        };
        let mut waits = self.pace.waits().take(tries);
        let mut before = way.sent();
        loop {
            let mut shown = -1.0;
            let progress = |bytes: u64| {
                let percent = (done(bytes as f64 / size as f64) * 100.0).floor();
                if percent > shown {
                    shown = percent;
                    // Canceled, this ends in a moment.
                    let _ = self.advance(run_id, |send| send.progress = Some(percent / 100.0));
                }
            };
            let sent = match way {
                Way::Bot => self.api()?.send(key, parcel, progress).await,
                Way::Direct(lease, upload) => {
                    self.send_straight(lease, key, parcel, upload, progress)
                        .await
                }
            };
            let Err(failure) = sent else {
                // Another part is another file.
                if let Way::Direct(_, upload) = way {
                    *upload = None;
                }
                return Ok(());
            };
            // While it gets further each time, it is not that it can't: a large file takes long
            // enough for several cuts.
            if way.sent() > before {
                waits = self.pace.waits().take(tries);
            }
            before = way.sent();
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
            self.advance(run_id, |send| {
                send.stage = Stage::Waiting;
                send.progress = None;
            })?;
            tokio::time::sleep(pause).await;
            self.advance(run_id, |send| {
                send.stage = Stage::Sending;
                send.progress = Some(done(way.sent() as f64 / size as f64));
            })?;
        }
    }

    /// Goes on with `upload`, or begins it. Without the data of the app it stops at once.
    async fn send_straight(
        self: &Arc<Self>,
        lease: &Lease,
        key: &Key,
        parcel: &Parcel<'_>,
        upload: &mut Option<Upload>,
        progress: impl FnMut(u64) + Send,
    ) -> Result<(), Failure> {
        let work = async {
            let login = self.login(&lease.app, key).await?;
            let upload = match &mut *upload {
                Some(upload) => upload,
                none => none.insert(Upload::open(parcel.file).await?),
            };
            let stall = self.pace.stall;
            login
                .send(&lease.app, parcel, upload, stall, progress)
                .await
        };
        let sent = tokio::select! {
            biased;
            () = lease.gone.clone().wait() => Err(Failure::App),
            sent = work => sent,
        };
        if sent == Err(Failure::App) {
            self.refuse(Some(&lease.app));
            // Another way would bring it again.
            if upload.as_ref().is_some_and(Upload::may_be_there) {
                let why = "it did not say whether it arrived".into();
                return Err(Failure::Unreachable { why, whole: true });
            }
        }
        sent
    }
}
