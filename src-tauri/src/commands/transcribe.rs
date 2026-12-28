use super::State;
use ymd_core::model::{CmdResult, JobId, TranscribeRequest, TranscriptJob};

/// Asks for the captions and the text of a file of the catalog. A file that is already being
/// worked on answers with the run it has.
#[tauri::command]
pub async fn transcript_start(
    state: State<'_>,
    req: TranscribeRequest,
) -> CmdResult<TranscriptJob> {
    state.transcripts.start(req).await
}

/// Answers a run that found files with its names: replace them, or drop the new text.
#[tauri::command]
pub async fn transcript_resolve(state: State<'_>, run_id: JobId, replace: bool) -> CmdResult<()> {
    state.transcripts.resolve(&run_id, replace).await
}

/// Stops a run, or forgets one that failed.
#[tauri::command]
pub async fn transcript_cancel(state: State<'_>, run_id: JobId) -> CmdResult<()> {
    state.transcripts.cancel(&run_id);
    Ok(())
}

/// The runs under way, waiting for an answer or failed.
#[tauri::command]
pub async fn transcripts_list(state: State<'_>) -> CmdResult<Vec<TranscriptJob>> {
    Ok(state.transcripts.list())
}
