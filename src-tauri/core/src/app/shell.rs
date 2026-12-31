//! What ymd needs from the program it lives in: Tauri in the app (`shell.rs`), a fake one in the
//! tests. Nothing else in ymd knows that there is a window.

use crate::model::{
    CmdResult, DepProgress, DepsReport, Job, JobId, KaraokePrep, QueueSchedule, Room, RoomServer,
    SeparationJob, SingState, SingVoice, SoundCheck, TelegramSend, TelegramStatus, TranscriptJob,
    EVT_CLOSING_WITH_ROOM, EVT_DEPS_CHANGED, EVT_DEPS_PROGRESS, EVT_FILES_DROPPED, EVT_FILES_OVER,
    EVT_FULL_SCREEN, EVT_HIDDEN_TO_TRAY, EVT_JOB_REMOVED, EVT_JOB_UPDATE, EVT_KARAOKE_CHECK,
    EVT_KARAOKE_PREP, EVT_KARAOKE_SING, EVT_KARAOKE_SONGS, EVT_KARAOKE_VOICE, EVT_OPEN_URL,
    EVT_QUEUE_SCHEDULE, EVT_ROOM_SERVER, EVT_ROOM_UPDATE, EVT_SEPARATION_UPDATE, EVT_TELEGRAM_SEND,
    EVT_TELEGRAM_STATUS, EVT_TRANSCRIPT_UPDATE,
};
use serde::Serialize;
use std::path::Path;

pub trait Shell: Send + Sync + 'static {
    /// Tells the window something. It must not call back into ymd nor wait: some lists are held
    /// meanwhile, so that what happens is told in order.
    fn emit(&self, event: Event<'_>);
    /// The language of the system, such as `es-HN`.
    fn locale(&self) -> Option<String>;
    /// The text of the clipboard. Nothing while the window is hidden: nobody sees then that ymd
    /// is looking. May block.
    fn clipboard(&self) -> Option<String>;
    fn clear_clipboard(&self);
    /// Opens a page in the browser. May block, as the next two.
    fn open_page(&self, page: &str) -> CmdResult<()>;
    fn open_folder(&self, folder: &Path) -> CmdResult<()>;
    /// Shows a file in the folder it is in.
    fn show_file(&self, file: &Path) -> CmdResult<()>;
}

/// Everything the window is told. It serializes as its payload.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(untagged)]
pub enum Event<'a> {
    Job(&'a Job),
    JobRemoved(&'a JobId),
    QueueSchedule(&'a QueueSchedule),
    Transcript(&'a TranscriptJob),
    Separation(&'a SeparationJob),
    KaraokePrep(&'a KaraokePrep),
    KaraokeSongs,
    KaraokeSing(&'a SingState),
    KaraokeVoice(&'a SingVoice),
    KaraokeCheck(&'a SoundCheck),
    TelegramStatus(&'a TelegramStatus),
    TelegramSend(&'a TelegramSend),
    RoomServer(&'a RoomServer),
    Room(&'a Room),
    DepProgress(&'a DepProgress),
    DepsChanged(&'a DepsReport),
    OpenUrl,
    HiddenToTray,
    ClosingWithRoom,
    FullScreen(bool),
    FilesOver(bool),
    FilesDropped,
}

impl Event<'_> {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Job(_) => EVT_JOB_UPDATE,
            Self::JobRemoved(_) => EVT_JOB_REMOVED,
            Self::QueueSchedule(_) => EVT_QUEUE_SCHEDULE,
            Self::Transcript(_) => EVT_TRANSCRIPT_UPDATE,
            Self::Separation(_) => EVT_SEPARATION_UPDATE,
            Self::KaraokePrep(_) => EVT_KARAOKE_PREP,
            Self::KaraokeSongs => EVT_KARAOKE_SONGS,
            Self::KaraokeSing(_) => EVT_KARAOKE_SING,
            Self::KaraokeVoice(_) => EVT_KARAOKE_VOICE,
            Self::KaraokeCheck(_) => EVT_KARAOKE_CHECK,
            Self::TelegramStatus(_) => EVT_TELEGRAM_STATUS,
            Self::TelegramSend(_) => EVT_TELEGRAM_SEND,
            Self::RoomServer(_) => EVT_ROOM_SERVER,
            Self::Room(_) => EVT_ROOM_UPDATE,
            Self::DepProgress(_) => EVT_DEPS_PROGRESS,
            Self::DepsChanged(_) => EVT_DEPS_CHANGED,
            Self::OpenUrl => EVT_OPEN_URL,
            Self::HiddenToTray => EVT_HIDDEN_TO_TRAY,
            Self::ClosingWithRoom => EVT_CLOSING_WITH_ROOM,
            Self::FullScreen(_) => EVT_FULL_SCREEN,
            Self::FilesOver(_) => EVT_FILES_OVER,
            Self::FilesDropped => EVT_FILES_DROPPED,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, to_value};

    #[test]
    fn an_event_is_its_payload() {
        let schedule = QueueSchedule { start_at: None };
        let event = Event::QueueSchedule(&schedule);
        assert_eq!(event.name(), "queue://schedule");
        assert_eq!(to_value(event).unwrap(), to_value(&schedule).unwrap());

        let id = JobId::nil();
        assert_eq!(
            to_value(Event::JobRemoved(&id)).unwrap(),
            json!(id.to_string())
        );
        assert_eq!(to_value(Event::FullScreen(true)).unwrap(), json!(true));
        // What Tauri sends for `()`.
        for event in [Event::OpenUrl, Event::KaraokeSongs, Event::FilesDropped] {
            assert_eq!(to_value(event).unwrap(), to_value(()).unwrap());
        }
    }
}
