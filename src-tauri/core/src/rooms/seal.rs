//! What makes the server unable to read the room, or to change who says what.
//!
//! - Each thing is sealed with XChaCha20-Poly1305 under a key that only those with the invitation
//!   can make, and tied to its channel and to who says it: the server says who that is, and what it
//!   puts in the name of another does not open.
//! - The first thing inside is a number that each ymd takes at random when it comes into a room, and a
//!   counter that only goes up, for each channel. What comes again, or late, does not open either: not
//!   even if the server says that this is another room, or that somebody just came in.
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
const SESSION: usize = 8;
const COUNTER: usize = 8;
/// The bytes that sealing adds.
pub const ADDED: usize = NONCE + TAG + SESSION + COUNTER;
/// The most sessions that are heard with the same number. Who has a number has one, and another one only
/// if the server loses the room and gives the numbers again.
const SESSIONS_MAX: usize = 16;

/// Which time something is said.
#[derive(Clone, Copy)]
struct Time {
    session: u64,
    counter: u64,
}

fn random<const N: usize>() -> CmdResult<[u8; N]> {
    let mut some = [0; N];
    getrandom::fill(&mut some)
        .map_err(|e| CommandError::unknown(format!("there is nothing random: {e}")))?;
    Ok(some)
}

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

    fn seal(&self, about: [u8; 2], time: Time, plain: &[u8]) -> CmdResult<Vec<u8>> {
        let nonce: [u8; NONCE] = random()?;
        let Time { session, counter } = time;
        let msg = [&session.to_be_bytes(), &counter.to_be_bytes(), plain].concat();
        let sealed = Payload {
            msg: &msg,
            aad: &about,
        };
        let sealed = self.0.encrypt(&XNonce::from(nonce), sealed);
        let sealed = sealed.map_err(|_| CommandError::unknown("it cannot be sealed"))?;
        Ok([&nonce, sealed.as_slice()].concat())
    }

    fn open(&self, about: [u8; 2], sealed: &[u8]) -> Option<(Time, Vec<u8>)> {
        let (nonce, msg) = sealed.split_first_chunk::<NONCE>()?;
        let sealed = Payload { msg, aad: &about };
        let mut plain = self.0.decrypt(&XNonce::from(*nonce), sealed).ok()?;
        let (session, rest) = plain.split_first_chunk::<SESSION>()?;
        let time = Time {
            session: u64::from_be_bytes(*session),
            counter: u64::from_be_bytes(*rest.first_chunk::<COUNTER>()?),
        };
        plain.drain(..SESSION + COUNTER);
        Some((time, plain))
    }

    /// Who somebody is, for when they call and have no number yet.
    pub fn seal_card(&self, plain: &[u8]) -> CmdResult<Vec<u8>> {
        let (session, counter) = (0, 0);
        self.seal([0, 0], Time { session, counter }, plain)
    }

    pub fn open_card(&self, sealed: &[u8]) -> Option<Vec<u8>> {
        Some(self.open([0, 0], sealed)?.1)
    }
}

/// Seals what is said from here, from coming into a room until leaving it.
pub struct Sealer {
    key: Arc<RoomKey>,
    session: u64,
    said: HashMap<Channel, u64>,
}

impl Sealer {
    pub fn new(key: Arc<RoomKey>) -> CmdResult<Self> {
        Ok(Self {
            key,
            session: u64::from_be_bytes(random()?),
            said: HashMap::new(),
        })
    }

    /// `me` is the number that the server gave.
    pub fn seal(&mut self, channel: Channel, me: u8, plain: &[u8]) -> CmdResult<Vec<u8>> {
        let said = self.said.entry(channel).or_default();
        *said += 1;
        let (session, counter) = (self.session, *said);
        self.key
            .seal([channel.number(), me], Time { session, counter }, plain)
    }
}

/// What was heard of a session, by channel.
struct Heard {
    session: u64,
    last: HashMap<Channel, u64>,
}

/// Opens what others say. Nothing of what was heard is forgotten while the room is on.
pub struct Opener {
    key: Arc<RoomKey>,
    /// By the number of who says it.
    heard: HashMap<u8, Vec<Heard>>,
}

impl Opener {
    pub fn new(key: Arc<RoomKey>) -> Self {
        let heard = HashMap::new();
        Self { key, heard }
    }

    /// Nothing if it is not from who the server says, or was heard already.
    pub fn open(&mut self, channel: Channel, from: u8, sealed: &[u8]) -> Option<Vec<u8>> {
        let (Time { session, counter }, plain) = self.key.open([channel.number(), from], sealed)?;
        let heard = self.heard.entry(from).or_default();
        let known = heard.iter().position(|heard| heard.session == session);
        let place = match known {
            Some(place) => place,
            None if heard.len() < SESSIONS_MAX => {
                let last = HashMap::new();
                heard.push(Heard { session, last });
                heard.len() - 1
            }
            // Whoever makes one after another is no longer heard. What was heard is not forgotten.
            None => return None,
        };
        let last = heard.get_mut(place)?.last.entry(channel).or_default();
        if counter <= *last {
            return None;
        }
        *last = counter;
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
        let mut sealer = Sealer::new(key(&room)).unwrap();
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
        for short in [&[][..], &first[..NONCE], &first[..ADDED - 1]] {
            assert_eq!(opener.open(Channel::Said, 3, short), None);
        }

        // Each channel counts apart.
        let voice = sealer.seal(Channel::Voice, 3, b"la").unwrap();
        assert_eq!(opener.open(Channel::Voice, 3, &voice).unwrap(), b"la");
    }

    /// S4: what was said by somebody who left and came again, or before the server lost the room.
    #[test]
    fn what_was_heard_is_never_heard_again() {
        let room = invitation();
        let sealer = || Sealer::new(key(&room)).unwrap();
        let says = |sealer: &mut Sealer, from| sealer.seal(Channel::Orders, from, b"a").unwrap();
        let mut opener = Opener::new(key(&room));
        let mut hears = |from, said: &[u8]| opener.open(Channel::Orders, from, said).is_some();
        let (mut before, mut now) = (sealer(), sealer());
        let old = [says(&mut before, 0), says(&mut before, 0)];
        assert!(old.iter().all(|said| hears(0, said)));
        // Another one with the same number is heard from the start, and the one before goes on.
        let new = [says(&mut now, 0), says(&mut now, 0)];
        assert!(hears(0, &new[0]));
        assert!(old.iter().chain(&new[..1]).all(|said| !hears(0, said)));
        assert!(hears(0, &says(&mut before, 0)) && hears(0, &new[1]));

        // Nobody can make them forget it: they are not heard, and the others are.
        for _ in 2..SESSIONS_MAX {
            assert!(hears(0, &says(&mut sealer(), 0)));
        }
        assert!(!hears(0, &says(&mut sealer(), 0)));
        assert!(old.iter().chain(&new).all(|said| !hears(0, said)));
        assert!(hears(0, &says(&mut now, 0)));
        assert!(hears(1, &says(&mut sealer(), 1)));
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
