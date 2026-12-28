//! Unit tests of [`super`]. Everything that runs a program is in `tests/separations.rs`.

use super::*;
use crate::model::MediaKind;
use std::future::Future;
use std::pin::Pin;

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
