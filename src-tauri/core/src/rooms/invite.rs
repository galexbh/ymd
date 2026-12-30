//! What an invitation is: `https://ymd-rooms.<account>.workers.dev/#<room>.<door>.<secret>`.
//!
//! - It comes from somebody else, so it is only good if it goes to a server of Cloudflare's Workers
//!   and to nothing more: no other address, port, path nor user.
//! - What goes after `#` never gets to the server by itself. The room and the door are told to it;
//!   the secret, to nobody: what is said in the room is sealed with it ([`super::seal`]).
//! - None of this has `Debug`: whoever has an invitation can call.

use crate::model::{CmdResult, CommandError, ErrorCode};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use url::{Host, Url};

/// Where every server of a room is, under the name that its owner has in Cloudflare.
const HOME: &str = ".workers.dev";
/// The longest text looked at, and the longest name of a server.
const TEXT_MAX: usize = 512;
const NAME_MAX: usize = 128;

pub const ROOM: usize = 16;
pub const SECRET: usize = 32;

pub fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// The bytes of `text`, if they are exactly `N` and there is no other way to write them.
fn decode<const N: usize>(text: &str) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    // One of another length does not fit, or leaves something out.
    let written = URL_SAFE_NO_PAD.decode_slice(text, &mut bytes).ok()?;
    (written == N).then_some(bytes)
}

fn random<const N: usize>() -> CmdResult<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes)
        .map_err(|e| CommandError::unknown(format!("there is nothing random: {e}")))?;
    Ok(bytes)
}

/// The name of a server, such as `ymd-rooms.ana.workers.dev`. No log gets it.
#[derive(Clone, PartialEq, Eq)]
pub struct ServerName(String);

impl ServerName {
    /// `name` if it is that of a Worker: its own name, that of the account and Cloudflare's.
    pub fn parse(name: &str) -> Option<Self> {
        let own = name.strip_suffix(HOME)?;
        let label = |label: &str| {
            let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
            // What begins with `xn--` is written with other letters, and can look like another name.
            !label.is_empty()
                && label.bytes().all(plain)
                && !label.starts_with(['-'])
                && !label.starts_with("xn--")
        };
        let two = own.split('.').count() == 2 && own.split('.').all(label);
        (two && name.len() <= NAME_MAX).then(|| Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Which room of the server.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RoomId(pub(super) [u8; ROOM]);

impl RoomId {
    pub fn text(&self) -> String {
        encode(&self.0)
    }
}

/// What lets somebody call. It changes when a person is put out.
#[derive(Clone, PartialEq, Eq)]
pub struct Door(String);

impl Door {
    pub fn fresh() -> CmdResult<Self> {
        Ok(Self(encode(&random::<ROOM>()?)))
    }

    pub fn text(&self) -> &str {
        &self.0
    }
}

/// What the key of the room is made of. The server never sees it.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(pub(super) [u8; SECRET]);

#[derive(Clone, PartialEq, Eq)]
pub struct Invitation {
    pub server: ServerName,
    pub room: RoomId,
    pub door: Door,
    pub secret: Secret,
}

fn wrong(why: &str) -> CommandError {
    CommandError::new(ErrorCode::RoomInvitation, why)
}

impl Invitation {
    /// To a new room of `server`.
    pub fn fresh(server: ServerName) -> CmdResult<Self> {
        Ok(Self {
            server,
            room: RoomId(random()?),
            door: Door::fresh()?,
            secret: Secret(random()?),
        })
    }

    /// What somebody pasted. Why it is not good never quotes it.
    pub fn parse(text: &str) -> CmdResult<Self> {
        let text = text.trim();
        if text.len() > TEXT_MAX {
            return Err(wrong("it is too long"));
        }
        let url = Url::parse(text).map_err(|_| wrong("it is not an address"))?;
        let nothing_else = url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none();
        let server = match url.host() {
            Some(Host::Domain(name)) if nothing_else => ServerName::parse(name),
            _ => None,
        };
        let server = server.ok_or_else(|| wrong("it goes to another kind of server"))?;
        let mut pieces = url.fragment().unwrap_or_default().split('.');
        let mut piece = || pieces.next().unwrap_or_default();
        let (room, door, secret) = (piece(), piece(), piece());
        let whole = || {
            Some(Self {
                server,
                room: RoomId(decode(room)?),
                door: Door(encode(&decode::<ROOM>(door)?)),
                secret: Secret(decode(secret)?),
            })
        };
        let whole = whole().filter(|_| pieces.next().is_none());
        whole.ok_or_else(|| wrong("a piece of it is missing"))
    }

    /// To the same room, for who was not put out of it.
    pub fn with_other_door(&self) -> CmdResult<Self> {
        let door = Door::fresh()?;
        Ok(Self {
            door,
            ..self.clone()
        })
    }

    pub fn link(&self) -> String {
        let (room, secret) = (self.room.text(), encode(&self.secret.0));
        let (server, door) = (self.server.as_str(), self.door.text());
        format!("https://{server}/#{room}.{door}.{secret}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server() -> ServerName {
        ServerName::parse("ymd-rooms.ana.workers.dev").unwrap()
    }

    #[test]
    fn an_invitation_is_read_as_it_was_written() {
        let invitation = Invitation::fresh(server()).unwrap();
        let link = invitation.link();
        assert!(Invitation::parse(&format!("  {link}\n")).unwrap() == invitation);
        let pieces: Vec<_> = link.split_once('#').unwrap().1.split('.').collect();
        assert_eq!(
            pieces.iter().map(|p| p.len()).collect::<Vec<_>>(),
            [22, 22, 43]
        );
        assert!(Invitation::fresh(server()).unwrap() != invitation);
    }

    /// S6. Nor does the reason say what was in it.
    #[test]
    fn an_invitation_cannot_lead_elsewhere() {
        let good = Invitation::fresh(server()).unwrap().link();
        let rest = good.split_once("/#").unwrap().1;
        let to = |place: &str| format!("{place}/#{rest}");
        let long = to(&format!(
            "https://ymd-rooms.{}.workers.dev",
            "a".repeat(200)
        ));
        for text in [
            to("http://ymd-rooms.ana.workers.dev"),
            to("https://ymd-rooms.ana.workers.dev.evil.com"),
            to("https://evil.com"),
            to("https://ana.workers.dev"),
            to("https://workers.dev"),
            to("https://a.ymd-rooms.ana.workers.dev"),
            to("https://127.0.0.1"),
            to("https://ymd-rooms.ana.workers.dev:8443"),
            to("https://ana@ymd-rooms.ana.workers.dev"),
            to("https://ymd-rooms.ana.workers.dev/other"),
            to("https://ymd-rooms.ana.workers.dev/?to=evil.com"),
            // It looks the same, and is not.
            to("https://ymd-rooms.аna.workers.dev"),
            to("https://-ymd.ana.workers.dev"),
            to("https://ymd_rooms.ana.workers.dev"),
            to("https://ymd-rooms..workers.dev"),
            long,
            format!("{good}.more"),
            good[..good.len() - 1].to_owned(),
            format!("{good}A"),
            // Another way to write the same bytes.
            format!("{}_", &good[..good.len() - 1]),
            good.replace(['#'], ""),
            "ymd-rooms.ana.workers.dev".into(),
            "file:///c:/windows".into(),
            String::new(),
        ] {
            let e = Invitation::parse(&text).err().expect(&text);
            assert_eq!(e.code, ErrorCode::RoomInvitation, "{text}");
            assert!(!e.detail.contains("workers"), "{}", e.detail);
        }
        // An address has no capital letters, however it is written.
        assert!(Invitation::parse(&good.replacen("ana", "ANA", 1)).is_ok());
    }
}
