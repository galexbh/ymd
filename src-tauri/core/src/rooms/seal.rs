//! What makes the server unable to read the room, or to change who says what.
//!
//! - Each thing is sealed with XChaCha20-Poly1305 under a key that only those with the invitation
//!   can make, and tied to its channel and to who says it: the server says who that is, and what it
//!   puts in the name of another does not open.
//! - The first thing inside is a counter that only goes up, for each person and channel. What comes
//!   again, or late, does not open either.
//! - The keys have no `Debug`, and no error says anything of them.

use super::invite::{RoomId, Secret};
use super::wire::Channel;
use crate::model::{CmdResult, CommandError};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;

const LABEL: &[u8] = b"ymd room 1";
const NONCE: usize = 24;
const TAG: usize = 16;
const COUNTER: usize = 8;
/// The bytes that sealing adds.
pub const ADDED: usize = NONCE + TAG + COUNTER;

/// The key of a room.
pub struct RoomKey(XChaCha20Poly1305);

impl RoomKey {
    pub fn new(room: &RoomId, secret: &Secret) -> Arc<Self> {
        let mut key = Sha256::new();
        key.update(LABEL);
        key.update(room.0);
        key.update(secret.0);
        let key: [u8; 32] = key.finalize().into();
        Arc::new(Self(XChaCha20Poly1305::new(&Key::from(key))))
    }

    fn seal(&self, about: [u8; 2], counter: u64, plain: &[u8]) -> CmdResult<Vec<u8>> {
        let mut nonce = [0; NONCE];
        getrandom::fill(&mut nonce)
            .map_err(|e| CommandError::unknown(format!("there is nothing random: {e}")))?;
        let msg = [&counter.to_be_bytes(), plain].concat();
        let sealed = Payload {
            msg: &msg,
            aad: &about,
        };
        let sealed = self.0.encrypt(&XNonce::from(nonce), sealed);
        let sealed = sealed.map_err(|_| CommandError::unknown("it cannot be sealed"))?;
        Ok([&nonce, sealed.as_slice()].concat())
    }

    fn open(&self, about: [u8; 2], sealed: &[u8]) -> Option<(u64, Vec<u8>)> {
        let (nonce, msg) = sealed.split_first_chunk::<NONCE>()?;
        let sealed = Payload { msg, aad: &about };
        let mut plain = self.0.decrypt(&XNonce::from(*nonce), sealed).ok()?;
        let counter = u64::from_be_bytes(*plain.first_chunk::<COUNTER>()?);
        plain.drain(..COUNTER);
        Some((counter, plain))
    }

    /// Who somebody is, for when they call and have no number yet.
    pub fn seal_card(&self, plain: &[u8]) -> CmdResult<Vec<u8>> {
        self.seal([0, 0], 0, plain)
    }

    pub fn open_card(&self, sealed: &[u8]) -> Option<Vec<u8>> {
        Some(self.open([0, 0], sealed)?.1)
    }
}

/// Seals what is said from here.
pub struct Sealer {
    key: Arc<RoomKey>,
    said: HashMap<Channel, u64>,
}

impl Sealer {
    pub fn new(key: Arc<RoomKey>) -> Self {
        let said = HashMap::new();
        Self { key, said }
    }

    /// `me` is the number that the server gave.
    pub fn seal(&mut self, channel: Channel, me: u8, plain: &[u8]) -> CmdResult<Vec<u8>> {
        let said = self.said.entry(channel).or_default();
        *said += 1;
        self.key.seal([channel.number(), me], *said, plain)
    }
}

/// Opens what others say.
pub struct Opener {
    key: Arc<RoomKey>,
    heard: HashMap<(Channel, u8), u64>,
}

impl Opener {
    pub fn new(key: Arc<RoomKey>) -> Self {
        let heard = HashMap::new();
        Self { key, heard }
    }

    /// Nothing if it is not from who the server says, or was heard already.
    pub fn open(&mut self, channel: Channel, from: u8, sealed: &[u8]) -> Option<Vec<u8>> {
        let (counter, plain) = self.key.open([channel.number(), from], sealed)?;
        let heard = self.heard.entry((channel, from)).or_default();
        if counter <= *heard {
            return None;
        }
        *heard = counter;
        Some(plain)
    }
}

#[cfg(test)]
mod tests {
    use super::super::invite::{Invitation, ServerName};
    use super::*;

    fn invitation() -> Invitation {
        let server = ServerName::parse("ymd-rooms.ana.workers.dev").unwrap();
        Invitation::fresh(server).unwrap()
    }

    fn key(of: &Invitation) -> Arc<RoomKey> {
        RoomKey::new(&of.room, &of.secret)
    }

    /// S4: what the server sees is not what was said, and it cannot change nor repeat it.
    #[test]
    fn what_is_said_opens_once_and_only_as_it_was_said() {
        let room = invitation();
        let mut sealer = Sealer::new(key(&room));
        let first = sealer.seal(Channel::Said, 3, b"hola").unwrap();
        let second = sealer.seal(Channel::Said, 3, b"hola").unwrap();
        assert_eq!(first.len(), 4 + ADDED);
        assert_ne!(first[NONCE..], second[NONCE..]);
        assert!(!first.windows(4).any(|w| w == b"hola"));

        let mut opener = Opener::new(key(&room));
        assert_eq!(opener.open(Channel::Said, 4, &first), None, "of another");
        assert_eq!(opener.open(Channel::Orders, 3, &first), None, "an order");
        let mut changed = second.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert_eq!(opener.open(Channel::Said, 3, &changed), None);
        assert_eq!(opener.open(Channel::Said, 3, &second).unwrap(), b"hola");
        assert_eq!(opener.open(Channel::Said, 3, &second), None, "again");
        assert_eq!(opener.open(Channel::Said, 3, &first), None, "late");
        for short in [&[][..], &first[..NONCE], &first[..NONCE + TAG]] {
            assert_eq!(opener.open(Channel::Said, 3, short), None);
        }

        // Each channel counts apart.
        let voice = sealer.seal(Channel::Voice, 3, b"la").unwrap();
        assert_eq!(opener.open(Channel::Voice, 3, &voice).unwrap(), b"la");
    }

    #[test]
    fn a_card_opens_with_the_invitation_and_not_with_another() {
        let room = invitation();
        let card = key(&room).seal_card(b"Ana").unwrap();
        assert_eq!(key(&room).open_card(&card).unwrap(), b"Ana");
        assert_eq!(key(&invitation()).open_card(&card), None);
        // The same secret in another room is another key.
        let mut other = invitation();
        other.secret = room.secret.clone();
        assert_eq!(key(&other).open_card(&card), None);
        // And nobody can pass it for something that was said.
        assert_eq!(Opener::new(key(&room)).open(Channel::Said, 0, &card), None);
    }
}
