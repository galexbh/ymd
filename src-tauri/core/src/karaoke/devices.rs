//! What microphones and speakers there are. It opens none.
//!
//! Their names can have that of a person, so no error quotes them.

use super::talk::{self, failed, NAME};
use crate::addon::program::{self, Failure, Lines, Silence, PROTOCOL};
use crate::model::{SoundDevice, SoundDevices};
use serde::Deserialize;
use std::future::Future;
use std::path::Path;
use std::time::Duration;
use tokio::process::ChildStdout;

/// The most that there can be of each, and the longest name that is shown.
const MOST: usize = 64;
const NAME_CHARS: usize = 120;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Said {
    Devices {
        protocol: u32,
        microphones: Vec<Device>,
        outputs: Vec<Device>,
    },
    Done,
    Error {
        kind: String,
        #[serde(default)]
        detail: String,
    },
    /// Something a later version adds.
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Device {
    id: String,
    name: String,
    #[serde(default)]
    default: bool,
}

/// Those that can be used, with a name that can be shown.
fn usable(devices: Vec<Device>) -> Vec<SoundDevice> {
    let usable = devices.into_iter().filter(|one| talk::is_device(&one.id));
    let usable = usable.map(|Device { id, name, default }| {
        let name = name.chars().filter(|c| !c.is_control());
        let name: String = name.take(NAME_CHARS).collect();
        SoundDevice {
            id,
            name: name.trim().to_owned(),
            default,
        }
    });
    usable.take(MOST).collect()
}

async fn listen(out: ChildStdout, limit: Duration) -> Result<Option<SoundDevices>, Failure> {
    let mut lines = Lines::new(out, limit);
    let mut found = None;
    loop {
        match lines.next::<Said>().await {
            Ok(Said::Devices { protocol, .. }) if protocol != PROTOCOL => {
                return Err(failed(&format!("speaks protocol {protocol}")));
            }
            Ok(Said::Devices {
                microphones,
                outputs,
                ..
            }) => {
                found = Some(SoundDevices {
                    microphones: usable(microphones),
                    outputs: usable(outputs),
                });
            }
            Ok(Said::Done) => return Ok(found),
            Ok(Said::Error { kind, detail }) => return Err(talk::error(&kind, &detail)),
            Ok(Said::Other) => {}
            Err(Silence::Over) => return Ok(None),
            Err(Silence::TooLong) => return Err(failed("took too long to look for devices")),
            Err(Silence::Senseless(why)) => return Err(failed(&why)),
        }
    }
}

pub async fn find(
    exe: &Path,
    limit: Duration,
    cancel: impl Future<Output = ()>,
) -> Result<SoundDevices, Failure> {
    let mut command = crate::process::command(exe);
    command.args(["devices", "--protocol", "1"]);
    program::run(NAME, &mut command, |out| listen(out, limit), cancel).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn only_what_can_be_used_and_shown_is_left() {
        let device = |id: &str, name: &str| Device {
            id: id.into(),
            name: name.into(),
            default: false,
        };
        let long = "ñ".repeat(500);
        let mut devices = vec![
            device("", "nobody"),
            device("a\u{7}", "a bell"),
            device("one", " Micrófono\n(USB) "),
            device("two", &long),
        ];
        devices.extend((0..100).map(|n| device(&n.to_string(), "more")));
        let usable = usable(devices);
        assert_eq!(usable.len(), MOST);
        assert_eq!(
            (usable[0].id.as_str(), usable[0].name.as_str()),
            ("one", "Micrófono(USB)")
        );
        assert_eq!(usable[1].name.chars().count(), NAME_CHARS);
    }
}
