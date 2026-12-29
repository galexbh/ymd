//! The voice and the music apart, on this computer: runs `ymd-separate` and checks what it leaves.
//! Its `PROTOCOL.md` describes the conversation.

use crate::addon::program::{self, Failure, Limits, Lines, Silence, PROTOCOL};
use crate::addon::{blocking, Stop};
use crate::model::{CommandError, ErrorCode};
use serde::Deserialize;
use std::future::Future;
use std::path::{Path, PathBuf};

const NAME: &str = "the separator";

pub struct Request<'a> {
    pub exe: &'a Path,
    pub model: &'a Path,
    /// Samples as [`super::media`] leaves them.
    pub audio: &'a Path,
    /// A folder that is there, for the two tracks.
    pub out: &'a Path,
    pub limits: Limits,
}

/// Samples like those of the audio, and as many.
#[derive(Debug)]
pub struct Tracks {
    pub voice: PathBuf,
    pub music: PathBuf,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Event {
    Probe { protocol: u32, gpu: bool },
}

fn failed(why: &str) -> Failure {
    Failure::Failed(format!("{NAME} {why}"))
}

fn error(kind: &str, detail: &str) -> Failure {
    let detail = program::detail(&format!("{kind}: {detail}"));
    match kind {
        "disk" => Failure::Stopped(CommandError::new(ErrorCode::DiskFull, detail).into()),
        _ => Failure::Failed(detail),
    }
}

/// Whether there is a graphics card the large model can use. `cancel` ends when nobody wants to
/// know it any more.
pub async fn has_graphics(exe: &Path, limits: Limits, cancel: impl Future<Output = ()>) -> bool {
    let mut command = crate::process::command(exe);
    command.args(["--protocol", "1", "--probe"]);
    let listen = |out| async move {
        let mut lines = Lines::new(out, limits.ready);
        match lines.next().await {
            Ok(Event::Probe { protocol, gpu }) if protocol == PROTOCOL => Ok(Some(gpu)),
            Ok(_) => Err(failed("answered something else")),
            Err(Silence::Over) => Err(failed("ended without a word")),
            Err(Silence::TooLong) => Err(failed("took too long to answer")),
            Err(Silence::Senseless(why)) => Err(failed(&why)),
        }
    };
    match program::run(NAME, &mut command, listen, cancel).await {
        Ok(gpu) => gpu,
        Err(Failure::Broken(why) | Failure::Failed(why)) => {
            log::warn!("separation: cannot tell about the graphics card: {why}");
            false
        }
        Err(Failure::Stopped(_)) => false,
    }
}

/// Splits `req.audio`. `progress` gets how much is done, from 0 to 1, since it began to work.
pub async fn separate(
    req: &Request<'_>,
    progress: impl FnMut(f64),
    cancel: impl Future<Output = ()>,
) -> Result<Tracks, Stop> {
    let mut command = crate::process::command(req.exe);
    command.args(["--protocol", "1", "--backend", "auto", "--audio"]);
    command.arg(req.audio).arg("--model").arg(req.model);
    command.arg("--out").arg(req.out);
    let done = program::count(NAME, &mut command, req.limits, progress, error, cancel);
    match done.await {
        Ok(()) => {}
        Err(Failure::Stopped(stop)) => return Err(stop),
        Err(Failure::Broken(why) | Failure::Failed(why)) => {
            return Err(CommandError::new(ErrorCode::SeparateFailed, why).into())
        }
    }
    let tracks = Tracks {
        voice: req.out.join("voice.pcm"),
        music: req.out.join("instrumental.pcm"),
    };
    let (audio, voice, music) = (
        req.audio.to_path_buf(),
        tracks.voice.clone(),
        tracks.music.clone(),
    );
    blocking(move || {
        let size = |file: &Path| {
            let meta = std::fs::symlink_metadata(file).ok()?;
            meta.is_file().then_some(meta.len())
        };
        let whole = size(&audio);
        if whole.is_none() || size(&voice) != whole || size(&music) != whole {
            let why = format!("{NAME} did not leave tracks as long as the song");
            return Err(CommandError::new(ErrorCode::SeparateFailed, why));
        }
        Ok(())
    })
    .await?;
    Ok(tracks)
}
