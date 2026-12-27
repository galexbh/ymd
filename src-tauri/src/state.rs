//! Application state, and the real `JobEnv` built on it. Owner: integration (main thread).

use crate::auth::keychain::SecretStore;
use crate::deps::manager::DepsManager;
use crate::deps::transcriber::Transcriber;
use crate::deps::translator::Translator;
use crate::deps::Tools;
use crate::history::History;
use crate::jobs::{JobEnv, JobManager};
use crate::model::{
    EnqueueRequest, Job, JobId, PendingJob, Preset, QueueSchedule, Settings, TranscriptJob,
    EVT_JOB_REMOVED, EVT_JOB_UPDATE, EVT_QUEUE_SCHEDULE, EVT_TRANSCRIPT_UPDATE,
};
use crate::paths::AppPaths;
use crate::transcribe::{TranscriptEnv, Transcripts};
use crate::ytdlp::progress::SavedFile;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, PoisonError, RwLock, Weak};
use tauri::{AppHandle, Emitter};

/// Everything but the job queue and the transcripts, which run on top of it (see the `JobEnv`
/// and `TranscriptEnv` impls).
pub struct Core {
    pub app: AppHandle,
    pub deps: tokio::sync::RwLock<Arc<DepsManager>>,
    pub history: Arc<History>,
    pub keychain: Arc<dyn SecretStore>,
    /// Held while a settings change is saved and applied.
    pub saving_settings: tokio::sync::Mutex<()>,
    paths: RwLock<Arc<AppPaths>>,
    settings: RwLock<Arc<Settings>>,
    /// Told when a download replaces a file of the catalog. Weak: it owns this `Core`.
    transcripts: OnceLock<Weak<Transcripts>>,
}

/// What the commands get.
pub struct AppState {
    pub core: Arc<Core>,
    pub jobs: Arc<JobManager>,
    pub transcripts: Arc<Transcripts>,
}

impl AppState {
    pub fn new(core: Core) -> Self {
        let core = Arc::new(core);
        let transcripts = Transcripts::new(core.clone());
        // Never set before: `core` was made just now.
        let _ = core.transcripts.set(Arc::downgrade(&transcripts));
        Self {
            jobs: JobManager::new(core.clone()),
            transcripts,
            core,
        }
    }
}

impl Core {
    pub fn new(
        app: AppHandle,
        paths: AppPaths,
        settings: Settings,
        history: Arc<History>,
        keychain: Arc<dyn SecretStore>,
    ) -> Self {
        let deps = DepsManager::new(paths.clone(), settings.ytdlp_channel);
        Self {
            app,
            deps: tokio::sync::RwLock::new(Arc::new(deps)),
            history,
            keychain,
            saving_settings: tokio::sync::Mutex::new(()),
            paths: RwLock::new(Arc::new(paths)),
            settings: RwLock::new(Arc::new(settings)),
            transcripts: OnceLock::new(),
        }
    }

    /// The paths in use now. A snapshot: a later change of the tools folder does not alter it.
    pub fn paths(&self) -> Arc<AppPaths> {
        let current = self.paths.read().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(&current)
    }
    pub fn set_paths(&self, paths: Arc<AppPaths>) {
        *self.paths.write().unwrap_or_else(PoisonError::into_inner) = paths;
    }
    /// The settings in use now. A snapshot, like [`Core::paths`].
    pub fn settings(&self) -> Arc<Settings> {
        let current = self.settings.read().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(&current)
    }
    pub fn set_settings(&self, settings: Arc<Settings>) {
        *self
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner) = settings;
    }
    /// Changes the settings in place and returns the result.
    pub fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> Arc<Settings> {
        let mut current = self
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        change(Arc::make_mut(&mut current));
        Arc::clone(&current)
    }
    pub async fn tools(&self) -> Tools {
        // Not under the lock: it may look for the runtimes, and saving settings would wait.
        let deps = self.deps.read().await.clone();
        deps.tools().await
    }
    /// The running executable, used as the `--netrc-cmd` helper.
    pub fn helper_exe() -> PathBuf {
        std::env::current_exe().unwrap_or_else(|_| PathBuf::from("ymd"))
    }
    pub fn has_credentials(&self) -> bool {
        match self.keychain.list() {
            Ok(accounts) => !accounts.is_empty(),
            Err(e) => {
                log::warn!("accounts: cannot read them, going on without: {e:#}");
                false
            }
        }
    }
    pub fn auth_args(&self, req: Option<&EnqueueRequest>) -> Vec<String> {
        crate::auth::args_for(
            &self.settings().cookies,
            &self.paths(),
            self.has_credentials(),
            &Self::helper_exe(),
            req,
        )
    }
}

/// The queue's view of the live app.
impl JobEnv for Core {
    fn settings(&self) -> Arc<Settings> {
        Core::settings(self)
    }
    fn tools(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Tools> + Send + '_>> {
        Box::pin(Core::tools(self))
    }
    fn auth_args(&self, req: &EnqueueRequest) -> Vec<String> {
        Core::auth_args(self, Some(req))
    }
    fn tmp_dir(&self) -> PathBuf {
        self.paths().tmp_dir()
    }
    fn archive_file(&self) -> PathBuf {
        self.paths().archive_file()
    }
    fn emit(&self, job: &Job) {
        let _ = self.app.emit(EVT_JOB_UPDATE, job);
    }
    fn schedule_changed(&self, start_at: Option<&str>) {
        let payload = QueueSchedule {
            start_at: start_at.map(String::from),
        };
        let _ = self.app.emit(EVT_QUEUE_SCHEDULE, &payload);
    }
    fn first_seq(&self) -> u64 {
        // Accession numbers continue after the last archived download.
        self.history.max_seq_hint() + 1
    }
    /// Records history only: the UI decides whether a system notification is worth it
    /// (`src/app/jobNotice.ts`: in the background, with «notifyDownloads» on, bursts grouped).
    fn saved(&self, job: &Job, preset: &Preset, file: &SavedFile) {
        if let Err(e) = self.history.record(job, preset, file) {
            log::warn!("history record failed: {e:#}");
        }
        // The entry of a file that was downloaded again is a new one.
        if let Some(transcripts) = self.transcripts.get().and_then(Weak::upgrade) {
            transcripts.forget_gone();
        }
    }
    fn is_filed(&self, path: &str) -> bool {
        self.history.has_file(path).unwrap_or_else(|e| {
            log::warn!("could not look for a file in the history: {e:#}");
            true
        })
    }
    fn pending_save(&self, pending: &PendingJob) {
        if let Err(e) = self.history.pending_save(pending) {
            log::warn!("pending job save failed: {e:#}");
        }
    }
    fn pending_delete(&self, id: &JobId) {
        if let Err(e) = self.history.pending_delete(id) {
            log::warn!("pending job delete failed: {e:#}");
        }
    }
    /// An old finished job was evicted from the list: the UI drops its row too.
    fn removed(&self, id: &JobId) {
        let _ = self.app.emit(EVT_JOB_REMOVED, id);
    }
}

/// The transcripts' view of the live app.
impl TranscriptEnv for Core {
    fn settings(&self) -> Arc<Settings> {
        Core::settings(self)
    }
    fn tools(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Tools> + Send + '_>> {
        Box::pin(Core::tools(self))
    }
    fn transcriber(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Transcriber> + Send + '_>> {
        Box::pin(async {
            let deps = self.deps.read().await.clone();
            let found = tokio::task::spawn_blocking(move || deps.transcriber()).await;
            found.unwrap_or(Transcriber::Missing)
        })
    }
    fn translator(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Translator> + Send + '_>> {
        Box::pin(async {
            let deps = self.deps.read().await.clone();
            let found = tokio::task::spawn_blocking(move || deps.translator()).await;
            found.unwrap_or(Translator::Missing)
        })
    }
    fn auth_args(&self) -> Vec<String> {
        Core::auth_args(self, None)
    }
    fn tmp_dir(&self) -> PathBuf {
        self.paths().tmp_dir()
    }
    fn history(&self) -> &History {
        &self.history
    }
    fn emit(&self, job: &TranscriptJob) {
        let _ = self.app.emit(EVT_TRANSCRIPT_UPDATE, job);
    }
}
