//! What everything shares, and the real side of the ports of the queue, the add-ons and Telegram.

use super::blocking;
use super::shell::{Event, Shell};
use crate::addon;
use crate::auth::keychain::SecretStore;
use crate::deps::karaoke::Karaoke as KaraokeProgram;
use crate::deps::manager::DepsManager;
use crate::deps::separator::Separator;
use crate::deps::transcriber::Transcriber;
use crate::deps::translator::Translator;
use crate::deps::Tools;
use crate::history::albums::Placed;
use crate::history::History;
use crate::jobs::{JobEnv, JobManager};
use crate::karaoke::characters::CharacterEnv;
use crate::karaoke::venues::VenueEnv;
use crate::karaoke::{Karaoke, KaraokeEnv};
use crate::model::{
    AlbumChoice, CmdResult, CommandError, EnqueueRequest, Job, JobId, KaraokePrep, PendingJob,
    Preset, ProbeResult, QueueSchedule, RoomServer, SeparationJob, Settings, SingState, SingVoice,
    SoundCheck, TelegramSend, TelegramStatus, TranscriptJob,
};
use crate::paths::AppPaths;
use crate::rooms::cloud::{Cloud, CloudEnv, ServerStore, SystemStore};
use crate::rooms::Rooms;
use crate::separate::{SeparateEnv, Separations};
use crate::telegram::key::{KeyStore, SystemKeys};
use crate::telegram::{Later, Telegram, TelegramEnv};
use crate::transcribe::{TranscriptEnv, Transcripts};
use crate::ytdlp::progress::SavedFile;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, PoisonError, RwLock, Weak};

/// Everything but the job queue, the add-ons and Telegram, which run on top of it (see the `JobEnv`,
/// `TranscriptEnv`, `SeparateEnv`, `KaraokeEnv`, `CharacterEnv`, `VenueEnv`, `TelegramEnv`,
/// `CloudEnv` and `RoomsEnv` impls).
pub struct Core {
    pub shell: Arc<dyn Shell>,
    pub deps: tokio::sync::RwLock<Arc<DepsManager>>,
    pub history: Arc<History>,
    /// It also gives the passwords, so only `app` reaches it.
    pub(super) keychain: Arc<dyn SecretStore>,
    /// Held while a settings change is saved and applied.
    pub saving_settings: tokio::sync::Mutex<()>,
    paths: RwLock<Arc<AppPaths>>,
    settings: RwLock<Arc<Settings>>,
    /// Weak: they own this `Core`.
    works: OnceLock<Works>,
}

/// The queue, what works on files of the catalog, and the rooms.
pub(super) struct Works {
    pub jobs: Weak<JobManager>,
    pub transcripts: Weak<Transcripts>,
    pub separations: Weak<Separations>,
    pub karaoke: Weak<Karaoke>,
    pub telegram: Weak<Telegram>,
    pub cloud: Weak<Cloud>,
    pub rooms: Weak<Rooms>,
}

/// What says which accounts yt-dlp may use.
pub(super) struct Accounts {
    settings: Arc<Settings>,
    paths: Arc<AppPaths>,
    keychain: Arc<dyn SecretStore>,
}

impl Accounts {
    fn any(&self) -> bool {
        match self.keychain.list() {
            Ok(accounts) => !accounts.is_empty(),
            Err(e) => {
                log::warn!("accounts: cannot read them, going on without: {e:#}");
                false
            }
        }
    }

    /// May block: the keychain can wait for the person to unlock it.
    pub(super) fn args(&self, req: Option<&EnqueueRequest>) -> Vec<String> {
        crate::auth::args_for(
            &self.settings.cookies,
            &self.paths,
            self.any(),
            &Core::helper_exe(),
            req,
        )
    }
}

impl Core {
    pub fn new(
        shell: Arc<dyn Shell>,
        paths: AppPaths,
        settings: Settings,
        history: Arc<History>,
        keychain: Arc<dyn SecretStore>,
    ) -> Self {
        let deps = DepsManager::new(paths.clone(), settings.ytdlp_channel);
        Self {
            shell,
            deps: tokio::sync::RwLock::new(Arc::new(deps)),
            history,
            keychain,
            saving_settings: tokio::sync::Mutex::new(()),
            paths: RwLock::new(Arc::new(paths)),
            settings: RwLock::new(Arc::new(settings)),
            works: OnceLock::new(),
        }
    }

    /// Who works on top of it: the files of the catalog are theirs too, and the chat of Telegram and
    /// the rooms use the queue.
    pub(super) fn serves(&self, works: Works) {
        if self.works.set(works).is_err() {
            log::error!("the works of a core are set only once");
        }
    }

    /// The catalog is another one: stops what is being made from files that are no longer in it. May
    /// block (SQLite).
    pub fn forget_gone(&self) {
        let Some(works) = self.works.get() else {
            return;
        };
        if let Some(transcripts) = works.transcripts.upgrade() {
            transcripts.forget_gone();
        }
        if let Some(separations) = works.separations.upgrade() {
            separations.forget_gone();
        }
        if let Some(karaoke) = works.karaoke.upgrade() {
            karaoke.forget_gone();
        }
        if let Some(telegram) = works.telegram.upgrade() {
            telegram.forget_gone();
        }
        // The copy of a room can be one that nobody prepared.
        if let Some(rooms) = works.rooms.upgrade() {
            rooms.songs_changed();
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
    /// The manager of the tools in use now. Not under its lock: what it does can take long, and
    /// saving settings would wait.
    pub async fn deps(&self) -> Arc<DepsManager> {
        self.deps.read().await.clone()
    }
    pub async fn tools(&self) -> Tools {
        self.deps().await.tools().await
    }
    pub async fn transcriber(&self) -> Transcriber {
        let deps = self.deps().await;
        let found = tokio::task::spawn_blocking(move || deps.transcriber()).await;
        found.unwrap_or(Transcriber::Missing)
    }
    pub async fn translator(&self) -> Translator {
        let deps = self.deps().await;
        let found = tokio::task::spawn_blocking(move || deps.translator()).await;
        found.unwrap_or(Translator::Missing)
    }
    pub async fn separator(&self) -> Separator {
        let deps = self.deps().await;
        let found = tokio::task::spawn_blocking(move || deps.separator()).await;
        found.unwrap_or(Separator::Missing)
    }
    pub async fn karaoke(&self) -> KaraokeProgram {
        let deps = self.deps().await;
        let found = tokio::task::spawn_blocking(move || deps.karaoke()).await;
        found.unwrap_or(KaraokeProgram::Missing)
    }
    /// Whether ymd speaks English now.
    pub fn english(&self) -> bool {
        let system = self.shell.locale();
        self.settings().language.is_english(system.as_deref())
    }
    /// The running executable, used as the `--netrc-cmd` helper.
    pub fn helper_exe() -> PathBuf {
        std::env::current_exe().unwrap_or_else(|_| PathBuf::from("ymd"))
    }
    pub(super) fn accounts(&self) -> Accounts {
        Accounts {
            settings: self.settings(),
            paths: self.paths(),
            keychain: Arc::clone(&self.keychain),
        }
    }
    pub fn auth_args(&self, req: Option<&EnqueueRequest>) -> Vec<String> {
        self.accounts().args(req)
    }
    /// One of the works, while there is one.
    pub(super) fn work<T>(&self, which: impl FnOnce(&Works) -> &Weak<T>) -> CmdResult<Arc<T>> {
        let work = self.works.get().and_then(|works| which(works).upgrade());
        work.ok_or_else(|| CommandError::unknown("ymd is closing"))
    }
    pub(super) fn queue(&self) -> CmdResult<Arc<JobManager>> {
        self.work(|works| &works.jobs)
    }
    fn telegram(&self) -> Option<Arc<Telegram>> {
        self.works.get()?.telegram.upgrade()
    }
    fn rooms(&self) -> Option<Arc<Rooms>> {
        self.works.get()?.rooms.upgrade()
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
        self.shell.emit(Event::Job(job));
        if let Some(telegram) = self.telegram() {
            telegram.heard(job);
        }
        if let Some(rooms) = self.rooms() {
            rooms.job(job);
        }
    }
    fn schedule_changed(&self, start_at: Option<&str>) {
        let payload = QueueSchedule {
            start_at: start_at.map(String::from),
        };
        self.shell.emit(Event::QueueSchedule(&payload));
    }
    fn first_seq(&self) -> u64 {
        // Accession numbers continue after the last archived download.
        self.history.max_seq_hint() + 1
    }
    /// Records history only: the UI decides whether a system notification is worth it
    /// (`src/app/jobNotice.ts`: in the background, with «notifyDownloads» on, bursts grouped).
    fn saved(
        &self,
        job: &Job,
        preset: &Preset,
        file: &SavedFile,
        album: Option<&AlbumChoice>,
    ) -> anyhow::Result<Placed> {
        let placed = self.history.record_in(job, preset, file, album)?;
        // The entry of a file that was downloaded again is a new one.
        self.forget_gone();
        Ok(placed)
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
        self.shell.emit(Event::JobRemoved(id));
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
        Box::pin(Core::transcriber(self))
    }
    fn translator(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Translator> + Send + '_>> {
        Box::pin(Core::translator(self))
    }
    fn auth_args(&self) -> Vec<String> {
        Core::auth_args(self, None)
    }
    fn english(&self) -> bool {
        Core::english(self)
    }
    fn tmp_dir(&self) -> PathBuf {
        self.paths().tmp_dir()
    }
    fn history(&self) -> &History {
        &self.history
    }
    fn emit(&self, job: &TranscriptJob) {
        self.shell.emit(Event::Transcript(job));
        if let Some(telegram) = self.telegram() {
            telegram.heard_transcript(job);
        }
    }
}

/// The separations' view of the live app.
impl SeparateEnv for Core {
    fn tools(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Tools> + Send + '_>> {
        Box::pin(Core::tools(self))
    }
    fn separator(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Separator> + Send + '_>> {
        Box::pin(Core::separator(self))
    }
    fn english(&self) -> bool {
        Core::english(self)
    }
    fn tmp_dir(&self) -> PathBuf {
        self.paths().tmp_dir()
    }
    fn history(&self) -> &History {
        &self.history
    }
    fn emit(&self, job: &SeparationJob) {
        self.shell.emit(Event::Separation(job));
        if let Some(telegram) = self.telegram() {
            telegram.heard_separation(job);
        }
    }
}

/// Karaoke's view of the live app.
impl KaraokeEnv for Core {
    fn settings(&self) -> Arc<Settings> {
        Core::settings(self)
    }
    fn tools(&self) -> addon::Later<'_, Tools> {
        Box::pin(Core::tools(self))
    }
    fn karaoke(&self) -> addon::Later<'_, KaraokeProgram> {
        Box::pin(Core::karaoke(self))
    }
    fn separator(&self) -> addon::Later<'_, Separator> {
        Box::pin(Core::separator(self))
    }
    fn transcriber(&self) -> addon::Later<'_, Transcriber> {
        Box::pin(Core::transcriber(self))
    }
    fn auth_args(&self) -> Vec<String> {
        Core::auth_args(self, None)
    }
    fn tmp_dir(&self) -> PathBuf {
        self.paths().tmp_dir()
    }
    fn songs_dir(&self) -> PathBuf {
        self.paths().songs_dir()
    }
    fn history(&self) -> &History {
        &self.history
    }
    fn prep(&self, prep: &KaraokePrep) {
        self.shell.emit(Event::KaraokePrep(prep));
        if let Some(rooms) = self.rooms() {
            rooms.prep(prep);
        }
    }
    fn songs_changed(&self) {
        self.shell.emit(Event::KaraokeSongs);
        if let Some(rooms) = self.rooms() {
            rooms.songs_changed();
        }
    }
    fn sing(&self, state: &SingState) {
        self.shell.emit(Event::KaraokeSing(state));
    }
    fn voice(&self, voice: &SingVoice) {
        self.shell.emit(Event::KaraokeVoice(voice));
    }
    fn check(&self, check: &SoundCheck) {
        self.shell.emit(Event::KaraokeCheck(check));
    }
}

/// What the characters of Karaoke see of the live app.
impl CharacterEnv for Core {
    fn karaoke(&self) -> addon::Later<'_, KaraokeProgram> {
        Box::pin(Core::karaoke(self))
    }
    fn english(&self) -> bool {
        Core::english(self)
    }
    fn tmp_dir(&self) -> PathBuf {
        self.paths().tmp_dir()
    }
    fn characters_dir(&self) -> PathBuf {
        self.paths().characters_dir()
    }
    fn open_page(&self, page: &str) -> CmdResult<()> {
        self.shell.open_page(page)
    }
    fn open_folder(&self, folder: &Path) -> CmdResult<()> {
        self.shell.open_folder(folder)
    }
    fn show_file(&self, file: &Path) -> CmdResult<()> {
        self.shell.show_file(file)
    }
}

/// What the stages of Karaoke see of the live app.
impl VenueEnv for Core {
    fn karaoke(&self) -> addon::Later<'_, KaraokeProgram> {
        Box::pin(Core::karaoke(self))
    }
    fn english(&self) -> bool {
        Core::english(self)
    }
    fn tmp_dir(&self) -> PathBuf {
        self.paths().tmp_dir()
    }
    fn venues_dir(&self) -> PathBuf {
        self.paths().venues_dir()
    }
    fn open_page(&self, page: &str) -> CmdResult<()> {
        self.shell.open_page(page)
    }
    fn open_folder(&self, folder: &Path) -> CmdResult<()> {
        self.shell.open_folder(folder)
    }
    fn show_file(&self, file: &Path) -> CmdResult<()> {
        self.shell.show_file(file)
    }
}

/// Telegram's view of the live app.
impl TelegramEnv for Core {
    fn settings(&self) -> Arc<Settings> {
        Core::settings(self)
    }
    fn tools(&self) -> Later<'_, Tools> {
        Box::pin(Core::tools(self))
    }
    fn english(&self) -> bool {
        Core::english(self)
    }
    fn tmp_dir(&self) -> PathBuf {
        self.paths().tmp_dir()
    }
    fn history(&self) -> &History {
        &self.history
    }
    fn keys(&self) -> &dyn KeyStore {
        &SystemKeys
    }
    fn notes(&self) -> PathBuf {
        self.paths().auth_dir().join("telegram.json")
    }
    fn clipboard(&self) -> Option<String> {
        self.shell.clipboard()
    }
    fn clear_clipboard(&self) {
        self.shell.clear_clipboard();
    }
    fn status(&self, status: &TelegramStatus) {
        self.shell.emit(Event::TelegramStatus(status));
    }
    fn send(&self, send: &TelegramSend) {
        self.shell.emit(Event::TelegramSend(send));
    }
    fn download(&self, request: EnqueueRequest) -> Later<'_, CmdResult<Job>> {
        Box::pin(async move { Ok(self.queue()?.enqueue(request).await?) })
    }
    fn job(&self, id: &JobId) -> Option<Job> {
        self.queue().ok()?.job(id)
    }
    fn resume(&self, id: JobId) -> Later<'_, CmdResult<()>> {
        Box::pin(async move {
            let (jobs, history) = (self.queue()?, Arc::clone(&self.history));
            let mut left = blocking(move || history.pending_list()).await?;
            left.retain(|pending| pending.id == id);
            jobs.resume(left).await;
            Ok(())
        })
    }
    fn cancel(&self, id: JobId) -> Later<'_, CmdResult<()>> {
        Box::pin(async move { Ok(self.queue()?.cancel(&id).await?) })
    }
    fn probe<'a>(&'a self, url: &'a str) -> Later<'a, CmdResult<ProbeResult>> {
        Box::pin(self.ask_about(url))
    }
    fn separations(&self) -> CmdResult<Arc<Separations>> {
        self.work(|works| &works.separations)
    }
    fn transcripts(&self) -> CmdResult<Arc<Transcripts>> {
        self.work(|works| &works.transcripts)
    }
}

/// The view of the live app that the server of the rooms has.
impl CloudEnv for Core {
    fn english(&self) -> bool {
        Core::english(self)
    }
    fn store(&self) -> &dyn ServerStore {
        &SystemStore
    }
    fn clipboard(&self) -> Option<String> {
        self.shell.clipboard()
    }
    fn clear_clipboard(&self) {
        self.shell.clear_clipboard();
    }
    fn open_page(&self, page: &str) -> CmdResult<()> {
        self.shell.open_page(page)
    }
    fn changed(&self, server: &RoomServer) {
        self.shell.emit(Event::RoomServer(server));
    }
}
