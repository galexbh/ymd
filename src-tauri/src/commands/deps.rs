use super::{blocking, State};
use crate::deps::manager::{Canceled, ProgressFn};
use crate::deps::separator::Separator;
use crate::deps::transcriber::Transcriber;
use crate::deps::translator::Translator;
use crate::model::{
    CmdResult, CommandError, DepId, DepLevel, DepState, DepStatus, DepsReport, ErrorCode, JobId,
    SeparationQuality, EVT_DEPS_CHANGED, EVT_DEPS_PROGRESS,
};
use crate::state::AppState;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

fn progress_fn(app: &AppHandle) -> ProgressFn {
    let app = app.clone();
    Arc::new(move |p| {
        let _ = app.emit(EVT_DEPS_PROGRESS, &p);
    })
}

#[tauri::command]
pub async fn deps_report(state: State<'_>, check_latest: bool) -> CmdResult<DepsReport> {
    let deps = state.core.deps.read().await.clone();
    Ok(deps.report(check_latest).await?)
}

/// Whether no download is using yt-dlp.
fn ytdlp_is_free(state: &AppState) -> bool {
    state.jobs.active_count() == 0
}

fn busy(why: &str) -> CommandError {
    CommandError::new(ErrorCode::Unknown, why)
}

const YTDLP_BUSY: &str = "yt-dlp cannot be changed while downloads are running";
const TRANSCRIBER_BUSY: &str = "the transcriber cannot be changed while it is in use";
const TRANSLATOR_BUSY: &str = "the translator cannot be changed while it is in use";
const SEPARATOR_BUSY: &str = "the separator cannot be changed while it is in use";

async fn has_separator(state: &State<'_>) -> CmdResult<bool> {
    let deps = state.core.deps.read().await.clone();
    blocking(move || CmdResult::Ok(matches!(deps.separator(), Separator::Ready(_)))).await
}

/// Whether nothing needs `id`, be it there or not.
fn not_needed(state: &AppState, id: DepId) -> CmdResult<()> {
    let why = match id {
        DepId::Ytdlp if !ytdlp_is_free(state) => YTDLP_BUSY,
        DepId::Transcriber if state.transcripts.needs_transcriber() => TRANSCRIBER_BUSY,
        DepId::Translator if state.transcripts.needs_translator() => TRANSLATOR_BUSY,
        DepId::Separator if state.separations.needs_separator() => SEPARATOR_BUSY,
        _ => return Ok(()),
    };
    Err(busy(why))
}

/// Whether nothing is using the files of `id`. What needs one that is not there waits for it to be
/// installed.
async fn free_to_change(state: &State<'_>, id: DepId) -> CmdResult<()> {
    let Err(busy) = not_needed(state, id) else {
        return Ok(());
    };
    let deps = state.core.deps.read().await.clone();
    let there = move || match id {
        DepId::Transcriber => matches!(deps.transcriber(), Transcriber::Ready(_)),
        DepId::Translator => matches!(deps.translator(), Translator::Ready(_)),
        DepId::Separator => matches!(deps.separator(), Separator::Ready(_)),
        _ => true,
    };
    if blocking(move || CmdResult::Ok(there())).await? {
        return Err(busy);
    }
    Ok(())
}

/// Tells every window how the tools are now. The folder can be another one than when what
/// changed them began.
async fn announce(app: &AppHandle, core: &crate::state::Core) -> CmdResult<DepsReport> {
    let deps = core.deps.read().await.clone();
    let report = deps.report(false).await?;
    let _ = app.emit(EVT_DEPS_CHANGED, &report);
    Ok(report)
}

/// Installs or updates `id`. Canceled with `deps_cancel`, the report says that it is still as it
/// was.
#[tauri::command]
pub async fn deps_install(app: AppHandle, state: State<'_>, id: DepId) -> CmdResult<DepsReport> {
    free_to_change(&state, id).await?;
    let deps = state.core.deps.read().await.clone();
    // Its programs run once and again during a separation, so they all have to be of one version.
    let updates_separator = id == DepId::Separator && has_separator(&state).await?;
    let free = || {
        if id == DepId::Ytdlp && !ytdlp_is_free(&state) {
            return Err(busy(YTDLP_BUSY).into());
        }
        if updates_separator && state.separations.needs_separator() {
            return Err(busy(SEPARATOR_BUSY).into());
        }
        Ok(())
    };
    match deps.install_if(id, progress_fn(&app), free).await {
        Err(e) if e.is::<Canceled>() => {}
        done => done?,
    }
    announce(&app, &state.core).await
}

/// Installs what a run could not be translated without: the translator, if it is not there, and
/// the languages it said. One that is already in use is not touched.
#[tauri::command]
pub async fn translator_install(
    app: AppHandle,
    state: State<'_>,
    run_id: JobId,
) -> CmdResult<DepsReport> {
    let nothing = || busy("that file is not waiting for the translator");
    let pairs = state.transcripts.missing_models(&run_id);
    let pairs = pairs.ok_or_else(nothing)?;
    let deps = state.core.deps.read().await.clone();
    match deps.install_languages(&pairs, progress_fn(&app)).await {
        Err(e) if e.is::<Canceled>() => {}
        done => done?,
    }
    announce(&app, &state.core).await
}

/// Installs what a separation could not go on without: the separator, if it is not there, and the
/// large model when that is the quality it asked for.
#[tauri::command]
pub async fn separator_install(
    app: AppHandle,
    state: State<'_>,
    run_id: JobId,
) -> CmdResult<DepsReport> {
    let nothing = || busy("that file is not waiting for the separator");
    let quality = state.separations.missing_for(&run_id);
    let best = quality.ok_or_else(nothing)? == SeparationQuality::Best;
    let deps = state.core.deps.read().await.clone();
    match deps.install_separator(best, progress_fn(&app)).await {
        Err(e) if e.is::<Canceled>() => {}
        done => done?,
    }
    announce(&app, &state.core).await
}

/// Stops the install of `id`; `deps_install` answers then.
#[tauri::command]
pub async fn deps_cancel(state: State<'_>, id: DepId) -> CmdResult<()> {
    state.core.deps.read().await.cancel(id);
    Ok(())
}

#[tauri::command]
pub async fn deps_remove(app: AppHandle, state: State<'_>, id: DepId) -> CmdResult<DepsReport> {
    free_to_change(&state, id).await?;
    let deps = state.core.deps.read().await.clone();
    deps.remove_if(id, || Ok(not_needed(&state, id)?)).await?;
    announce(&app, &state.core).await
}

/// Whether "install what's needed" installs `d`: missing required + recommended deps, with
/// Node.js only when no usable JS runtime was detected. A system Node that yt-dlp cannot use
/// (too old) leaves no runtime, so the managed one is installed next to it.
pub fn wanted_by_install_recommended(d: &DepStatus, report: &DepsReport) -> bool {
    let no_runtime = report.js_runtime.is_none();
    let wanted = match d.level {
        DepLevel::Required => true,
        DepLevel::Recommended => d.id != DepId::Node || no_runtime,
        DepLevel::Optional => false,
    };
    let absent = d.state == DepState::Missing
        || (d.id == DepId::Node && d.state == DepState::System && no_runtime);
    wanted && absent && d.can_install
}

/// Installs every required + recommended dependency that is missing (Node.js only when no
/// other JS runtime was detected).
#[tauri::command]
pub async fn deps_install_recommended(app: AppHandle, state: State<'_>) -> CmdResult<DepsReport> {
    let deps = state.core.deps.read().await.clone();
    let report = deps.report(false).await?;
    for d in &report.deps {
        if wanted_by_install_recommended(d, &report) {
            match deps.install(d.id, progress_fn(&app)).await {
                Err(e) if e.is::<Canceled>() => break,
                done => done?,
            }
        }
    }
    announce(&app, &state.core).await
}

/// Background auto-update of yt-dlp (called on startup and every 24h). Skips while jobs run, also
/// when one began while it was downloading.
pub async fn auto_update(app: AppHandle, state: Arc<AppState>) {
    if !state.core.settings().auto_update || !ytdlp_is_free(&state) {
        return;
    }
    let deps = state.core.deps.read().await.clone();
    let report = match deps.report(true).await {
        Ok(report) => report,
        Err(e) => {
            log::warn!("auto-update: cannot tell how the tools are: {e:#}");
            return;
        }
    };
    let free = || {
        if ytdlp_is_free(&state) {
            Ok(())
        } else {
            Err(Canceled.into())
        }
    };
    for d in report.deps.iter().filter(|d| d.id == DepId::Ytdlp) {
        if (d.update_available && matches!(d.state, DepState::Installed | DepState::System))
            || (d.state == DepState::Missing && state.core.settings().onboarded)
        {
            match deps.install_if(d.id, progress_fn(&app), free).await {
                Err(e) if !e.is::<Canceled>() => log::warn!("auto-update failed: {e:#}"),
                _ => {}
            }
        }
    }
    let _ = announce(&app, &state.core).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{JsRuntimeInfo, JsRuntimeName};

    fn dep(id: DepId, level: DepLevel, state: DepState) -> DepStatus {
        DepStatus {
            id,
            level,
            state,
            version: None,
            path: None,
            latest: None,
            update_available: false,
            verified: false,
            can_install: true,
            manual_hint: None,
            size: None,
            languages: vec![],
            error: None,
        }
    }

    fn report(deps: Vec<DepStatus>, runtime: bool) -> DepsReport {
        DepsReport {
            bin_dir: "bin".into(),
            deps,
            js_runtime: runtime.then(|| JsRuntimeInfo {
                name: JsRuntimeName::Node,
                path: "node".into(),
                version: Some("24.21.0".into()),
                managed: false,
            }),
            js_runtimes_found: vec![],
        }
    }

    fn wanted(deps: Vec<DepStatus>, runtime: bool) -> Vec<DepId> {
        let r = report(deps, runtime);
        r.deps
            .iter()
            .filter(|d| wanted_by_install_recommended(d, &r))
            .map(|d| d.id)
            .collect()
    }

    #[test]
    fn install_recommended_selection() {
        use DepLevel::*;
        use DepState::*;
        let deps = || {
            vec![
                dep(DepId::Ytdlp, Required, Missing),
                dep(DepId::Ffmpeg, Required, Installed),
                dep(DepId::Node, Recommended, Missing),
                dep(DepId::Aria2c, Optional, Missing),
            ]
        };
        assert_eq!(wanted(deps(), false), vec![DepId::Ytdlp, DepId::Node]);
        assert_eq!(wanted(deps(), true), vec![DepId::Ytdlp]);
        // A system Node yt-dlp rejected (no runtime): install the managed one.
        let sys = vec![dep(DepId::Node, Recommended, System)];
        assert_eq!(wanted(sys.clone(), false), vec![DepId::Node]);
        assert!(wanted(sys, true).is_empty());
        let mut manual = dep(DepId::Ffmpeg, Required, Missing);
        manual.can_install = false;
        assert!(wanted(vec![manual], false).is_empty());
    }
}
