//! Unit tests of [`super`]. Everything that runs a program is in `tests/separations.rs`.

use super::*;
use crate::model::{JobStage, MediaKind};
use crate::ytdlp::progress::SavedFile;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::time::Duration;

/// Without programs: nothing gets to run.
struct Nothing {
    history: History,
}

impl SeparateEnv for Nothing {
    fn tools(&self) -> Pin<Box<dyn Future<Output = Tools> + Send + '_>> {
        Box::pin(async { Tools::default() })
    }
    fn separator(&self) -> Pin<Box<dyn Future<Output = Separator> + Send + '_>> {
        Box::pin(async { Separator::Unavailable })
    }
    fn english(&self) -> bool {
        true
    }
    fn tmp_dir(&self) -> PathBuf {
        PathBuf::new()
    }
    fn history(&self) -> &History {
        &self.history
    }
    fn emit(&self, _: &SeparationJob) {}
}

/// What was made for a run that is canceled while it asks about its names: gigabytes, maybe.
#[test]
fn what_nobody_waits_for_is_removed_where_it_may_block() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("run");
    std::fs::create_dir(&folder).unwrap();
    let ready = Ready {
        item: Recording {
            id: 1,
            url: String::new(),
            title: String::new(),
            filepath: String::new(),
            kind: MediaKind::Audio,
            video_id: None,
            clip: false,
            preset_id: None,
        },
        stamp: Stamp::of(root.path()).unwrap(),
        drafts: Vec::new(),
        agreed: Vec::new(),
        _dir: Folder(folder.clone()),
    };
    let conflict = Saved::Conflict(Vec::new(), Waiting::Files(Box::new(ready)));
    let history = History::open_in_memory().unwrap();
    let separations = Separations::new(Arc::new(Nothing { history }), Arc::new(Semaphore::new(1)));
    let run_id = JobId::new_v4();
    let work = separations.finish(&run_id, Ok(conflict));
    assert!(crate::addon::waits_for_a_thread(work));
    assert!(!folder.exists());
}

/// Whoever asks first about the separator waits for the answer. There is no program behind it, so
/// a run that gets its turn begins, fails and gives it back.
struct Slow {
    root: tempfile::TempDir,
    history: History,
    asked: AtomicBool,
    answer: Semaphore,
    /// Those that had their turn, in order.
    worked: Mutex<Vec<JobId>>,
}

impl SeparateEnv for Slow {
    fn tools(&self) -> Pin<Box<dyn Future<Output = Tools> + Send + '_>> {
        Box::pin(async { Tools::default() })
    }
    fn separator(&self) -> Pin<Box<dyn Future<Output = Separator> + Send + '_>> {
        Box::pin(async {
            if !self.asked.swap(true, Ordering::SeqCst) {
                drop(self.answer.acquire().await);
            }
            Separator::Ready(Engine {
                exe: PathBuf::new(),
                fast: PathBuf::new(),
                best: None,
            })
        })
    }
    fn english(&self) -> bool {
        true
    }
    fn tmp_dir(&self) -> PathBuf {
        self.root.path().join("tmp")
    }
    fn history(&self) -> &History {
        &self.history
    }
    fn emit(&self, job: &SeparationJob) {
        if job.stage == Stage::Audio {
            self.worked.lock().unwrap().push(job.run_id);
        }
    }
}

impl Slow {
    /// Puts a song in the catalog, which numbers them from 1.
    fn song(&self, item_id: i64) -> SeparateRequest {
        let path = self.root.path().join(format!("{item_id}.mp3"));
        std::fs::write(&path, "a song").unwrap();
        let job = serde_json::from_value(serde_json::json!({
            "id": JobId::new_v4(), "seq": 1, "url": "", "title": "", "thumbnail": null,
            "presetId": "", "kind": MediaKind::Audio, "stage": JobStage::Done, "progress": 1.0,
            "downloadedBytes": null, "totalBytes": null, "speed": null, "eta": null,
            "outputDir": "", "filepath": path, "error": null, "playlistIndex": null,
            "playlistCount": null, "createdAt": "2026-12-28T10:00:00Z", "finishedAt": null,
        }));
        let file = SavedFile {
            path: path.to_string_lossy().into_owned(),
            site: None,
            video_id: Some(item_id.to_string()),
            title: None,
            url: None,
            thumbnail: None,
        };
        let settings = crate::settings::defaults(self.root.path(), self.root.path());
        let preset = &settings.presets[0];
        self.history.record(&job.unwrap(), preset, &file).unwrap();
        SeparateRequest {
            item_id,
            outputs: vec![Output::Vocals],
            quality: Quality::Fast,
        }
    }

    /// Waits until these are all that had their turn, in this order, and nobody has it.
    async fn until_worked(&self, runs: &[JobId], turn: &Semaphore) {
        let all = || self.worked.lock().unwrap().len() >= runs.len();
        until(|| all() && turn.available_permits() == 1).await;
        assert_eq!(*self.worked.lock().unwrap(), runs);
    }
}

async fn until(is_so: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < Duration::from_secs(20), "it never is");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Two songs that are asked for one after the other, the first one still being looked at.
async fn two() -> (Arc<Slow>, Arc<Semaphore>, Arc<Separations>, [JobId; 2]) {
    let env = Arc::new(Slow {
        root: tempfile::tempdir().unwrap(),
        history: History::open_in_memory().unwrap(),
        asked: AtomicBool::new(false),
        answer: Semaphore::new(0),
        worked: Mutex::default(),
    });
    let turn = Arc::new(Semaphore::new(1));
    let separations = Separations::new(env.clone(), Arc::clone(&turn));
    let first = separations.start(env.song(1)).await.unwrap();
    until(|| env.asked.load(Ordering::SeqCst)).await;
    let second = separations.start(env.song(2)).await.unwrap();
    (env, turn, separations, [first.run_id, second.run_id])
}

#[tokio::test]
async fn they_work_in_the_order_they_were_asked_for() {
    let (env, turn, _separations, [first, second]) = two().await;
    // The second one has all it needs.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(env.worked.lock().unwrap().is_empty());
    env.answer.add_permits(1);
    env.until_worked(&[first, second], &turn).await;
}

/// Whatever is being looked at: it can be in a disk of the network that does not answer.
#[tokio::test]
async fn nobody_waits_behind_a_run_that_was_canceled() {
    let (env, turn, separations, [first, second]) = two().await;
    separations.cancel(&first);
    env.until_worked(&[second], &turn).await;
}

/// The answer can take hours. With it, the run goes to the end of the queue.
#[tokio::test]
async fn nobody_waits_behind_a_question() {
    let (env, turn, separations, [first, second]) = two().await;
    let taken = names::place(&env.root.path().join("1.mp3"), Output::Vocals, true);
    std::fs::write(taken, "mine").unwrap();
    env.answer.add_permits(1);
    env.until_worked(&[second], &turn).await;
    assert_eq!(separations.list()[0].stage, Stage::Conflict);
    separations.resolve(&first, true).await.unwrap();
    env.until_worked(&[second, first], &turn).await;
}
