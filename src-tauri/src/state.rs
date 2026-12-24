//! Application state, and the real `JobEnv` built on it. Owner: integration (main thread).

use crate::auth::keychain::SecretStore;
use crate::deps::manager::DepsManager;
use crate::deps::Tools;
use crate::history::History;
use crate::jobs::{JobEnv, JobManager};
use crate::model::{
    EnqueueRequest, Job, JobId, PendingJob, Preset, QueueSchedule, Settings, EVT_JOB_REMOVED,
    EVT_JOB_UPDATE, EVT_QUEUE_SCHEDULE,
};
use crate::paths::AppPaths;
use std::path::PathBuf;
use std::sync::{Arc, PoisonError, RwLock};
use tauri::{AppHandle, Emitter};

/// Everything but the job queue, which runs on top of it (see the `JobEnv` impl).
pub struct Core {
    pub app: AppHandle,
    pub deps: tokio::sync::RwLock<Arc<DepsManager>>,
    pub history: Arc<History>,
    pub keychain: Arc<dyn SecretStore>,
    /// Held while a settings change is saved and applied.
    pub saving_settings: tokio::sync::Mutex<()>,
    paths: RwLock<Arc<AppPaths>>,
    settings: RwLock<Arc<Settings>>,
}

/// What the commands get. The fields and methods of [`Core`] are reached through it.
pub struct AppState {
    core: Arc<Core>,
    pub jobs: Arc<JobManager>,
}

impl AppState {
    pub fn new(core: Core) -> Self {
        let core = Arc::new(core);
        Self {
            jobs: JobManager::new(core.clone()),
            core,
        }
    }
}

impl std::ops::Deref for AppState {
    type Target = Core;
    fn deref(&self) -> &Core {
        &self.core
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
        self.deps.read().await.tools().await
    }
    /// The running executable, used as the `--netrc-cmd` helper.
    pub fn helper_exe() -> PathBuf {
        std::env::current_exe().unwrap_or_else(|_| PathBuf::from("ymd"))
    }
    pub fn has_credentials(&self) -> bool {
        self.keychain.list().map(|l| !l.is_empty()).unwrap_or(false)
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
    fn completed(&self, job: &Job, preset: &Preset) {
        if let Err(e) = self.history.record(job, preset) {
            log::warn!("history record failed: {e:#}");
        }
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
