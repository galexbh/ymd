//! Work that somebody else can ask for as often as they want: one thing at a time, only the last one
//! that was asked, and a rest after each. So it never takes more than a small share of a processor,
//! and what it takes when nobody abuses it is not noticed.

use std::future::Future;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::{sleep, Instant};

/// How many times what something took it rests after it: it works one part of every twenty.
const RESTS: u32 = 19;
/// But no longer than this: the computer can be suspended meanwhile.
const LONGEST: Duration = Duration::from_secs(10);

pub struct Calm<T> {
    waits: Mutex<Option<T>>,
    more: Notify,
}

impl<T> Default for Calm<T> {
    fn default() -> Self {
        Self {
            waits: Mutex::new(None),
            more: Notify::new(),
        }
    }
}

impl<T> Calm<T> {
    /// Asks for something, in the place of what waited.
    pub fn put(&self, what: T) {
        *self.waits.lock().unwrap_or_else(PoisonError::into_inner) = Some(what);
        self.more.notify_one();
    }

    fn take(&self) -> Option<T> {
        self.waits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// Does what is asked, for as long as somebody waits for this.
    pub async fn each<W: Future<Output = ()>>(&self, work: impl Fn(T) -> W) {
        loop {
            let Some(what) = self.take() else {
                self.more.notified().await;
                continue;
            };
            let began = Instant::now();
            work(what).await;
            sleep((began.elapsed() * RESTS).min(LONGEST)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// S7: whoever asks without end gets a small share, and what they asked for last.
    #[tokio::test]
    async fn what_is_asked_without_end_takes_little() {
        let calm = Calm::default();
        let start = Instant::now();
        let (times, last) = (AtomicU32::new(0), AtomicU32::new(0));
        let works = calm.each(|what| {
            let (times, last) = (&times, &last);
            async move {
                sleep(Duration::from_millis(20)).await;
                times.fetch_add(1, Ordering::Relaxed);
                last.store(what, Ordering::Relaxed);
            }
        });
        let asks = async {
            for n in 1..=200 {
                calm.put(n);
                sleep(Duration::from_millis(5)).await;
            }
            while last.load(Ordering::Relaxed) != 200 {
                sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::select! {
            () = works => {}
            () = asks => {}
        }
        // Each one takes 20 ms at least, and then rests 380.
        let times = times.load(Ordering::Relaxed);
        let most = start.elapsed().as_millis() / 400 + 1;
        assert!(times >= 2 && u128::from(times) <= most, "{times} {most}");
    }
}
