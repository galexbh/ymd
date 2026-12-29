//! What gets a song ready: runs `ymd-karaoke prepare`. Its `PROTOCOL.md` describes the conversation.

use crate::addon::program::{self, Failure, Limits};
use crate::addon::Stop;
use crate::model::{CommandError, ErrorCode};
use std::future::Future;
use std::path::Path;

const NAME: &str = "the karaoke program";

pub struct Request<'a> {
    pub exe: &'a Path,
    /// The two tracks as the separator leaves them.
    pub voice: &'a Path,
    pub music: &'a Path,
    /// A folder that is there and has nothing.
    pub out: &'a Path,
    pub limits: Limits,
}

fn error(kind: &str, detail: &str) -> Failure {
    let detail = program::detail(&format!("{kind}: {detail}"));
    match kind {
        "disk" => Failure::Stopped(CommandError::new(ErrorCode::DiskFull, detail).into()),
        _ => Failure::Failed(detail),
    }
}

/// Finds the notes and the beat, and compresses the two tracks. `progress` gets how much is done,
/// from 0 to 1.
pub async fn prepare(
    req: &Request<'_>,
    progress: impl FnMut(f64),
    cancel: impl Future<Output = ()>,
) -> Result<(), Stop> {
    let mut command = crate::process::command(req.exe);
    command.args(["prepare", "--protocol", "1", "--voice"]);
    command.arg(req.voice).arg("--instrumental").arg(req.music);
    command.arg("--out").arg(req.out);
    let done = program::count(NAME, &mut command, req.limits, progress, error, cancel);
    done.await.map_err(|failure| match failure {
        Failure::Stopped(stop) => stop,
        Failure::Broken(why) | Failure::Failed(why) => {
            CommandError::new(ErrorCode::KaraokeFailed, why).into()
        }
    })
}
