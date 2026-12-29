//! The list of runs of an add-on.
//!
//! - A file has one run at most, unless the add-on makes different things of it ([`Job::same`]).
//!   Asking for it again gives the one it has, unless that one failed: then the new one takes its
//!   place.
//! - They work in the order they were asked for: a run gets in the list and in the queue for its
//!   turn at once ([`Ticket`]).
//! - Leaving the list is what stops the work: the run holds the only sender of a channel the work
//!   watches ([`Gone`]).
//! - What changes is announced with the list held, so that it comes out in order. Who hears it
//!   must not ask the list for anything.
//! - The runs that leave are given back, for the add-on to drop them where it may block: what it
//!   keeps with them can be a folder to delete.

use super::{Gone, Stop};
use crate::history::History;
use crate::model::{CommandError, ErrorCode, JobError, JobId};
use futures_util::FutureExt;
use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::{watch, AcquireError, OwnedSemaphorePermit, Semaphore};

/// What is announced of a run.
pub trait Job: Clone {
    fn run_id(&self) -> JobId;
    fn item_id(&self) -> i64;
    fn end(&mut self, how: Result<(), Stop>);
    /// Whether asking for `other` is asking for this one again.
    fn same(&self, other: &Self) -> bool {
        self.item_id() == other.item_id()
    }
}

/// Why a run failed. `unknown` is for what has no code of its own: `Unknown` talks about a
/// download.
pub fn reason(error: CommandError, unknown: ErrorCode) -> JobError {
    let code = match error.code {
        ErrorCode::Unknown => unknown,
        code => code,
    };
    let detail = error.detail;
    JobError { code, detail }
}

/// A place in the queue. Waiting for it gives the turn, and dropping it lets the next one go.
pub type Ticket = Pin<Box<dyn Future<Output = Result<OwnedSemaphorePermit, AcquireError>> + Send>>;

/// Gets in the queue for `turn` now, and not when somebody begins to wait for it.
pub fn take_ticket(turn: &Arc<Semaphore>) -> Ticket {
    let mut ticket = Box::pin(Arc::clone(turn).acquire_owned());
    // The semaphore counts from the first time it is asked.
    match ticket.as_mut().now_or_never() {
        Some(turn) => Box::pin(std::future::ready(turn)),
        None => ticket,
    }
}

pub struct Run<J, X> {
    job: J,
    /// What the add-on keeps with it.
    extra: X,
    /// It is over, and stays until it is tried again or dismissed.
    failed: bool,
    /// Dropped with the run, which is what tells its work to stop.
    _alive: watch::Sender<()>,
}

struct List<J, X> {
    runs: Vec<Run<J, X>>,
    closed: bool,
}

pub struct Runs<J, X> {
    list: Mutex<List<J, X>>,
    announce: Box<dyn Fn(&J) + Send + Sync>,
}

/// What came of asking for a run.
pub enum Started<J> {
    New(Gone, Ticket),
    /// The file has this one under way.
    Joined(J),
    /// Nothing gets in.
    Closed,
}

impl<J: Job, X: Default> Runs<J, X> {
    pub fn new(announce: impl Fn(&J) + Send + Sync + 'static) -> Self {
        let list = List {
            runs: Vec::new(),
            closed: false,
        };
        Self {
            list: Mutex::new(list),
            announce: Box::new(announce),
        }
    }

    fn lock(&self) -> MutexGuard<'_, List<J, X>> {
        self.list.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn list(&self) -> Vec<J> {
        self.lock().runs.iter().map(|run| run.job.clone()).collect()
    }

    /// Folders in `tmp/` that are in use.
    pub fn ids(&self) -> HashSet<JobId> {
        self.lock()
            .runs
            .iter()
            .map(|run| run.job.run_id())
            .collect()
    }

    pub fn any(&self, which: impl Fn(&J) -> bool) -> bool {
        self.lock().runs.iter().any(|run| which(&run.job))
    }

    /// Puts a run in the list, with what was kept with the same one, if it failed.
    /// `ticket` is asked for with the list held, and without one the run does not get in.
    pub fn start(&self, job: &J, ticket: impl FnOnce() -> Option<Ticket>) -> Started<J> {
        let mut list = self.lock();
        let Some(ticket) = (!list.closed).then(ticket).flatten() else {
            return Started::Closed;
        };
        let mine = |run: &Run<J, X>| run.job.same(job);
        if let Some(run) = list.runs.iter().find(|run| mine(run) && !run.failed) {
            return Started::Joined(run.job.clone());
        }
        let earlier = list.runs.extract_if(.., |run| mine(run)).next();
        let (alive, gone) = watch::channel(());
        list.runs.push(Run {
            job: job.clone(),
            extra: earlier.map_or_else(X::default, |run| run.extra),
            failed: false,
            _alive: alive,
        });
        (self.announce)(job);
        Started::New(Gone::new(gone), ticket)
    }

    /// Looks at a run, or changes it without a word: the next announcement carries it. Nothing when
    /// it is no longer in the list.
    pub fn with<T>(&self, run_id: &JobId, look: impl FnOnce(&mut J, &mut X) -> T) -> Option<T> {
        let mut list = self.lock();
        let run = list.runs.iter_mut().find(|r| r.job.run_id() == *run_id)?;
        Some(look(&mut run.job, &mut run.extra))
    }

    /// Changes a run and announces it, unless `change` gives nothing.
    pub fn change<T>(
        &self,
        run_id: &JobId,
        change: impl FnOnce(&mut J, &mut X) -> Option<T>,
    ) -> Option<T> {
        self.with(run_id, |job, extra| {
            let changed = change(job, extra)?;
            (self.announce)(job);
            Some(changed)
        })?
    }

    /// Changes a run at work and announces it. Canceled, it goes no further.
    pub fn advance(&self, run_id: &JobId, change: impl FnOnce(&mut J)) -> Result<(), Stop> {
        let advanced = self.change(run_id, |job, _| {
            change(job);
            Some(())
        });
        advanced.ok_or(Stop::Canceled)
    }

    /// Announces how a run ended, and takes it out unless it failed.
    pub fn finish(&self, run_id: &JobId, how: Result<(), Stop>) -> Option<Run<J, X>> {
        let mut list = self.lock();
        let at = list.runs.iter().position(|r| r.job.run_id() == *run_id)?;
        let run = &mut list.runs[at];
        run.failed = matches!(how, Err(Stop::Failed(_)));
        run.job.end(how);
        (self.announce)(&run.job);
        let stays = run.failed;
        (!stays).then(|| list.runs.remove(at))
    }

    /// Takes runs out and announces them as canceled.
    pub fn take_out(&self, which: impl Fn(&J) -> bool) -> Vec<Run<J, X>> {
        let mut list = self.lock();
        let mut out: Vec<_> = list.runs.extract_if(.., |run| which(&run.job)).collect();
        for run in &mut out {
            run.job.end(Err(Stop::Canceled));
            (self.announce)(&run.job);
        }
        out
    }

    /// The files that have a run and are no longer in the catalog. May block (SQLite).
    pub fn orphans(&self, history: &History) -> HashSet<i64> {
        let item = |run: &Run<J, X>| run.job.item_id();
        let mut items: HashSet<i64> = self.lock().runs.iter().map(item).collect();
        items.retain(|id| matches!(history.recording(*id), Ok(None)));
        items
    }

    /// From here on nothing gets in. What is in the list stays.
    pub fn close(&self) {
        self.lock().closed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[derive(Debug, Clone, PartialEq)]
    struct Work {
        run_id: JobId,
        item_id: i64,
        /// `queued`, a number of steps, or how it ended.
        stage: String,
    }

    impl Job for Work {
        fn run_id(&self) -> JobId {
            self.run_id
        }
        fn item_id(&self) -> i64 {
            self.item_id
        }
        fn end(&mut self, how: Result<(), Stop>) {
            self.stage = match how {
                Ok(()) => "done".into(),
                Err(Stop::Canceled) => "canceled".into(),
                Err(Stop::Failed(e)) => format!("failed: {}", e.detail),
            };
        }
    }

    fn work(item_id: i64) -> Work {
        Work {
            run_id: JobId::new_v4(),
            item_id,
            stage: "queued".into(),
        }
    }

    type Heard = Arc<Mutex<Vec<Work>>>;

    fn runs<X: Default>() -> (Arc<Runs<Work, X>>, Heard) {
        let heard = Heard::default();
        let ear = Arc::clone(&heard);
        let runs = Runs::new(move |work: &Work| ear.lock().unwrap().push(work.clone()));
        (Arc::new(runs), heard)
    }

    /// What was said of a run, in order.
    fn said_of(heard: &Heard, work: &Work) -> Vec<String> {
        let heard = heard.lock().unwrap();
        let its = heard.iter().filter(|w| w.run_id == work.run_id);
        its.map(|w| w.stage.clone()).collect()
    }

    fn add<X: Default>(runs: &Runs<Work, X>, item_id: i64) -> (Work, Gone) {
        let work = work(item_id);
        match runs.start(&work, free) {
            Started::New(gone, _) => (work, gone),
            _ => panic!("it did not get in"),
        }
    }

    /// The turn of somebody who has nobody before.
    fn free() -> Option<Ticket> {
        Some(take_ticket(&Arc::new(Semaphore::new(1))))
    }

    fn failure() -> Result<(), Stop> {
        Err(CommandError::unknown("why").into())
    }

    #[test]
    fn asking_again_joins_the_run_there_is() {
        let (runs, heard) = runs::<()>();
        let (first, _gone) = add(&runs, 1);
        let Started::Joined(same) = runs.start(&work(1), free) else {
            panic!("a file has one run at most");
        };
        assert_eq!(same, first);
        let (other, _gone) = add(&runs, 2);
        assert_eq!(runs.list(), [first, other]);
        assert_eq!(heard.lock().unwrap().len(), 2, "joining is no news");
    }

    #[test]
    fn a_new_run_goes_on_from_the_one_that_failed() {
        let (runs, _) = runs::<usize>();
        let (first, _gone) = add(&runs, 1);
        runs.with(&first.run_id, |_, sent| *sent = 7);
        assert!(runs.finish(&first.run_id, failure()).is_none());
        assert_eq!(runs.list()[0].stage, "failed: why", "it stays");

        let (second, _gone) = add(&runs, 1);
        assert_eq!(runs.ids(), [second.run_id].into());
        assert_eq!(runs.with(&second.run_id, |_, sent| *sent), Some(7));
        // One that did not fail leaves nothing for the next.
        assert!(runs.finish(&second.run_id, Ok(())).is_some());
        let (third, _gone) = add(&runs, 1);
        assert_eq!(runs.with(&third.run_id, |_, sent| *sent), Some(0));
    }

    /// Each one says its number with the list held, so nobody can hear them in another order.
    #[test]
    fn what_changes_is_announced_in_order() {
        let (runs, heard) = runs::<usize>();
        let (one, _gone) = add(&runs, 1);
        std::thread::scope(|threads| {
            for _ in 0..4 {
                threads.spawn(|| {
                    for _ in 0..200 {
                        runs.change(&one.run_id, |work, steps| {
                            *steps += 1;
                            work.stage = steps.to_string();
                            Some(())
                        });
                    }
                });
            }
        });
        let said = said_of(&heard, &one);
        let steps: Vec<_> = (1..=800).map(|n| n.to_string()).collect();
        assert_eq!(said[0], "queued");
        assert_eq!(said[1..], steps);
    }

    #[test]
    fn only_what_changes_is_announced() {
        let (runs, heard) = runs::<Option<&str>>();
        let (one, _gone) = add(&runs, 1);
        let answer = || runs.change(&one.run_id, |_, question| question.take());
        assert_eq!(answer(), None, "there is nothing to answer");
        runs.with(&one.run_id, |work, question| {
            work.stage = "asks".into();
            *question = Some("replace?");
        });
        assert_eq!(said_of(&heard, &one), ["queued"]);
        assert_eq!(answer(), Some("replace?"));
        assert_eq!(said_of(&heard, &one), ["queued", "asks"]);
        assert_eq!(answer(), None, "only once");
    }

    #[tokio::test]
    async fn canceling_tells_the_work_to_stop() {
        let (runs, heard) = runs::<()>();
        let (one, gone) = add(&runs, 1);
        let (two, stays) = add(&runs, 2);
        drop(runs.take_out(|work| work.run_id == one.run_id));
        gone.wait().await;
        assert_eq!(said_of(&heard, &one), ["queued", "canceled"]);
        let advanced = runs.advance(&one.run_id, |work| work.stage = "late".into());
        assert!(matches!(advanced, Err(Stop::Canceled)));

        assert!(runs.any(|work| work.run_id == two.run_id));
        assert!(runs.advance(&two.run_id, |_| {}).is_ok());
        let short = std::time::Duration::from_millis(20);
        assert!(tokio::time::timeout(short, stays.wait()).await.is_err());
    }

    /// What an add-on keeps on the disk with a run.
    #[derive(Default)]
    struct Folder {
        of: Option<Arc<Runs<Work, Folder>>>,
        deleted: Arc<AtomicUsize>,
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            if let Some(runs) = &self.of {
                assert!(runs.list.try_lock().is_ok(), "the others wait for it");
                self.deleted.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    #[test]
    fn what_leaves_is_dropped_by_who_took_it_out() {
        let (runs, _) = runs::<Folder>();
        let deleted = Arc::new(AtomicUsize::new(0));
        let [one, _two] = [1, 2].map(|item_id| {
            let (work, _gone) = add(&runs, item_id);
            runs.with(&work.run_id, |_, folder| {
                folder.of = Some(Arc::clone(&runs));
                folder.deleted = Arc::clone(&deleted);
            });
            work
        });
        let done = runs.finish(&one.run_id, Ok(()));
        let canceled = runs.take_out(|_| true);
        assert!(runs.list().is_empty());
        assert_eq!(deleted.load(Ordering::SeqCst), 0);
        drop((done, canceled));
        assert_eq!(deleted.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn runs_without_an_entry_in_the_catalog_are_found() {
        let (runs, heard) = runs::<()>();
        let (one, _gone) = add(&runs, 1);
        let (two, _gone) = add(&runs, 2);
        let empty = History::open_in_memory().unwrap();
        let orphans = runs.orphans(&empty);
        assert_eq!(orphans, [1, 2].into());
        assert_eq!(runs.list().len(), 2, "looking takes nobody out");
        runs.take_out(|work| orphans.contains(&work.item_id));
        assert!(runs.list().is_empty());
        for work in [one, two] {
            assert_eq!(said_of(&heard, &work), ["queued", "canceled"]);
        }
    }

    #[tokio::test]
    async fn the_turns_are_in_the_order_of_the_list() {
        let (runs, _) = runs::<()>();
        let turn = Arc::new(Semaphore::new(1));
        let mut tickets = [1, 2, 3, 4].map(|item_id| {
            let ticket = || Some(take_ticket(&turn));
            let Started::New(_, ticket) = runs.start(&work(item_id), ticket) else {
                panic!("it did not get in");
            };
            Some(ticket)
        });
        // The third one leaves without having waited, and the last one is who is in a hurry.
        tickets[2] = None;
        let order = Mutex::new(Vec::new());
        let waits = tickets.into_iter().enumerate().rev();
        let waits = waits.filter_map(|(n, ticket)| Some((n + 1, ticket?)));
        futures_util::future::join_all(waits.map(|(item_id, ticket)| {
            let order = &order;
            async move {
                let _turn = ticket.await.unwrap();
                order.lock().unwrap().push(item_id);
                tokio::task::yield_now().await;
            }
        }))
        .await;
        assert_eq!(order.into_inner().unwrap(), [1, 2, 4]);
        assert_eq!(turn.available_permits(), 1);
    }

    /// Of a file there can be more than one, if what they make of it is not the same.
    #[test]
    fn a_file_can_have_two_runs() {
        #[derive(Clone)]
        struct Part(Work, &'static str);
        impl Job for Part {
            fn run_id(&self) -> JobId {
                self.0.run_id
            }
            fn item_id(&self) -> i64 {
                self.0.item_id
            }
            fn end(&mut self, how: Result<(), Stop>) {
                self.0.end(how);
            }
            fn same(&self, other: &Self) -> bool {
                self.item_id() == other.item_id() && self.1 == other.1
            }
        }
        let runs = Runs::<Part, ()>::new(|_| {});
        let is_new = |part| matches!(runs.start(&Part(work(1), part), free), Started::New(..));
        assert!(is_new("voice") && is_new("text"));
        assert!(!is_new("voice") && !is_new("text"));
        assert_eq!(runs.list().len(), 2);
    }

    #[test]
    fn once_closed_nothing_gets_in() {
        let (runs, heard) = runs::<()>();
        assert!(matches!(runs.start(&work(1), || None), Started::Closed));
        let (one, _gone) = add(&runs, 1);
        runs.close();
        assert!(matches!(runs.start(&work(2), free), Started::Closed));
        assert!(matches!(runs.start(&work(1), free), Started::Closed));
        assert!(
            runs.advance(&one.run_id, |_| {}).is_ok(),
            "what is in goes on"
        );
        assert_eq!(heard.lock().unwrap().len(), 2);
    }

    #[test]
    fn finishing_one_that_was_taken_out_says_nothing() {
        let (runs, heard) = runs::<()>();
        let (one, _gone) = add(&runs, 1);
        runs.take_out(|_| true);
        for how in [Ok(()), Err(Stop::Canceled), failure()] {
            assert!(runs.finish(&one.run_id, how).is_none());
        }
        assert!(runs.list().is_empty());
        assert_eq!(said_of(&heard, &one), ["queued", "canceled"]);
    }

    #[test]
    fn a_failure_without_a_code_gets_that_of_the_add_on() {
        let of = |code| reason(CommandError::new(code, "why"), ErrorCode::SeparateFailed).code;
        assert_eq!(of(ErrorCode::Unknown), ErrorCode::SeparateFailed);
        assert_eq!(of(ErrorCode::DiskFull), ErrorCode::DiskFull);
    }
}
