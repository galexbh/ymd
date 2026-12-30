//! What waits to go out to a room, in the order in which it matters: what is asked and said, then the
//! voice, then what is large.
//!
//! - The server puts out whoever says too much, so this goes slower than what it takes.
//! - A voice that waited too long is of no use, and is left. What is asked or said never is.
//! - Without a connection nothing is kept: whoever comes back is told how everything is.
//! - What a turn ended with goes after its voice, so that the voice gets there while it is still
//!   their turn.
//! - Not wanting to be heard takes the voice out of what was waiting, at that very moment.

use super::beat::{self, Go};
use super::say::Order;
use super::wire::{Channel, ToServer, ALL};
use crate::karaoke::share::Beat;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::Instant;

/// Messages in a second, and how many can go at once after a while without any. The server takes 20
/// and 60.
const EVERY_SECOND: f64 = 16.0;
const AT_ONCE: f64 = 30.0;
/// What the server counts for a connection.
const COMING_IN: f64 = 15.0;
/// A voice that waits this long would not be heard in its place.
const STALE: Duration = Duration::from_secs(1);

pub enum Out {
    /// For the server.
    Ask(ToServer),
    /// For those in the room: it goes sealed.
    Say(Channel, u8, Vec<u8>),
}

/// The next thing to do.
pub enum Next {
    Send(Out),
    Wait(Duration),
    /// There is nothing.
    Rest,
}

/// The parts of a song that somebody still has to get.
struct Handing {
    to: u8,
    song: u32,
    texts: Arc<[String]>,
    next: u16,
}

enum Sung {
    Beat(Instant, Go, Beat),
    /// What is said when it is over.
    Last(Out),
}

struct Inner {
    up: bool,
    first: VecDeque<Out>,
    voice: VecDeque<Sung>,
    large: VecDeque<Handing>,
    muted: bool,
    /// What can still be said now, and when that was counted.
    left: f64,
    at: Instant,
}

pub struct Queue {
    inner: Mutex<Inner>,
    more: Notify,
}

impl Default for Queue {
    fn default() -> Self {
        Self {
            inner: Mutex::new(Inner {
                up: false,
                first: VecDeque::new(),
                voice: VecDeque::new(),
                large: VecDeque::new(),
                muted: false,
                left: AT_ONCE,
                at: Instant::now(),
            }),
            more: Notify::new(),
        }
    }
}

impl Inner {
    fn count(&mut self, now: Instant) {
        let since = now.saturating_duration_since(self.at).as_secs_f64();
        self.left = (self.left + since * EVERY_SECOND).min(AT_ONCE);
        self.at = now.max(self.at);
    }

    fn part(&mut self) -> Option<Out> {
        loop {
            let handing = self.large.front_mut()?;
            let data = handing.texts.get(usize::from(handing.next)).cloned();
            let Some(data) = data else {
                self.large.pop_front();
                continue;
            };
            let order = Order::Part {
                song: handing.song,
                part: handing.next,
                data,
            };
            handing.next = handing.next.saturating_add(1);
            // Texts and numbers: there is always a way to write them.
            let text = serde_json::to_vec(&order).ok()?;
            return Some(Out::Say(Channel::Orders, handing.to, text));
        }
    }

    fn take(&mut self, now: Instant) -> Option<Out> {
        if let Some(out) = self.first.pop_front() {
            return Some(out);
        }
        while let Some(sung) = self.voice.pop_front() {
            match sung {
                Sung::Last(out) => return Some(out),
                Sung::Beat(since, go, beat) if now.saturating_duration_since(since) < STALE => {
                    return Some(Out::Say(Channel::Voice, ALL, beat::write(go, &beat)));
                }
                Sung::Beat(..) => {}
            }
        }
        self.part()
    }
}

impl Queue {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// There is a connection at `now`: from here on what comes is kept.
    pub fn up(&self, now: Instant) {
        let mut inner = self.lock();
        inner.count(now);
        inner.left -= COMING_IN;
        inner.up = true;
    }

    /// There is none: nothing of what waited makes sense in the next one.
    pub fn down(&self) {
        let mut inner = self.lock();
        inner.up = false;
        inner.first.clear();
        inner.voice.clear();
        inner.large.clear();
    }

    fn put(&self, put: impl FnOnce(&mut Inner)) {
        let mut inner = self.lock();
        if inner.up {
            put(&mut inner);
            drop(inner);
            self.more.notify_one();
        }
    }

    pub fn push(&self, out: Out) {
        self.put(|inner| inner.first.push_back(out));
    }

    pub fn push_after_voice(&self, out: Out) {
        self.put(|inner| inner.voice.push_back(Sung::Last(out)));
    }

    pub fn sing(&self, go: Go, mut beat: Beat) {
        self.put(|inner| {
            if inner.muted {
                beat.opus.clear();
            }
            inner.voice.push_back(Sung::Beat(Instant::now(), go, beat));
        });
    }

    /// What waits of somebody who no longer sings.
    pub fn hush(&self) {
        let is_last = |sung: &Sung| matches!(sung, Sung::Last(_));
        self.lock().voice.retain(is_last);
    }

    /// Nobody hears who sings here, from this moment.
    pub fn mute(&self, muted: bool) {
        let mut inner = self.lock();
        inner.muted = muted;
        if muted {
            for sung in &mut inner.voice {
                if let Sung::Beat(.., beat) = sung {
                    beat.opus.clear();
                }
            }
        }
    }

    /// Hands a song to somebody, or to everybody, and leaves the one there was.
    pub fn hand(&self, to: u8, song: u32, texts: Arc<[String]>) {
        self.put(|inner| {
            // Whoever asks for all of it again gets it once.
            let stays = |other: &Handing| other.song == song && to != ALL && other.to != to;
            inner.large.retain(stays);
            let next = 0;
            inner.large.push_back(Handing {
                to,
                song,
                texts,
                next,
            });
        });
    }

    /// Leaves the parts of the song there was.
    pub fn drop_song(&self) {
        self.lock().large.clear();
    }

    pub fn next(&self, now: Instant) -> Next {
        let mut inner = self.lock();
        inner.count(now);
        if inner.left < 1.0 {
            let wait = (1.0 - inner.left) / EVERY_SECOND;
            return Next::Wait(Duration::from_secs_f64(wait));
        }
        match inner.take(now) {
            Some(out) => {
                inner.left -= 1.0;
                Next::Send(out)
            }
            None => Next::Rest,
        }
    }

    /// The next thing to send, once there is one and it can go.
    pub async fn wait(&self) -> Out {
        loop {
            match self.next(Instant::now()) {
                Next::Send(out) => return out,
                Next::Wait(time) => tokio::time::sleep(time).await,
                Next::Rest => self.more.notified().await,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::karaoke::share::Packet;
    use pretty_assertions::assert_eq;

    const GO: Go = Go { turn: 1, time: 1 };

    fn beat(ms: u64) -> Beat {
        Beat {
            ms,
            opus: vec![Packet(vec![9; 60])],
            ..Beat::default()
        }
    }

    fn up() -> Queue {
        let queue = Queue::default();
        queue.up(Instant::now());
        queue
    }

    /// What goes out at a moment, by its kind.
    fn all(queue: &Queue, now: Instant) -> Vec<String> {
        let next = || match queue.next(now) {
            Next::Send(Out::Ask(_)) => Some("ask".into()),
            Next::Send(Out::Say(Channel::Voice, _, bytes)) => {
                let (_, beat) = beat::read(&bytes).unwrap();
                Some(format!("voice {} {}", beat.ms, beat.opus.len()))
            }
            Next::Send(Out::Say(_, to, text)) => {
                Some(format!("{to} {}", String::from_utf8(text).unwrap()))
            }
            Next::Wait(_) | Next::Rest => None,
        };
        std::iter::from_fn(next).collect()
    }

    fn part(to: u8, song: u32, part: u16, data: &str) -> String {
        format!(r#"{to} {{"t":"part","song":{song},"part":{part},"data":"{data}"}}"#)
    }

    #[test]
    fn what_is_said_goes_before_the_voice_and_the_voice_before_the_song() {
        let queue = up();
        let texts: Arc<[String]> = Arc::new(["a".into(), "b".into()]);
        queue.hand(ALL, 3, Arc::clone(&texts));
        queue.hand(2, 3, texts);
        queue.sing(GO, beat(100));
        queue.push(Out::Ask(ToServer::Here));
        assert_eq!(
            all(&queue, Instant::now()),
            [
                "ask",
                "voice 100 1",
                &part(ALL, 3, 0, "a"),
                &part(ALL, 3, 1, "b"),
                &part(2, 3, 0, "a"),
                &part(2, 3, 1, "b"),
            ]
        );
        // Another song leaves the one there was.
        queue.hand(ALL, 3, Arc::new(["a".into()]));
        queue.hand(1, 4, Arc::new(["c".into()]));
        assert_eq!(all(&queue, Instant::now()), [part(1, 4, 0, "c")]);
        queue.hand(1, 4, Arc::new(["c".into()]));
        queue.drop_song();
        assert_eq!(all(&queue, Instant::now()).len(), 0);
    }

    #[test]
    fn a_voice_that_waited_too_long_is_left_and_an_order_is_not() {
        let queue = up();
        queue.sing(GO, beat(100));
        queue.push(Out::Ask(ToServer::Here));
        assert_eq!(all(&queue, Instant::now() + STALE), ["ask"]);
        queue.sing(GO, beat(200));
        queue.push_after_voice(Out::Ask(ToServer::Here));
        queue.sing(GO, beat(300));
        assert_eq!(
            all(&queue, Instant::now()),
            ["voice 200 1", "ask", "voice 300 1"]
        );
        queue.sing(GO, beat(400));
        queue.push_after_voice(Out::Ask(ToServer::Here));
        queue.hush();
        assert_eq!(all(&queue, Instant::now()), ["ask"]);
    }

    /// F5, for what was about to go out.
    #[test]
    fn the_voice_that_was_waiting_does_not_go_out() {
        let queue = up();
        queue.sing(GO, beat(100));
        queue.mute(true);
        queue.sing(GO, beat(200));
        assert_eq!(all(&queue, Instant::now()), ["voice 100 0", "voice 200 0"]);
        queue.mute(false);
        queue.sing(GO, beat(300));
        assert_eq!(all(&queue, Instant::now()), ["voice 300 1"]);
    }

    /// S7: the server counts 20 each second, with 60 of margin, and 15 for a connection.
    #[test]
    fn it_never_says_more_than_what_the_server_takes() {
        let queue = Queue::default();
        let start = Instant::now();
        let (mut theirs, mut sent) = (60.0_f64, 0);
        for tenth in 0..1200 {
            let now = start + Duration::from_millis(tenth * 100);
            theirs = (theirs + 2.0).min(60.0);
            if tenth % 200 == 0 {
                // It is lost, and it comes back.
                queue.down();
                queue.up(now);
                theirs -= 15.0;
            }
            for _ in 0..5 {
                queue.push(Out::Ask(ToServer::Here));
            }
            let some = all(&queue, now).len();
            sent += some;
            theirs -= some as f64;
            assert!(theirs >= 0.0, "{tenth}: {theirs}");
        }
        assert!(sent > 1500, "{sent}");
    }

    #[test]
    fn without_a_connection_nothing_is_kept() {
        let queue = Queue::default();
        queue.push(Out::Ask(ToServer::Here));
        queue.up(Instant::now());
        queue.push(Out::Ask(ToServer::Here));
        queue.down();
        queue.up(Instant::now());
        assert_eq!(all(&queue, Instant::now()).len(), 0);
    }
}
