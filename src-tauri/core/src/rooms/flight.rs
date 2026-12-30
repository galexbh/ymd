//! What was said to the server and it may not have heard yet.
//!
//! - A network that stands still for some seconds keeps what is said, and gives all of it at once when
//!   it goes on. The server would take that for somebody who says too much and put them out, so only
//!   some of it can be on its way. The rest waits here, where a voice that is too old is left.
//! - The server answers each time that it is asked whether it is there, and in order. So an answer says
//!   that it heard all that was said before, and it is asked after every few messages.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tokio::sync::Notify;

/// The most messages on their way. The server takes 60 at once, and right after them it can get as many
/// as the [queue](super::queue) lets out at once.
const MOST: u64 = 30;
/// After how many the server is asked: with a second and a half of voice on its way there is still place
/// for the next one.
const ASKS_EVERY: u64 = 15;

#[derive(Default)]
struct Count {
    said: u64,
    /// How many had been said each time that it was asked, and did not answer yet.
    asked: VecDeque<u64>,
    last_asked: u64,
    heard: u64,
}

/// Of one connection.
#[derive(Default)]
pub struct Flight {
    count: Mutex<Count>,
    lands: Notify,
}

impl Flight {
    fn lock(&self) -> MutexGuard<'_, Count> {
        self.count.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// One more message goes. `asks`: the server answers this one.
    pub fn goes(&self, asks: bool) {
        let mut count = self.lock();
        count.said = count.said.saturating_add(1);
        if asks {
            count.last_asked = count.said;
            let said = count.said;
            count.asked.push_back(said);
        }
    }

    /// The server answered. An answer to nothing says nothing.
    pub fn lands(&self) {
        let mut count = self.lock();
        if let Some(heard) = count.asked.pop_front() {
            count.heard = heard;
            drop(count);
            self.lands.notify_one();
        }
    }

    /// Whether it is time to ask.
    pub fn asks(&self) -> bool {
        let count = self.lock();
        count.said.saturating_sub(count.last_asked) >= ASKS_EVERY
    }

    fn has_place(&self) -> bool {
        let count = self.lock();
        count.said.saturating_sub(count.heard) < MOST
    }

    /// Until one more can go. Only one can wait for it.
    pub async fn place(&self) {
        while !self.has_place() {
            self.lands.notified().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::FutureExt;

    #[test]
    fn only_some_are_on_their_way() {
        let flight = Flight::default();
        let can_go = || flight.place().now_or_never().is_some();
        let mut went = 0;
        while can_go() {
            flight.goes(flight.asks());
            went += 1;
            assert!(went <= MOST);
        }
        assert_eq!(went, MOST);
        // Each answer is of all that went before it was asked, and there is one for each time.
        flight.lands();
        assert!(can_go());
        let mut more = 0;
        while can_go() {
            flight.goes(false);
            more += 1;
        }
        assert_eq!(more, ASKS_EVERY + 1);
        for _ in 0..3 {
            flight.lands();
        }
        assert_eq!(flight.lock().asked.len(), 0);
        flight.goes(true);
        flight.lands();
        let count = flight.lock();
        assert_eq!(count.heard, count.said);
    }
}
