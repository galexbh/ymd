//! What waits to go out to a room, in the order in which it matters: what is asked of the server, then
//! the voice, then what is said and the parts of a song, one of each.
//!
//! - The server puts out whoever says too much, so this goes slower than what it takes.
//! - What is asked goes before anything else: nobody waits to put somebody out, whatever the others make
//!   the host say meanwhile. The voice is ten messages each second, so there is always place for more.
//! - What is said is whole each time. If there is something newer to say of the same to the same people,
//!   only that waits.
//! - A voice that waited too long is of no use, and is left. What is asked never is.
//! - Without a connection nothing is kept: whoever comes back is told how everything is.
//! - What a turn ended with goes after its voice, so that the voice gets there while it is still
//!   their turn.
//! - Not wanting to be heard takes the voice out of what was waiting, at that very moment.

use super::beat::{self, Go};
use super::pace::Pace;
use super::say::{Order, Said};
use super::wire::{Channel, ToServer, ALL};
use crate::karaoke::share::Beat;
use serde::Serialize;
use std::collections::VecDeque;
use std::mem::{discriminant, Discriminant};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::{timeout, Instant};

/// Messages in a second, and how many can go at once after a while without any. The server takes 20
/// and 60.
const EVERY_SECOND: f64 = 16.0;
const AT_ONCE: f64 = 30.0;
/// What the server counts for a connection.
const COMING_IN: f64 = 15.0;
/// A voice that waits this long would not be heard in its place.
const STALE: Duration = Duration::from_secs(1);
/// There are ten beats in a second while somebody sings. Without any for this long, they do not.
const RESTS: Duration = Duration::from_secs(1);
/// How often everybody is told who they are, however often somebody changes their name.
const PEOPLE_EVERY: Duration = Duration::from_secs(1);
/// The most that can wait. In a room of 8 there are some 50 different things to ask and to say.
const WAITING_MAX: usize = 256;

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
    /// More waits than what a room gives to say: who is at the other end is no server of ymd.
    TooMuch,
}

/// What something that is said is about.
#[derive(Clone, Copy, PartialEq, Eq)]
enum About {
    Said(Discriminant<Said>),
    Order(Discriminant<Order>),
}

struct Waiting {
    about: About,
    to: u8,
    text: Vec<u8>,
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
    asks: VecDeque<ToServer>,
    voice: VecDeque<Sung>,
    says: VecDeque<Waiting>,
    large: VecDeque<Handing>,
    /// The last thing was said, so now it is the turn of a part, if there is one.
    parts: bool,
    /// When everybody can be told again who they are.
    people: Option<Instant>,
    muted: bool,
    /// The first and the last beat of what is sung here, without a rest between them.
    sung: Option<(Instant, Instant)>,
    pace: Pace,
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
                asks: VecDeque::new(),
                voice: VecDeque::new(),
                says: VecDeque::new(),
                large: VecDeque::new(),
                parts: false,
                people: None,
                muted: false,
                sung: None,
                pace: Pace::new(EVERY_SECOND, AT_ONCE),
            }),
            more: Notify::new(),
        }
    }
}

fn bytes(said: &impl Serialize) -> Vec<u8> {
    // Texts and numbers: there is always a way to write them.
    serde_json::to_vec(said).unwrap_or_default()
}

/// Which song it is, for everybody or for one.
fn is_song(about: About) -> bool {
    about == About::Order(discriminant(&Order::Song { song: 0, is: None }))
}

fn is_people(waiting: &Waiting) -> bool {
    let people = discriminant(&Order::People { people: Vec::new() });
    waiting.about == About::Order(people) && waiting.to == ALL
}

impl Waiting {
    fn out(self) -> Out {
        let channel = match self.about {
            About::Said(_) => Channel::Said,
            About::Order(_) => Channel::Orders,
        };
        Out::Say(channel, self.to, self.text)
    }
}

impl Inner {
    fn voice(&mut self, now: Instant) -> Option<Out> {
        while let Some(sung) = self.voice.pop_front() {
            match sung {
                Sung::Last(out) => return Some(out),
                Sung::Beat(since, go, beat) if now.saturating_duration_since(since) < STALE => {
                    return Some(Out::Say(Channel::Voice, ALL, beat::write(go, &beat)));
                }
                Sung::Beat(..) => {}
            }
        }
        None
    }

    /// Who everybody is can wait for its time, and what is behind it does not.
    fn said(&mut self, now: Instant) -> Option<Out> {
        let early = self.people.is_some_and(|people| now < people);
        let mut says = self.says.iter();
        let place = says.position(|waiting| !(early && is_people(waiting)))?;
        let waiting = self.says.remove(place)?;
        if is_people(&waiting) {
            self.people = Some(now + PEOPLE_EVERY);
        }
        Some(waiting.out())
    }

    /// A part of a song is of no use to who does not know yet which song it is.
    fn part(&mut self) -> Option<Out> {
        self.large
            .retain(|handing| usize::from(handing.next) < handing.texts.len());
        let untold = |to: u8| {
            let mut says = self.says.iter().filter(|waiting| is_song(waiting.about));
            says.any(|waiting| waiting.to == to || waiting.to == ALL)
        };
        let place = self.large.iter().position(|handing| !untold(handing.to))?;
        let handing = self.large.get_mut(place)?;
        let order = Order::Part {
            song: handing.song,
            part: handing.next,
            data: handing.texts.get(usize::from(handing.next))?.clone(),
        };
        handing.next = handing.next.saturating_add(1);
        Some(Out::Say(Channel::Orders, handing.to, bytes(&order)))
    }

    fn sung_since(&self, now: Instant) -> Option<Instant> {
        let (first, last) = self.sung?;
        (now.saturating_duration_since(last) < RESTS).then_some(first)
    }

    fn take(&mut self, now: Instant) -> Option<Out> {
        if let Some(asked) = self.asks.pop_front() {
            return Some(Out::Ask(asked));
        }
        if let Some(out) = self.voice(now) {
            return Some(out);
        }
        if let Some(part) = self.parts.then(|| self.part()).flatten() {
            self.parts = false;
            return Some(part);
        }
        let said = self.said(now);
        self.parts = said.is_some();
        said.or_else(|| self.part())
    }
}

impl Queue {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// There is a connection at `now`: from here on what comes is kept.
    pub fn up(&self, now: Instant) {
        let mut inner = self.lock();
        inner.pace.take(COMING_IN, now);
        inner.up = true;
    }

    /// There is none: nothing of what waited makes sense in the next one.
    pub fn down(&self) {
        let mut inner = self.lock();
        inner.up = false;
        inner.asks.clear();
        inner.voice.clear();
        inner.says.clear();
        inner.large.clear();
        inner.people = None;
        inner.sung = None;
    }

    fn put(&self, put: impl FnOnce(&mut Inner)) {
        let mut inner = self.lock();
        if inner.up {
            put(&mut inner);
            drop(inner);
            self.more.notify_one();
        }
    }

    pub fn ask(&self, asked: ToServer) {
        self.put(|inner| inner.asks.push_back(asked));
    }

    fn wait_to_say(&self, about: About, to: u8, text: Vec<u8>) {
        self.put(|inner| {
            let older = |other: &Waiting| other.about == about && (to == ALL || other.to == to);
            inner.says.retain(|other| !older(other));
            inner.says.push_back(Waiting { about, to, text });
        });
    }

    pub fn say(&self, to: u8, said: &Said) {
        self.wait_to_say(About::Said(discriminant(said)), to, bytes(said));
    }

    /// The same, as the host.
    pub fn tell(&self, to: u8, order: &Order) {
        self.wait_to_say(About::Order(discriminant(order)), to, bytes(order));
    }

    pub fn say_after_voice(&self, to: u8, said: &Said) {
        let said = Out::Say(Channel::Said, to, bytes(said));
        self.put(|inner| inner.voice.push_back(Sung::Last(said)));
    }

    pub fn sing(&self, go: Go, mut beat: Beat) {
        self.put(|inner| {
            if inner.muted {
                beat.opus.clear();
            }
            let now = Instant::now();
            inner.sung = Some((inner.sung_since(now).unwrap_or(now), now));
            inner.voice.push_back(Sung::Beat(now, go, beat));
        });
    }

    /// Since when somebody sings here for the others, if they do at `now`.
    pub fn sung_since(&self, now: Instant) -> Option<Instant> {
        self.lock().sung_since(now)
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

    pub fn next(&self, now: Instant) -> Next {
        let mut inner = self.lock();
        if inner.asks.len() + inner.says.len() > WAITING_MAX {
            return Next::TooMuch;
        }
        if let Some(wait) = inner.pace.wait(now) {
            return Next::Wait(wait);
        }
        if let Some(out) = inner.take(now) {
            inner.pace.take(1.0, now);
            return Next::Send(out);
        }
        // Of what waits, only who everybody is has a time.
        let until = inner.people.filter(|_| !inner.says.is_empty());
        until.map_or(Next::Rest, |until| {
            Next::Wait(until.saturating_duration_since(now))
        })
    }

    /// The next thing to send, once there is one and it can go. Nothing if too much waits.
    pub async fn wait(&self) -> Option<Out> {
        loop {
            match self.next(Instant::now()) {
                Next::Send(out) => return Some(out),
                // Something that cannot wait can come meanwhile. Either way it is looked at again.
                Next::Wait(time) => {
                    let _ = timeout(time, self.more.notified()).await;
                }
                Next::Rest => self.more.notified().await,
                Next::TooMuch => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::karaoke::share::Packet;
    use crate::rooms::say::Person;
    use pretty_assertions::assert_eq;

    const GO: Go = Go { turn: 1, time: 1 };
    const HERE: ToServer = ToServer::Here;
    const OUT: ToServer = ToServer::Refuse { call: 1 };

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

    fn people(name: &str) -> Order {
        let person = Person {
            id: 0,
            name: name.into(),
            character: None,
        };
        let people = vec![person];
        Order::People { people }
    }

    fn song(song: u32) -> Order {
        Order::Song { song, is: None }
    }

    fn texts(of: &[&str]) -> Arc<[String]> {
        of.iter().map(|text| (*text).to_owned()).collect()
    }

    /// The next thing that goes out at a moment, if there is one.
    fn one(queue: &Queue, now: Instant) -> Option<String> {
        match queue.next(now) {
            Next::Send(Out::Ask(ToServer::Refuse { .. })) => Some("refuse".into()),
            Next::Send(Out::Ask(_)) => Some("ask".into()),
            Next::Send(Out::Say(Channel::Voice, _, bytes)) => {
                let (_, beat) = beat::read(&bytes).unwrap();
                Some(format!("voice {} {}", beat.ms, beat.opus.len()))
            }
            Next::Send(Out::Say(_, to, text)) => {
                Some(format!("{to} {}", String::from_utf8(text).unwrap()))
            }
            Next::Wait(_) | Next::Rest => None,
            Next::TooMuch => Some("too much".into()),
        }
    }

    /// All that goes out at a moment.
    fn all(queue: &Queue, now: Instant) -> Vec<String> {
        std::iter::from_fn(|| one(queue, now)).collect()
    }

    fn part(to: u8, song: u32, part: u16, data: &str) -> String {
        format!(r#"{to} {{"t":"part","song":{song},"part":{part},"data":"{data}"}}"#)
    }

    fn told(to: u8, order: &Order) -> String {
        format!("{to} {}", String::from_utf8(bytes(order)).unwrap())
    }

    /// F2 and P2: nobody waits to put somebody out, nor does the voice wait for what is said.
    #[test]
    fn what_is_asked_goes_first_and_then_the_voice() {
        let queue = up();
        queue.hand(ALL, 3, texts(&["a", "b"]));
        queue.hand(2, 3, texts(&["a", "b"]));
        queue.tell(ALL, &people("Ana"));
        queue.say(ALL, &Said::Listens { listens: true });
        queue.sing(GO, beat(100));
        queue.ask(HERE);
        let listens = r#"255 {"t":"listens","listens":true}"#;
        assert_eq!(
            all(&queue, Instant::now()),
            [
                "ask",
                "voice 100 1",
                &told(ALL, &people("Ana")),
                &part(ALL, 3, 0, "a"),
                listens,
                &part(ALL, 3, 1, "b"),
                &part(2, 3, 0, "a"),
                &part(2, 3, 1, "b"),
            ]
        );
        // Another song leaves the one there was.
        queue.hand(ALL, 3, texts(&["a"]));
        queue.hand(1, 4, texts(&["c"]));
        assert_eq!(all(&queue, Instant::now()), [part(1, 4, 0, "c")]);
    }

    /// What is told is whole: of two that wait, the first one is of no use.
    #[test]
    fn only_the_last_one_of_each_thing_waits() {
        let queue = up();
        let listens = |listens| Said::Listens { listens };
        queue.tell(ALL, &people("Ana"));
        queue.tell(2, &people("Ana"));
        queue.tell(ALL, &song(1));
        queue.say(3, &listens(true));
        queue.say(2, &listens(true));
        // To one of them, and to everybody.
        queue.say(3, &listens(false));
        queue.tell(ALL, &people("Eva"));
        let yes = r#"2 {"t":"listens","listens":true}"#;
        let no = r#"3 {"t":"listens","listens":false}"#;
        assert_eq!(
            all(&queue, Instant::now()),
            [&told(ALL, &song(1)), yes, no, &told(ALL, &people("Eva"))]
        );
        // What was told to everybody before is not what somebody who comes back gets now.
        queue.tell(ALL, &song(2));
        queue.tell(2, &song(2));
        assert_eq!(
            all(&queue, Instant::now()),
            [told(ALL, &song(2)), told(2, &song(2))]
        );
    }

    /// Whoever changes their name all the time takes the place of nobody, whatever they make the host
    /// say: what puts them out goes at once, the voice and the song keep going and the others hear of it
    /// once each second.
    #[test]
    fn who_changes_all_the_time_delays_nobody() {
        let queue = up();
        let start = Instant::now() + Duration::from_secs(10);
        let many: Vec<_> = (0..1000).map(|n| n.to_string()).collect();
        queue.hand(ALL, 3, many.into());
        let (mut told, mut parts, mut voices) = (0, 0, 0);
        // Ten seconds, with 140 changes each second and somebody who sings.
        for ms in 0..10_000 {
            let now = start + Duration::from_millis(ms);
            if ms % 7 == 0 {
                queue.tell(ALL, &people(&ms.to_string()));
                queue.say(ALL, &Said::Listens { listens: true });
            }
            if ms % 100 == 0 {
                queue.lock().voice.push_back(Sung::Beat(now, GO, beat(ms)));
            }
            if ms % 1000 == 999 {
                queue.ask(OUT);
                // It is the next one, as soon as anything can go.
                let next = (0..63).find_map(|ms| one(&queue, now + Duration::from_millis(ms)));
                assert_eq!(next.unwrap(), "refuse");
            }
            for out in all(&queue, now) {
                told += usize::from(out.contains("people"));
                parts += usize::from(out.contains("part"));
                voices += usize::from(out.contains("voice"));
            }
        }
        assert!(voices >= 98, "{voices}");
        assert!((9..=11).contains(&told), "{told}");
        assert!(parts >= 20, "{parts}");
    }

    /// Whoever does not know which song it is takes no part of it.
    #[test]
    fn a_song_goes_before_its_parts() {
        let queue = up();
        // What went last was said, so now it is the turn of a part.
        queue.say(ALL, &Said::Listens { listens: true });
        assert!(one(&queue, Instant::now()).is_some());
        queue.say(ALL, &Said::Listens { listens: true });
        queue.tell(2, &song(3));
        queue.hand(2, 3, texts(&["a"]));
        queue.hand(1, 3, texts(&["b"]));
        let all = all(&queue, Instant::now());
        let place = |text: &str| all.iter().position(|one| one == text).unwrap();
        assert_eq!(place(&part(1, 3, 0, "b")), 0);
        assert!(place(&told(2, &song(3))) < place(&part(2, 3, 0, "a")));
        assert_eq!(all.len(), 4);
    }

    /// S7: a server that makes ymd answer without end is none of ymd.
    #[test]
    fn what_waits_has_a_limit() {
        let queue = up();
        for to in 0..100 {
            queue.say(to, &Said::Listens { listens: true });
            queue.tell(to, &song(1));
        }
        assert!(matches!(queue.next(Instant::now()), Next::Send(_)));
        for call in 0..60 {
            queue.ask(ToServer::Refuse { call });
        }
        assert!(matches!(queue.next(Instant::now()), Next::TooMuch));
        queue.down();
        queue.up(Instant::now());
        let later = Instant::now() + Duration::from_secs(10);
        assert!(matches!(queue.next(later), Next::Rest));
    }

    /// Nobody waits for the time of something else.
    #[tokio::test]
    async fn what_is_asked_wakes_up_who_waits() {
        let queue = up();
        for _ in 0..2 {
            queue.tell(ALL, &people("Ana"));
        }
        assert!(queue.wait().await.is_some());
        queue.tell(ALL, &people("Eva"));
        let asks = async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            queue.ask(HERE);
            Instant::now()
        };
        let (out, asked) = tokio::join!(queue.wait(), asks);
        assert!(matches!(out, Some(Out::Ask(_))));
        assert!(asked.elapsed() < PEOPLE_EVERY / 2);
        // And what waits for its time goes at last.
        assert!(matches!(queue.wait().await, Some(Out::Say(..))));
    }

    #[test]
    fn a_voice_that_waited_too_long_is_left_and_an_order_is_not() {
        let queue = up();
        queue.sing(GO, beat(100));
        queue.ask(HERE);
        assert_eq!(all(&queue, Instant::now() + STALE), ["ask"]);
        let (turn, again) = (1, false);
        let last = Said::Stopped { turn, again };
        let said = r#"0 {"t":"stopped","turn":1,"again":false}"#;
        queue.sing(GO, beat(200));
        queue.say_after_voice(0, &last);
        queue.sing(GO, beat(300));
        assert_eq!(
            all(&queue, Instant::now()),
            ["voice 200 1", said, "voice 300 1"]
        );
        queue.sing(GO, beat(400));
        queue.say_after_voice(0, &last);
        queue.hush();
        assert_eq!(all(&queue, Instant::now()), [said]);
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
            if [0, 5, 15, 35].contains(&(tenth % 200)) {
                // It is lost, and it comes back, some times in a row.
                queue.down();
                queue.up(now);
                theirs -= 15.0;
            }
            for _ in 0..5 {
                if queue.lock().asks.len() < 50 {
                    queue.ask(HERE);
                }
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
        let fills = |queue: &Queue| {
            queue.ask(HERE);
            queue.sing(GO, beat(100));
            queue.tell(ALL, &people("Ana"));
            queue.hand(ALL, 3, texts(&["a"]));
        };
        fills(&queue);
        queue.up(Instant::now());
        fills(&queue);
        queue.down();
        queue.up(Instant::now());
        // Once it can say something again.
        let later = Instant::now() + Duration::from_secs(10);
        assert_eq!(all(&queue, later).len(), 0);
        queue.ask(HERE);
        assert_eq!(all(&queue, later), ["ask"]);
    }
}
