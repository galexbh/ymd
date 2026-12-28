//! The voice and the music apart, on this computer: runs `ymd-separate` and checks what it leaves.
//! Its `PROTOCOL.md` describes the conversation.

use crate::addon::program::{self, Failure, Limits, Lines, Silence, PROTOCOL};
use crate::addon::{blocking, Stop};
use crate::model::{CommandError, ErrorCode};
use serde::Deserialize;
use std::future::Future;
use std::path::{Path, PathBuf};
use tokio::io::AsyncRead;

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
    Ready {
        protocol: u32,
        total: u64,
    },
    Progress {
        done: u64,
    },
    Done,
    Error {
        kind: String,
        #[serde(default)]
        detail: String,
    },
    Probe {
        protocol: u32,
        gpu: bool,
    },
    /// Something a later version adds.
    #[serde(other)]
    Other,
}

fn failed(why: &str) -> Failure {
    Failure::Failed(format!("{NAME} {why}"))
}

fn silence(why: Silence, started: bool) -> Failure {
    match why {
        Silence::Over => failed("ended without a word"),
        Silence::TooLong if started => failed("stopped answering"),
        Silence::TooLong => failed("took too long to load the model"),
        Silence::Senseless(why) => failed(&why),
    }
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
            Err(why) => Err(silence(why, false)),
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
    mut progress: impl FnMut(f64),
    cancel: impl Future<Output = ()>,
) -> Result<Tracks, Stop> {
    let mut command = crate::process::command(req.exe);
    command.args(["--protocol", "1", "--backend", "auto", "--audio"]);
    command.arg(req.audio).arg("--model").arg(req.model);
    command.arg("--out").arg(req.out);
    let done = program::run(
        NAME,
        &mut command,
        |out| listen(out, req.limits, &mut progress),
        cancel,
    );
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

/// Reads the program until it says how it ended.
async fn listen(
    out: impl AsyncRead + Unpin,
    limits: Limits,
    progress: &mut impl FnMut(f64),
) -> Result<Option<()>, Failure> {
    let mut lines = Lines::new(out, limits.ready);
    let mut whole = None;
    let mut so_far = 0;
    loop {
        let event = match lines.next().await {
            Ok(event) => event,
            Err(Silence::Over) => return Ok(None),
            Err(why) => return Err(silence(why, whole.is_some())),
        };
        match (event, whole) {
            (Event::Ready { protocol, .. }, _) if protocol != PROTOCOL => {
                return Err(failed(&format!("speaks protocol {protocol}")));
            }
            (Event::Ready { .. }, Some(_)) => return Err(failed("started twice")),
            (Event::Ready { total, .. }, None) => {
                whole = Some(total.max(1));
                lines.wait_again(limits.quiet);
                progress(0.0);
            }
            (Event::Progress { .. } | Event::Done, None) => {
                return Err(failed("did not say that it started"));
            }
            (Event::Progress { done }, Some(total)) if done > so_far => {
                so_far = done;
                lines.wait_again(limits.quiet);
                progress((done as f64 / total as f64).min(1.0));
            }
            (Event::Done, Some(_)) => return Ok(Some(())),
            (Event::Error { kind, detail }, _) => return Err(error(&kind, &detail)),
            (Event::Progress { .. } | Event::Probe { .. } | Event::Other, _) => {}
        }
    }
}
