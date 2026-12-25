//! The jobs' folders in `tmp/`, one per job, named by its id.

use crate::model::JobId;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// `tmp/<id>`: where yt-dlp works for a job, named by its id in lowercase, hyphenated form.
pub(super) fn job_dir(tmp_dir: &Path, id: &JobId) -> PathBuf {
    tmp_dir.join(id.to_string())
}

/// The job a folder of `tmp/` belongs to; `None` for a name [`job_dir`] would not give.
fn job_of_dir(name: &str) -> Option<JobId> {
    JobId::try_parse(name)
        .ok()
        .filter(|id| id.to_string() == name)
}

/// Deletes `tmp/<id>` of a discarded job.
pub fn discard_tmp(tmp_dir: &Path, id: &JobId) -> bool {
    std::fs::remove_dir_all(job_dir(tmp_dir, id)).is_ok()
}

/// Removes job dirs in `tmp_dir` (named by a job's UUID) that belong to no pending job; other
/// entries (e.g. cookie copies, see `auth::cookies::sweep_stale_copies`) are left alone.
/// Returns how many were removed.
pub fn sweep_orphan_tmp(tmp_dir: &Path, keep: &HashSet<JobId>) -> usize {
    let Ok(entries) = std::fs::read_dir(tmp_dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        let id = job_of_dir(&entry.file_name().to_string_lossy());
        if !is_dir || id.is_none_or(|id| keep.contains(&id)) {
            continue;
        }
        if std::fs::remove_dir_all(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Removes a job's tmp dir. Windows may keep handles open briefly after a kill, so retry.
/// `false` when the dir is still there (the caller remembers it for `sweep_tmp`).
pub(super) async fn remove_dir_retrying(dir: &Path) -> bool {
    for _ in 0..20 {
        match tokio::fs::remove_dir_all(dir).await {
            Ok(()) => return true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
    log::warn!("could not remove {}; will retry later", dir.display());
    false
}
