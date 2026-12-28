use super::State;
use ymd_core::model::{CmdResult, EnqueueRequest, Job, JobId, PendingJob, ProbeResult};

#[tauri::command]
pub async fn probe(state: State<'_>, url: String) -> CmdResult<ProbeResult> {
    state.probe(&url).await
}

#[tauri::command]
pub async fn enqueue(state: State<'_>, req: EnqueueRequest) -> CmdResult<Job> {
    Ok(state.jobs.enqueue(req).await?)
}

#[tauri::command]
pub async fn jobs_list(state: State<'_>) -> CmdResult<Vec<Job>> {
    Ok(state.jobs.list())
}

#[tauri::command]
pub async fn job_cancel(state: State<'_>, id: JobId) -> CmdResult<()> {
    Ok(state.jobs.cancel(&id).await?)
}

/// Pauses these downloads, all at once so none of them starts when another one stops. Returns
/// before yt-dlp has gone: each one is announced as paused when it is.
#[tauri::command]
pub async fn jobs_pause(state: State<'_>, ids: Vec<JobId>) -> CmdResult<()> {
    state.jobs.pause(&ids);
    Ok(())
}

#[tauri::command]
pub async fn job_retry(state: State<'_>, id: JobId) -> CmdResult<Job> {
    Ok(state.jobs.retry(&id).await?)
}

#[tauri::command]
pub async fn job_remove(state: State<'_>, id: JobId) -> CmdResult<()> {
    state.remove_job(&id).await
}

#[tauri::command]
pub async fn jobs_clear_finished(state: State<'_>) -> CmdResult<Vec<JobId>> {
    Ok(state.clear_finished())
}

/// Holds queued jobs until `at` (RFC 3339) or, with `None`, clears the schedule and starts
/// them now. Returns the stored schedule (`None` when `at` already passed).
#[tauri::command]
pub async fn queue_schedule(state: State<'_>, at: Option<String>) -> CmdResult<Option<String>> {
    state.schedule(at.as_deref())
}

/// Current scheduled queue start (RFC 3339, UTC), if any.
#[tauri::command]
pub async fn queue_schedule_get(state: State<'_>) -> CmdResult<Option<String>> {
    Ok(state.scheduled())
}

/// Accession number the next enqueued job will receive (shown on the intake card).
#[tauri::command]
pub async fn jobs_next_seq(state: State<'_>) -> CmdResult<u64> {
    Ok(state.jobs.next_seq().await)
}

/// Downloads a previous session left unfinished, minus the ones already back in the list.
#[tauri::command]
pub async fn jobs_pending(state: State<'_>) -> CmdResult<Vec<PendingJob>> {
    state.pending().await
}

/// Goes on with the given downloads: paused in this session or left unfinished by another one.
#[tauri::command]
pub async fn jobs_resume(state: State<'_>, ids: Vec<JobId>) -> CmdResult<Vec<Job>> {
    state.resume(&ids).await
}

/// Forgets unfinished downloads and deletes their partial files.
#[tauri::command]
pub async fn jobs_discard_pending(state: State<'_>, ids: Vec<JobId>) -> CmdResult<()> {
    state.discard_pending(ids).await
}
