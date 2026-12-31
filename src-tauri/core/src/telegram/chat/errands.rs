//! What the add-ons make from a file of the chat: the same without its voice, its text, and that text
//! in another language.
//!
//! - It is one of their runs, like the ones of the window, which sees it too. When the window asked
//!   for the same there is only one, and it can be canceled from both sides.
//! - What is on the PC already is only sent. The catalog finds it by its name, and so does the chat.
//! - The chat installs nothing and replaces no file. If something is missing it says what, and when
//!   there is a file in the way it waits for what the person answers in ymd.
//! - Of a song the text is a message; of a video, its captions go in the picture ([`captions`]).
//! - What is under way is written down, and begins again when ymd opens. Closed right after sending
//!   something, it can send it twice.

use super::menu::Act;
use super::orders::{Card, End};
use super::words::{Apart, Words};
use super::{Action, Chat, Memory};
use crate::addon::{blocking, changed, runs, Gone, Stop};
use crate::deps::translator;
use crate::diagnostics::{elapsed_ms, wire_name};
use crate::history::Recording;
use crate::model::{
    CommandError, ErrorCode, JobError, JobId, MediaKind, SeparateRequest, SeparationOutput,
    SeparationQuality, SeparationStage, TelegramSendStage, TranscribeRequest, TranscriptStage,
};
use crate::separate::names;
use crate::telegram::api::Button;
use crate::telegram::captions::{self, Shape, Unfit};
use crate::telegram::sends::{Piece, Under};
use crate::telegram::{media, Telegram};
use crate::transcribe::files::{self, Written};
use crate::transcribe::{self, cues};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::pending;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::watch;

/// The most a message takes, as Telegram counts it.
const MESSAGE_MAX: usize = 4096;

/// What is made from a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    /// The song, or the video, without its voice.
    Voiceless,
    /// The lyrics of a song, or a video with its captions.
    Text,
    /// The same in another language.
    Translation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Errand {
    pub(super) id: JobId,
    /// The entry of the catalog.
    item: i64,
    what: What,
    /// The message that says how it goes.
    pub(super) message: Option<i64>,
    /// It is in the chat, and its message is not gone yet.
    #[serde(default)]
    arrived: bool,
}

/// The errands under way.
#[derive(Debug, Default)]
pub struct Runs(HashMap<JobId, Run>);

#[derive(Debug)]
struct Run {
    /// Its folder in `tmp/`. Another one each time that the errand begins: the one of the last time
    /// can still be on its way out.
    dir: JobId,
    /// Dropped with it, which stops it.
    _stop: watch::Sender<()>,
}

/// How the captions get in the picture.
#[derive(Clone, Copy)]
enum Putting {
    /// Another work has the turn.
    Waiting,
    /// How much is done, from 0 to 1.
    At(f64),
    Over,
}

/// A folder that goes with it, whatever ends the work.
struct Workshop(PathBuf);

impl Drop for Workshop {
    fn drop(&mut self) {
        let dir = std::mem::take(&mut self.0);
        // Without a runtime ymd is closing, and it is swept when it opens.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move { crate::tmp::remove_dir_retrying(&dir).await });
        }
    }
}

impl Telegram {
    /// The folders in `tmp/` of the errands under way.
    pub(in crate::telegram) fn errands(&self) -> Vec<JobId> {
        let dirs = self.memory(|chat| chat.runs.0.values().map(|run| run.dir).collect());
        dirs.unwrap_or_default()
    }
}

impl Chat {
    /// Asks for something that is made from a file. Returns what there is to tell about it, if
    /// anything.
    pub(super) async fn make(&self, item: i64, what: What) -> Option<String> {
        let same = |e: &Errand| e.item == item && e.what == what && !e.arrived;
        let is_at = |chat: &mut Memory| chat.errands.iter().any(same);
        if self.telegram.memory(is_at)? {
            return Some(self.words().at_it().into());
        }
        if !self.has_room() {
            return None;
        }
        let errand = Errand {
            id: JobId::new_v4(),
            item,
            what,
            message: None,
            arrived: false,
        };
        // The other finger can be as fast as this one.
        let begin = |chat: &mut Memory| {
            let begins = !is_at(chat);
            if begins {
                chat.errands.push(errand.clone());
            }
            begins
        };
        if !self.telegram.note(begin).await? {
            return Some(self.words().at_it().into());
        }
        self.set_to(errand);
        None
    }

    /// Begins an errand that is written down.
    pub(super) fn set_to(&self, errand: Errand) {
        let (stop, gone) = watch::channel(());
        let dir = JobId::new_v4();
        let run = Run { dir, _stop: stop };
        self.telegram
            .memory(|chat| chat.runs.0.insert(errand.id, run));
        let me = self.clone();
        self.telegram
            .while_in_use(async move { me.see_to_errand(errand, dir, Gone::new(gone)).await });
    }

    /// Whether there was one to stop.
    pub(super) fn stop_errand(&self, id: &JobId) -> bool {
        let run = self.telegram.memory(|chat| chat.runs.0.remove(id));
        run.flatten().is_some()
    }

    /// Takes an errand to its end.
    async fn see_to_errand(&self, errand: Errand, dir: JobId, gone: Gone) {
        let (telegram, words, started) = (&self.telegram, self.words(), Instant::now());
        let (me, id) = (self.clone(), errand.item);
        let item = blocking(move || Ok(me.telegram.env.history().recording(id)?)).await;
        let label = match &item {
            Ok(Some(item)) => words.made(errand.what, item.kind),
            _ => "",
        };
        let mut card = Card::new(errand.id, label.into(), errand.message);
        let end = match item {
            _ if errand.arrived => Ok(End::Arrived),
            Ok(Some(item)) => {
                card.title = Some(item.title.clone());
                let (chat, card) = (self, &mut card);
                let work = Work {
                    chat,
                    dir,
                    item,
                    card,
                    gone,
                };
                work.run(errand.what).await
            }
            Ok(None) => Ok(End::Says(words.again().into())),
            Err(e) => Err(e.into()),
        };
        let (outcome, code) = match &end {
            Ok(_) => ("done", String::new()),
            Err(Stop::Canceled) => ("canceled", String::new()),
            Err(Stop::Failed(e)) => ("error", wire_name(&e.code)),
        };
        tracing::info!(
            duration_ms = elapsed_ms(started),
            outcome,
            error_code = code,
            what = wire_name(&errand.what),
            "telegram errand finished"
        );
        let end = end.unwrap_or_else(|stop| {
            let state = match stop {
                Stop::Canceled => words.canceled().into(),
                Stop::Failed(e) => words.failed(e.code),
            };
            End::Says(card.text(words, &state))
        });
        // The message can take long to go, and closing ymd meanwhile must not send it twice.
        let arrived = matches!(end, End::Arrived);
        telegram
            .note(|chat| {
                chat.runs.0.remove(&errand.id);
                let mut its = chat.errands.iter_mut();
                if let Some(its) = its.find(|its| its.id == errand.id) {
                    its.arrived = arrived;
                }
            })
            .await;
        self.close(&card, end).await;
        telegram
            .note(|chat| chat.errands.retain(|its| its.id != errand.id))
            .await;
    }
}

/// An errand under way.
struct Work<'a> {
    chat: &'a Chat,
    /// [`Run::dir`].
    dir: JobId,
    item: Recording,
    card: &'a mut Card,
    gone: Gone,
}

fn failure(error: Option<JobError>) -> Stop {
    let error = error.map_or_else(
        || CommandError::unknown("it does not say why"),
        |e| CommandError::new(e.code, e.detail),
    );
    error.into()
}

impl Work<'_> {
    fn words(&self) -> Words {
        self.chat.words()
    }

    async fn run(mut self, what: What) -> Result<End, Stop> {
        let text = match what {
            What::Voiceless => return self.voiceless().await,
            What::Text => self.text(None).await?,
            What::Translation => self.translation().await?,
        };
        // Only the original has the button: of a translation there is nothing else to ask for.
        let under = match what {
            What::Text => self.translate_button(&text).await,
            _ => None,
        };
        match self.item.kind {
            MediaKind::Audio => self.lyrics(text, under).await,
            MediaKind::Video => self.captioned(text, under).await,
        }
    }

    /// Keeps the message up to date until something ends. Canceled in the chat, `stop` stops it.
    async fn follow<T: Clone>(
        &mut self,
        news: watch::Receiver<Option<T>>,
        known: impl Fn() -> Option<T>,
        how: impl Fn(&T) -> Option<String>,
        stop: impl FnOnce(),
    ) -> Result<Option<T>, Stop> {
        let (waits, left) = watch::channel(());
        let how = |_: &mut Card, now: &T| how(now);
        let left = Gone::new(left).wait();
        let told = self.chat.tell(self.card, news, known, how, left);
        tokio::pin!(told);
        tokio::select! {
            ended = &mut told => return Ok(ended),
            // At once, also while Telegram does not answer.
            () = self.gone.clone().wait() => stop(),
        }
        // Its message can be on its way, and without its number it would stay there.
        drop(waits);
        told.await;
        Err(Stop::Canceled)
    }

    // ───────────────────────────── The voice ─────────────────────────────

    async fn voiceless(&mut self) -> Result<End, Stop> {
        let output = match self.item.kind {
            MediaKind::Audio => SeparationOutput::Instrumental,
            MediaKind::Video => SeparationOutput::Karaoke,
        };
        let mut asked = false;
        let path = loop {
            let media = PathBuf::from(&self.item.filepath);
            let made = blocking(move || Ok(names::made(&media, output)));
            match made.await? {
                Some(made) => break made,
                None if asked => return Err(changed("what was made is not there").into()),
                None => asked = self.separate(output).await?,
            }
        };
        let label = names::label(output, self.words().english);
        let piece = Piece {
            name: path.clone(),
            path,
            title: format!("{} {label}", self.item.title),
            kind: Some(self.item.kind),
            under: Under::These(Vec::new()),
        };
        match self.send(piece).await {
            Ok(()) => Ok(End::Arrived),
            Err(Stop::Failed(e)) => Ok(self.chat.stays(self.card, e.code)),
            Err(stop) => Err(stop),
        }
    }

    /// Follows a separation to its end. Whether it was of this: the file has one at a time, and the
    /// window could have asked for something else of it. That one is only waited for: how it ends is
    /// not told here, nor is it stopped from here.
    async fn separate(&mut self, output: SeparationOutput) -> Result<bool, Stop> {
        let (telegram, words) = (&self.chat.telegram, self.words());
        let separations = telegram.env.separations()?;
        let request = SeparateRequest {
            item_id: self.item.id,
            outputs: vec![output],
            quality: SeparationQuality::Fast,
        };
        let run = separations.start(request).await?;
        let news = telegram.separations.follow(run.run_id);
        let ours = run.outputs.contains(&output);
        let stop = || {
            if ours {
                let separations = Arc::clone(&separations);
                // It can have files to delete.
                tokio::task::spawn_blocking(move || separations.cancel(&run.run_id));
            }
        };
        let known = || separations.job(&run.run_id);
        let ended = self.follow(news, known, |job| words.separating(job), stop);
        match ended.await? {
            _ if !ours => Ok(false),
            Some(job) if job.stage == SeparationStage::Error => Err(failure(job.error)),
            Some(job) if job.stage == SeparationStage::Canceled => Err(Stop::Canceled),
            _ => Ok(true),
        }
    }

    // ───────────────────────────── The text ─────────────────────────────

    /// What the file says, in `to` or in the language it is in. Made if it is not there.
    async fn text(&mut self, to: Option<&'static str>) -> Result<Written, Stop> {
        let mut asked = false;
        loop {
            match self.written(to).await? {
                Some(text) => return Ok(text),
                None if asked => return Err(changed("what was made is not there").into()),
                None => asked = self.write_down(to).await?,
            }
        }
    }

    async fn written(&self, to: Option<&'static str>) -> Result<Option<Written>, Stop> {
        let (telegram, item) = (Arc::clone(&self.chat.telegram), self.item.clone());
        let found = blocking(move || transcribe::made(telegram.env.history(), &item, to));
        Ok(found.await?)
    }

    /// It goes to the language of ymd, or to the other one if the text is in that already.
    async fn translation(&mut self) -> Result<Written, Stop> {
        let [mine, other] = match self.words().english {
            true => ["en", "es"],
            false => ["es", "en"],
        };
        let original = self.written(None).await?.and_then(|text| text.language);
        if original.as_deref() == Some(mine) {
            return self.text(Some(other)).await;
        }
        match self.text(Some(mine)).await {
            // Nobody knew the language until it was read.
            Err(Stop::Failed(e)) if e.code == ErrorCode::SameLanguage => {
                self.text(Some(other)).await
            }
            done => done,
        }
    }

    /// The same as [`Work::separate`], for a transcript or a translation.
    async fn write_down(&mut self, to: Option<&'static str>) -> Result<bool, Stop> {
        let (telegram, words) = (&self.chat.telegram, self.words());
        let transcripts = telegram.env.transcripts()?;
        let request = TranscribeRequest {
            item_id: self.item.id,
            language: None,
            use_captions: true,
            translate_to: to.map(str::to_owned),
            video: false,
        };
        let run = transcripts.start(request).await?;
        let news = telegram.transcripts.follow(run.run_id);
        // The one with a video goes on after its text.
        let ours = run.translate_to.as_deref() == to && !run.video;
        let known = || transcripts.job(&run.run_id);
        let stop = || {
            if ours {
                transcripts.cancel(&run.run_id);
            }
        };
        let ended = self.follow(news, known, |job| words.writing(job), stop);
        match ended.await? {
            _ if !ours => Ok(false),
            Some(job) if job.stage == TranscriptStage::Error => Err(failure(job.error)),
            Some(job) if job.stage == TranscriptStage::Canceled => Err(Stop::Canceled),
            _ => Ok(true),
        }
    }

    /// Nothing without the Translator, or when it doesn't know the language of the text.
    async fn translate_button(&self, text: &Written) -> Option<Button> {
        let telegram = &self.chat.telegram;
        let known = text.language.as_deref().is_none_or(translator::knows);
        let transcripts = telegram.env.transcripts().ok().filter(|_| known)?;
        if !transcripts.can_translate().await {
            return None;
        }
        let number = telegram.note(|chat| chat.files.keep(self.item.id, None));
        let act = Act::Make(What::Translation);
        Action::File(number.await?, act).button(self.words().translate().into())
    }

    /// Writes the lyrics in the chat. The ones that don't fit in a message go in their file.
    async fn lyrics(&mut self, text: Written, under: Option<Button>) -> Result<End, Stop> {
        let file = text.file.clone();
        let read = blocking(move || files::read(&file).map_err(|e| changed(&e.kind().to_string())));
        let body = read.await?;
        let title = Some(self.item.title.as_str());
        let message = self.words().under(title, &format!("\n{}", body.trim()));
        if message.encode_utf16().count() > MESSAGE_MAX {
            self.send(self.document(text, under)).await?;
            return Ok(End::Arrived);
        }
        let written = tokio::select! {
            written = self.chat.write(&message, under.as_slice()) => written,
            () = self.gone.clone().wait() => return Err(Stop::Canceled),
        };
        let refused = || CommandError::new(ErrorCode::TelegramFailed, "it does not take the text");
        written.map(|_| End::Arrived).ok_or(refused().into())
    }

    /// A text as it is on the disk.
    fn document(&self, text: Written, under: Option<Button>) -> Piece {
        Piece {
            name: text.file.clone(),
            path: text.file,
            title: self.item.title.clone(),
            kind: None,
            under: Under::These(under.into_iter().map(|button| vec![button]).collect()),
        }
    }

    /// Sends the video with its captions in the picture. When that can't be, they go in their file.
    async fn captioned(&mut self, text: Written, under: Option<Button>) -> Result<End, Stop> {
        let _dir = Workshop(self.dir());
        let apart = match self.put_in(&text).await {
            Ok(video) => {
                let media = Path::new(&self.item.filepath);
                let piece = Piece {
                    path: video,
                    name: files::named(media, text.language.as_deref(), "mp4"),
                    title: self.item.title.clone(),
                    kind: Some(MediaKind::Video),
                    under: Under::These(under.iter().map(|b| vec![b.clone()]).collect()),
                };
                match self.send(piece).await {
                    Ok(()) => return Ok(End::Arrived),
                    // It fitted until Telegram stopped taking the data of the app.
                    Err(Stop::Failed(e))
                        if matches!(
                            e.code,
                            ErrorCode::TelegramTooLarge | ErrorCode::TelegramApi
                        ) =>
                    {
                        Apart::Large
                    }
                    Err(stop) => return Err(stop),
                }
            }
            Err(Kept::Apart(why)) => why,
            Err(Kept::Stopped(stop)) => return Err(stop),
        };
        self.send(self.document(text, under)).await?;
        let (words, state) = (self.words(), self.words().apart(apart));
        Ok(End::Says(self.card.text(words, state)))
    }

    fn dir(&self) -> PathBuf {
        let tmp = self.chat.telegram.env.tmp_dir();
        tmp.join(self.dir.to_string())
    }

    /// Makes the video with its captions.
    async fn put_in(&mut self, text: &Written) -> Result<PathBuf, Kept> {
        let (telegram, words) = (&self.chat.telegram, self.words());
        let (gone, dir) = (self.gone.clone(), self.dir());
        let video = Path::new(&self.item.filepath);
        let tools = telegram.env.tools().await;
        let about = media::look(video, &tools, gone.clone().wait()).await?;
        let (Some(duration), Some(frame)) = (about.duration, about.frame) else {
            log::warn!("telegram: FFprobe does not say what the video is like");
            return Err(Kept::Apart(Apart::Failed));
        };
        let shape = Shape::of(duration, telegram.limits()).map_err(|why| match why {
            Unfit::Long => Apart::Long,
            Unfit::Large => Apart::Large,
        })?;
        let (file, folder) = (text.file.clone(), dir.clone());
        let cues = blocking(move || {
            std::fs::create_dir_all(&folder).map_err(CommandError::unknown)?;
            let body = files::read(&file).map_err(|e| changed(&e.kind().to_string()))?;
            Ok(cues::parse("srt", &body, (duration * 1000.0) as u64).unwrap_or_default())
        });
        let work = captions::Work {
            video,
            duration,
            frame,
            cues: cues.await?,
            shape,
            dir: &dir,
        };
        // It is as heavy as what the add-ons do, and waits in the same line.
        let ticket = runs::take_ticket(telegram.env.transcripts()?.turn());
        let (tell, news) = watch::channel(Some(Putting::Waiting));
        let making = async {
            let turn = tokio::select! {
                turn = ticket => turn,
                () = gone.clone().wait() => return Err(Stop::Canceled),
            };
            tell.send_replace(Some(Putting::At(0.0)));
            let progress = |share| {
                tell.send_replace(Some(Putting::At(share)));
            };
            let made = captions::put_in(work, &tools, progress, gone.clone().wait()).await;
            drop(turn);
            made
        };
        let making = async {
            let made = making.await;
            tell.send_replace(Some(Putting::Over));
            made
        };
        let how = |_: &mut Card, now: &Putting| match now {
            Putting::Waiting => Some(words.waiting().into()),
            Putting::At(share) => Some(words.putting_in(*share)),
            Putting::Over => None,
        };
        // Canceled, it ends when the work does.
        let telling = self.chat.tell(self.card, news, || None, how, pending());
        let (made, _) = tokio::join!(making, telling);
        made.map_err(|stop| match stop {
            Stop::Canceled => Kept::Stopped(Stop::Canceled),
            Stop::Failed(e) => {
                let code = wire_name(&e.code);
                log::warn!("telegram: the captions did not get in the picture: {code}");
                Kept::Apart(Apart::Failed)
            }
        })
    }

    /// Sends something and follows it. If it fails, says why.
    async fn send(&mut self, piece: Piece) -> Result<(), Stop> {
        let (telegram, words) = (&self.chat.telegram, self.words());
        let run = telegram.dispatch_piece(self.item.id, piece)?.run_id;
        let news = telegram.files.follow(run);
        let known = || telegram.sending(&run);
        let stop = || telegram.cancel_send(&run);
        let ended = self.follow(news, known, |send| words.sending(send), stop);
        match ended.await? {
            Some(send) if send.stage == TelegramSendStage::Error => {
                // Nobody sees it in the window, to forget it.
                telegram.cancel_send(&run);
                Err(failure(send.error))
            }
            Some(send) if send.stage == TelegramSendStage::Canceled => Err(Stop::Canceled),
            _ => Ok(()),
        }
    }
}

/// Why there is no video with its captions.
enum Kept {
    /// They go in their own file.
    Apart(Apart),
    Stopped(Stop),
}

impl From<Apart> for Kept {
    fn from(why: Apart) -> Self {
        Self::Apart(why)
    }
}

impl From<Stop> for Kept {
    fn from(stop: Stop) -> Self {
        Self::Stopped(stop)
    }
}

impl From<CommandError> for Kept {
    fn from(error: CommandError) -> Self {
        Self::Stopped(error.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_written_down_and_read_again() {
        for what in [What::Voiceless, What::Text, What::Translation] {
            let chat = Memory {
                errands: vec![Errand {
                    id: JobId::new_v4(),
                    item: 7,
                    what,
                    message: Some(4),
                    arrived: true,
                }],
                ..Memory::default()
            };
            let json = serde_json::to_string(&chat).unwrap();
            let again: Memory = serde_json::from_str(&json).unwrap();
            assert_eq!(again.errands[0].what, what, "{json}");
            assert_eq!(serde_json::to_string(&again).unwrap(), json);
        }
        // The one of a version that had none.
        let old: Memory = serde_json::from_str("{}").unwrap();
        assert!(old.errands.is_empty());
    }
}
