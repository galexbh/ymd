//! The last thing known of something, for whoever follows it: a download of the queue, or a file on
//! its way. Telling it never waits, so it can be done with a list held.

use crate::model::JobId;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use tokio::sync::watch;

pub struct News<T> {
    followed: Mutex<HashMap<JobId, watch::Sender<Option<T>>>>,
}

impl<T> Default for News<T> {
    fn default() -> Self {
        let followed = Mutex::default();
        Self { followed }
    }
}

impl<T> News<T> {
    fn followed(&self) -> MutexGuard<'_, HashMap<JobId, watch::Sender<Option<T>>>> {
        self.followed.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What is told of `id` from now on. Nothing until there is news.
    pub fn follow(&self, id: JobId) -> watch::Receiver<Option<T>> {
        let mut followed = self.followed();
        // The ones that nobody follows any more.
        followed.retain(|_, news| !news.is_closed());
        let news = followed
            .entry(id)
            .or_insert_with(|| watch::Sender::new(None));
        news.subscribe()
    }

    /// Only whoever follows `id` hears it.
    pub fn tell(&self, id: &JobId, what: impl FnOnce() -> T) {
        if let Some(news) = self.followed().get(id) {
            news.send_replace(Some(what()));
        }
    }
}
