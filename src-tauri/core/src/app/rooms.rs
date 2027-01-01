//! The view of the live app that the online rooms have.

use super::shell::Event;
use super::Core;
use crate::addon::Later;
use crate::history::History;
use crate::model::{
    CmdResult, CommandError, EnqueueRequest, ErrorCode, JobId, MediaKind, Room, Settings,
};
use crate::rooms::invite::ServerName;
use crate::rooms::{Host, RoomsEnv};
use crate::settings;
use std::path::PathBuf;

/// For whoever usually downloads videos: Karaoke only takes the sound.
const SONG_PRESET: &str = "m4a";

/// The preset that a song of a room is downloaded with: the usual one of the person, if it is of
/// sound.
fn song_preset(settings: &Settings) -> String {
    let usual = settings::preset(settings, &settings.default_preset_id);
    let usual = usual.filter(|preset| preset.kind == MediaKind::Audio);
    let id = usual.map_or_else(|| SONG_PRESET.to_owned(), |preset| preset.id.clone());
    if settings.use_download_archive {
        // The archive leaves out what was downloaded once, and this is not in the catalog.
        return settings::other_id(settings, &id).unwrap_or(id);
    }
    id
}

impl RoomsEnv for Core {
    fn host(&self) -> Later<'_, CmdResult<Host>> {
        Box::pin(async {
            let there = self.work(|works| &works.cloud)?.server().await?;
            let server = ServerName::parse(&there.host).ok_or_else(|| {
                let why = "the address that there is of the server makes no sense";
                CommandError::new(ErrorCode::RoomServerMissing, why)
            })?;
            let key = there.key.secret().to_owned();
            Ok(Host { server, key })
        })
    }
    fn history(&self) -> &History {
        &self.history
    }
    fn songs_dir(&self) -> PathBuf {
        self.paths().songs_dir()
    }
    fn download<'a>(&'a self, url: &'a str) -> Later<'a, CmdResult<JobId>> {
        Box::pin(async move {
            let request = EnqueueRequest {
                url: url.to_owned(),
                preset_id: song_preset(&self.settings()),
                playlist_items: None,
                output_dir: None,
                video_password: None,
                twofactor: None,
                title: None,
                thumbnail: None,
                clip: None,
                album: None,
            };
            Ok(self.queue()?.enqueue(request).await?.id)
        })
    }
    fn changed(&self, room: &Room) {
        self.shell.emit(Event::Room(room));
    }
}
