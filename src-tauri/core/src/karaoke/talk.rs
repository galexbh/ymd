//! Runs `ymd-karaoke` for what takes orders while it works: a song, or a microphone that is being
//! tried. Its `PROTOCOL.md` describes the conversation.
//!
//! What it does ends when nobody can give it orders any more, so dropping its input closes the
//! microphone. One that doesn't do it right away, or that says something else, is closed from here.

use crate::addon::program::{self, Failure, Lines, Silence};
use crate::addon::{Gone, Stop};
use crate::model::{CommandError, ErrorCode};
use futures_util::{stream, Stream};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::future::Future;
use std::ops::RangeInclusive;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::{ChildStdin, ChildStdout, Command};

pub const NAME: &str = "the karaoke program";

/// How late a voice can come, in milliseconds. The program takes no other.
pub const DELAYS: RangeInclusive<i32> = -500..=1000;
/// The longest name that a device has for the program.
const DEVICE_CHARS: usize = 512;
/// What it has to let go of the microphone once nobody can give it orders.
const LETS_GO: Duration = Duration::from_secs(1);

pub fn failed(why: &str) -> Failure {
    Failure::Failed(format!("{NAME} {why}"))
}

/// What it could not do, with the code that tells what to do about it.
pub fn error(kind: &str, detail: &str) -> Failure {
    let detail = program::detail(&format!("{kind}: {detail}"));
    let code = match kind {
        "song" => ErrorCode::SongDamaged,
        "microphone" => ErrorCode::MicrophoneFailed,
        "permission" => ErrorCode::MicrophoneBlocked,
        "output" => ErrorCode::SpeakersFailed,
        "unheard" => ErrorCode::DelayUnheard,
        _ => return Failure::Failed(detail),
    };
    Failure::Stopped(CommandError::new(code, detail).into())
}

/// Whether it can be what the program calls a device.
pub fn is_device(id: &str) -> bool {
    !id.is_empty() && id.chars().take(DEVICE_CHARS + 1).count() <= DEVICE_CHARS && !has_control(id)
}

/// How something that is on or off is said in an argument.
pub fn on_or_off(on: bool) -> &'static str {
    if on {
        "1"
    } else {
        "0"
    }
}

pub fn has_control(text: &str) -> bool {
    text.contains(char::is_control)
}

/// What a voice can be. Anything else is not from the program that ymd knows.
pub fn is_voice(note: Option<f64>, level: f64) -> bool {
    let notes = super::melody::NOTES;
    let notes = f64::from(*notes.start())..=f64::from(*notes.end());
    note.is_none_or(|note| notes.contains(&note)) && (0.0..=1.0).contains(&level)
}

/// Runs the program with normal priority: neither what it plays nor what it hears can wait for
/// anything else. `talk` gets both ends of the conversation, until it is over or `gone`.
pub async fn with<T, F>(
    mut command: Command,
    talk: impl FnOnce(ChildStdin, ChildStdout) -> F,
    gone: Gone,
) -> Result<T, Failure>
where
    F: Future<Output = Result<T, Failure>>,
{
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| failed(&format!("could not start: {e}")))?;
    let (Some(input), Some(out)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(failed("cannot be talked to"));
    };
    let ended = tokio::select! {
        ended = talk(input, out) => ended,
        () = gone.wait() => Err(Failure::Stopped(Stop::Canceled)),
    };
    // Without anybody to give it orders, it ends by itself. One that went wrong may not, and whoever
    // sings is waiting to know.
    let closed = matches!(&ended, Ok(_) | Err(Failure::Stopped(_)))
        && tokio::time::timeout(LETS_GO, child.wait()).await.is_ok();
    if !closed {
        // It starts no other program, so nobody waits for those to be found first. It only fails if
        // it has just ended.
        let _ = child.kill().await;
    }
    ended
}

/// What the program says, one thing after another. A line that is half read stays in here while
/// something else happens. How long it may be quiet is for who listens to count: in pause it says
/// nothing, for as long as it lasts.
pub fn said<T: DeserializeOwned>(out: ChildStdout) -> impl Stream<Item = Result<T, Silence>> {
    let lines = Lines::new(out, Duration::MAX);
    stream::unfold(lines, |mut lines| async {
        Some((lines.next::<T>().await, lines))
    })
}

/// What it says, or why it says nothing more.
pub fn heard<T>(line: Option<Result<T, Silence>>) -> Result<T, Failure> {
    match line {
        Some(Ok(said)) => Ok(said),
        Some(Err(Silence::Senseless(why))) => Err(failed(&why)),
        Some(Err(Silence::Over | Silence::TooLong)) | None => Err(failed("ended without a word")),
    }
}

/// Whether the program could take the order.
pub async fn send(
    input: &mut ChildStdin,
    order: &impl Serialize,
    limit: Duration,
) -> Result<bool, Failure> {
    let mut line = serde_json::to_vec(order).map_err(|e| failed(&e.to_string()))?;
    line.push(b'\n');
    let write = async {
        input.write_all(&line).await?;
        input.flush().await
    };
    match tokio::time::timeout(limit, write).await {
        Ok(written) => Ok(written.is_ok()),
        Err(_) => Err(failed("does not read what it is asked")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_a_short_line() {
        for id in ["wasapi:{0.0.1.00000000}.{a}", "ALSA: hw:0", "Micrófono"] {
            assert!(is_device(id), "{id}");
        }
        let long = "a".repeat(DEVICE_CHARS + 1);
        for id in ["", "a\nb", "a\0", long.as_str()] {
            assert!(!is_device(id), "{id:?}");
        }
    }

    #[test]
    fn a_voice_is_within_what_can_be_sung() {
        for (note, level) in [(None, 0.0), (Some(57.12), 0.61), (Some(0.0), 1.0)] {
            assert!(is_voice(note, level), "{note:?} {level}");
        }
        for (note, level) in [
            (Some(-1.0), 0.5),
            (Some(151.0), 0.5),
            (Some(f64::NAN), 0.5),
            (None, 1.1),
            (None, -0.1),
            (None, f64::NAN),
        ] {
            assert!(!is_voice(note, level), "{note:?} {level}");
        }
    }
}
