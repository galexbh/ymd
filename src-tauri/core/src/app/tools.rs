//! The tools and the add-ons: installing, updating and removing them, and never under the feet of
//! what is using them.
//!
//! Every question about one of them names them all: a new add-on does not compile until somebody
//! says what happens when it is in use.

#![deny(clippy::wildcard_enum_match_arm)]

use super::{App, Event};
use crate::deps::karaoke::Karaoke;
use crate::deps::manager::{Canceled, ProgressFn};
use crate::deps::separator::Separator;
use crate::deps::transcriber::Transcriber;
use crate::deps::translator::Translator;
use crate::model::{
    CmdResult, CommandError, DepId, DepLevel, DepState, DepStatus, DepsReport, ErrorCode, JobId,
    SeparationQuality,
};
use std::sync::Arc;

const YTDLP_BUSY: &str = "yt-dlp cannot be changed while downloads are running";
const TRANSCRIBER_BUSY: &str = "the transcriber cannot be changed while it is in use";
const TRANSLATOR_BUSY: &str = "the translator cannot be changed while it is in use";
const SEPARATOR_BUSY: &str = "the separator cannot be changed while it is in use";
const KARAOKE_BUSY: &str = "karaoke cannot be changed while it is in use";

fn busy(why: &str) -> CommandError {
    CommandError::new(ErrorCode::Unknown, why)
}

/// What an install did, unless it was canceled: then everything is as it was.
fn unless_canceled(done: anyhow::Result<()>) -> anyhow::Result<()> {
    match done {
        Err(e) if e.is::<Canceled>() => Ok(()),
        done => done,
    }
}

impl App {
    fn progress(&self) -> ProgressFn {
        let shell = Arc::clone(&self.core.shell);
        Arc::new(move |p| shell.emit(Event::DepProgress(&p)))
    }

    pub async fn tools_report(&self, check_latest: bool) -> CmdResult<DepsReport> {
        Ok(self.core.deps().await.report(check_latest).await?)
    }

    /// Tells the window how the tools are now. The folder can be another one than when what
    /// changed them began.
    async fn tools_changed(&self) -> CmdResult<DepsReport> {
        let report = self.tools_report(false).await?;
        self.core.shell.emit(Event::DepsChanged(&report));
        Ok(report)
    }

    /// Whether no download is using yt-dlp.
    fn ytdlp_is_free(&self) -> bool {
        self.jobs.active_count() == 0
    }

    async fn has_separator(&self) -> bool {
        matches!(self.core.separator().await, Separator::Ready(_))
    }

    async fn has_karaoke(&self) -> bool {
        matches!(self.core.karaoke().await, Karaoke::Ready(_))
    }

    async fn has_transcriber(&self) -> bool {
        matches!(self.core.transcriber().await, Transcriber::Ready(_))
    }

    /// Whether nothing needs `id`, be it there or not.
    fn not_needed(&self, id: DepId) -> CmdResult<()> {
        let (transcripts, karaoke) = (&self.transcripts, &self.karaoke);
        let transcriber = || transcripts.needs_transcriber() || karaoke.needs_transcriber();
        let separator = || self.separations.needs_separator() || karaoke.needs_separator();
        let drawn = || {
            let others = self.characters.needs_karaoke() || self.venues.needs_karaoke();
            others || self.included.needs_karaoke()
        };
        let sung = || karaoke.needs_karaoke() || drawn();
        let (needed, why) = match id {
            DepId::Ytdlp => (!self.ytdlp_is_free(), YTDLP_BUSY),
            DepId::Transcriber => (transcriber(), TRANSCRIBER_BUSY),
            DepId::Translator => (transcripts.needs_translator(), TRANSLATOR_BUSY),
            DepId::Separator => (separator(), SEPARATOR_BUSY),
            DepId::Karaoke => (sung(), KARAOKE_BUSY),
            // What is running keeps the file it began with (`deps::manager`).
            DepId::Ffmpeg | DepId::Node | DepId::Aria2c | DepId::Atomicparsley => return Ok(()),
        };
        if needed {
            return Err(busy(why));
        }
        Ok(())
    }

    /// Whether nothing is using the files of `id`. What needs one that is not there waits for it
    /// to be installed.
    async fn free_to_change(&self, id: DepId) -> CmdResult<()> {
        let Err(busy) = self.not_needed(id) else {
            return Ok(());
        };
        let there = match id {
            DepId::Transcriber => self.has_transcriber().await,
            DepId::Translator => matches!(self.core.translator().await, Translator::Ready(_)),
            DepId::Separator => self.has_separator().await,
            DepId::Karaoke => self.has_karaoke().await,
            DepId::Ytdlp | DepId::Ffmpeg | DepId::Node | DepId::Aria2c | DepId::Atomicparsley => {
                true
            }
        };
        if there {
            return Err(busy);
        }
        Ok(())
    }

    /// Installs or updates `id`. Canceled, the report says that it is still as it was.
    pub async fn install_tool(&self, id: DepId) -> CmdResult<DepsReport> {
        self.free_to_change(id).await?;
        // The programs of the separator run once and again during a separation, so they all have to
        // be of one version. That of Karaoke stays open for as long as a song.
        let updates = match id {
            DepId::Ytdlp => true,
            DepId::Separator => self.has_separator().await,
            DepId::Karaoke => self.has_karaoke().await,
            DepId::Ffmpeg
            | DepId::Node
            | DepId::Aria2c
            | DepId::Atomicparsley
            | DepId::Transcriber
            | DepId::Translator => false,
        };
        let free = || {
            if updates {
                self.not_needed(id)?;
            }
            Ok(())
        };
        let deps = self.core.deps().await;
        unless_canceled(deps.install_if(id, self.progress(), free).await)?;
        self.tools_changed().await
    }

    /// Installs what a run could not be translated without: the translator, if it is not there,
    /// and the languages it said. One that is already in use is not touched.
    pub async fn install_translator_for(&self, run_id: &JobId) -> CmdResult<DepsReport> {
        let nothing = || busy("that file is not waiting for the translator");
        let pairs = self.transcripts.missing_models(run_id);
        let pairs = pairs.ok_or_else(nothing)?;
        let deps = self.core.deps().await;
        unless_canceled(deps.install_languages(&pairs, self.progress()).await)?;
        self.tools_changed().await
    }

    /// Installs what a separation could not go on without: the separator, if it is not there, and
    /// the large model when that is the quality it asked for.
    pub async fn install_separator_for(&self, run_id: &JobId) -> CmdResult<DepsReport> {
        let nothing = || busy("that file is not waiting for the separator");
        let quality = self.separations.missing_for(run_id);
        let best = quality.ok_or_else(nothing)? == SeparationQuality::Best;
        let deps = self.core.deps().await;
        unless_canceled(deps.install_separator(best, self.progress()).await)?;
        self.tools_changed().await
    }

    /// Installs everything that a song could not be prepared without. What is already there is not
    /// touched.
    pub async fn install_karaoke_for(&self, run_id: &JobId) -> CmdResult<DepsReport> {
        let nothing = || busy("that song is not waiting for anything to install");
        let hears = self.karaoke.missing_for(run_id).ok_or_else(nothing)?;
        let deps = self.core.deps().await;
        let install = async {
            if !self.has_karaoke().await {
                deps.install(DepId::Karaoke, self.progress()).await?;
            }
            if !self.has_separator().await {
                deps.install_separator(false, self.progress()).await?;
            }
            if hears && !self.has_transcriber().await {
                deps.install(DepId::Transcriber, self.progress()).await?;
            }
            Ok(())
        };
        unless_canceled(install.await)?;
        self.tools_changed().await
    }

    /// Stops the install of `id`; whoever asked for it gets its answer then.
    pub async fn cancel_install(&self, id: DepId) {
        self.core.deps().await.cancel(id);
    }

    pub async fn remove_tool(&self, id: DepId) -> CmdResult<DepsReport> {
        self.free_to_change(id).await?;
        let deps = self.core.deps().await;
        deps.remove_if(id, || Ok(self.not_needed(id)?)).await?;
        self.tools_changed().await
    }

    /// Installs every required + recommended dependency that is missing (Node.js only when no
    /// other JS runtime was detected).
    pub async fn install_recommended(&self) -> CmdResult<DepsReport> {
        let deps = self.core.deps().await;
        let report = deps.report(false).await?;
        for d in &report.deps {
            if wanted_by_install_recommended(d, &report) {
                match deps.install(d.id, self.progress()).await {
                    Err(e) if e.is::<Canceled>() => break,
                    done => done?,
                }
            }
        }
        self.tools_changed().await
    }

    /// Background auto-update of yt-dlp. Skips while jobs run, also when one began while it was
    /// downloading.
    pub async fn auto_update(&self) {
        if !self.core.settings().auto_update || !self.ytdlp_is_free() {
            return;
        }
        let deps = self.core.deps().await;
        let report = match deps.report(true).await {
            Ok(report) => report,
            Err(e) => {
                log::warn!("auto-update: cannot tell how the tools are: {e:#}");
                return;
            }
        };
        let free = || {
            if self.ytdlp_is_free() {
                Ok(())
            } else {
                Err(Canceled.into())
            }
        };
        for d in report.deps.iter().filter(|d| d.id == DepId::Ytdlp) {
            if (d.update_available && matches!(d.state, DepState::Installed | DepState::System))
                || (d.state == DepState::Missing && self.core.settings().onboarded)
            {
                let done = deps.install_if(d.id, self.progress(), free).await;
                if let Err(e) = unless_canceled(done) {
                    log::warn!("auto-update failed: {e:#}");
                }
            }
        }
        note_untold(&self.tools_changed().await);
    }
}

/// The window shows what it was last told, and nobody is waiting for the answer.
fn note_untold(told: &CmdResult<DepsReport>) {
    if let Err(e) = told {
        tracing::warn!(detail = %e.detail, "the window was not told how the tools are now");
    }
}

/// Whether "install what's needed" installs `d`: missing required + recommended deps, with
/// Node.js only when no usable JS runtime was detected. A system Node that yt-dlp cannot use
/// (too old) leaves no runtime, so the managed one is installed next to it.
fn wanted_by_install_recommended(d: &DepStatus, report: &DepsReport) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::logging::written_by;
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
    fn the_window_not_told_is_written_down() {
        let told = Ok(report(vec![], false));
        assert_eq!(written_by(|| note_untold(&told)), "");
        let untold = Err(busy("the folder is gone"));
        let log = written_by(|| note_untold(&untold));
        assert!(
            log.contains("was not told") && log.contains("the folder is gone"),
            "{log}"
        );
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
