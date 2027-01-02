//! IPC contract shared with the frontend (`src/ipc/types.ts`).
//!
//! Every type here is serialized with `camelCase` field names and lowercase /
//! snake_case enum tags so the TypeScript mirror stays mechanical. Changing a
//! type here requires changing `src/ipc/types.ts` in the same commit.

use crate::paths::without_home;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ───────────────────────────── Removing ymd ─────────────────────────────

/// What goes if the person removes ymd, and what does not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovalPreview {
    /// The tools and the add-ons, also those in folders that are not in use any more.
    pub tools_bytes: u64,
    /// The songs of Karaoke, its characters and its stages.
    pub songs_bytes: u64,
    /// The catalog, the cookies, the settings and what the window keeps.
    pub data_bytes: u64,
    /// The files of the catalog that are in their place. They stay.
    pub downloads: u64,
    /// The person has a server for the rooms in their account of Cloudflare. It stays.
    pub room_server: bool,
    /// The person has a bot in Telegram. It stays.
    pub telegram_bot: bool,
    /// The uninstaller of the system does it. If not, ymd deletes everything and the person takes the
    /// program away.
    pub uninstaller: bool,
}

// ───────────────────────────── Dependencies ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DepId {
    Ytdlp,
    Ffmpeg,
    /// Managed Node.js LTS (JS runtime for yt-dlp's EJS).
    Node,
    Aria2c,
    Atomicparsley,
    /// Speech to text on this computer: the `ymd-transcribe` program and its model.
    Transcriber,
    /// Translation on this computer: the `ymd-translate` program and a model for each language.
    Translator,
    /// Voice and music apart on this computer: the `ymd-separate` programs and their models.
    Separator,
    /// What gets a song ready to be sung and plays it: the `ymd-karaoke` program.
    Karaoke,
}

impl DepId {
    pub const ALL: [DepId; 9] = [
        DepId::Ytdlp,
        DepId::Ffmpeg,
        DepId::Node,
        DepId::Aria2c,
        DepId::Atomicparsley,
        DepId::Transcriber,
        DepId::Translator,
        DepId::Separator,
        DepId::Karaoke,
    ];

    /// Whether it is a program of ymd's own. The system never has a copy of it.
    pub fn is_own(self) -> bool {
        matches!(
            self,
            DepId::Transcriber | DepId::Translator | DepId::Separator | DepId::Karaoke
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DepLevel {
    Required,
    Recommended,
    Optional,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DepState {
    /// Managed by ymd inside the bin dir.
    Installed,
    /// Found on the system (PATH / Homebrew), not managed by ymd.
    System,
    Missing,
    Installing,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DepStatus {
    pub id: DepId,
    pub level: DepLevel,
    pub state: DepState,
    pub version: Option<String>,
    pub path: Option<String>,
    pub latest: Option<String>,
    pub update_available: bool,
    /// Whether the last install was checked against a published checksum.
    pub verified: bool,
    /// ymd can download it for this OS/arch.
    pub can_install: bool,
    /// Copyable package-manager command when `can_install` is false (e.g. `brew install aria2`).
    pub manual_hint: Option<String>,
    /// Bytes it takes on disk, or to download while it is missing. Only for what is large enough
    /// to say it before: the programs of ymd's own.
    pub size: Option<u64>,
    /// Models the translator has, such as `en-es`. Empty for every other tool.
    pub languages: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JsRuntimeName {
    Deno,
    Node,
    Bun,
    Quickjs,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsRuntimeInfo {
    pub name: JsRuntimeName,
    pub path: String,
    pub version: Option<String>,
    /// Installed by ymd (managed Node.js) rather than found on PATH.
    pub managed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DepsReport {
    pub bin_dir: String,
    pub deps: Vec<DepStatus>,
    /// The runtime yt-dlp will be given via `--js-runtimes`, if any.
    pub js_runtime: Option<JsRuntimeInfo>,
    /// All runtimes detected, in priority order.
    pub js_runtimes_found: Vec<JsRuntimeInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DepPhase {
    Resolving,
    Downloading,
    Verifying,
    Extracting,
    Done,
    /// `deps_cancel` stopped it: nothing changed.
    Canceled,
    Error,
}

/// Event `deps://progress`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DepProgress {
    pub id: DepId,
    pub phase: DepPhase,
    pub received: u64,
    pub total: Option<u64>,
    pub message: Option<String>,
}

// ───────────────────────────── Probe ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProbeKind {
    Video,
    Playlist,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatInfo {
    pub format_id: String,
    pub ext: String,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub abr: Option<f64>,
    pub filesize: Option<u64>,
    pub note: Option<String>,
    /// Of sound. The window has no use for it.
    #[serde(skip)]
    pub channels: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistEntry {
    /// 1-based index as understood by `--playlist-items`.
    pub index: u32,
    pub id: Option<String>,
    /// yt-dlp's name for the entry's site (`Youtube`); with `id`, what `history_owned` asks for.
    pub site: Option<String>,
    pub title: Option<String>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub kind: ProbeKind,
    pub url: String,
    pub id: Option<String>,
    /// yt-dlp's name for the site (`Youtube`), without the variant `extractor` carries.
    pub site: Option<String>,
    pub title: String,
    pub uploader: Option<String>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    pub extractor: Option<String>,
    pub formats: Vec<FormatInfo>,
    /// Highest video height available (videos only).
    pub max_height: Option<u32>,
    pub entries: Vec<PlaylistEntry>,
}

// ───────────────────────────── Presets & settings ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Video,
    Audio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VideoContainer {
    Mp4,
    Mkv,
    Webm,
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioFormat {
    Best,
    Mp3,
    M4a,
    Opus,
    Flac,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoOptions {
    /// `None` = best available.
    pub max_height: Option<u32>,
    pub container: VideoContainer,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioOptions {
    pub format: AudioFormat,
    /// yt-dlp `--audio-quality`: "0".."10" (VBR) or a bitrate like "320K".
    pub quality: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostProcess {
    pub embed_thumbnail: bool,
    pub embed_metadata: bool,
    pub embed_subs: bool,
    /// e.g. "es.*,en.*". Empty = yt-dlp default.
    pub sub_langs: String,
    /// SponsorBlock categories to remove; empty = disabled.
    pub sponsorblock_remove: Vec<String>,
    /// Audio only: split an "Artist - Title" video title into the artist and title tags
    /// (needs `embed_metadata`).
    #[serde(default)]
    pub split_artist_title: bool,
    /// Audio only: center-crop the embedded cover to a square (needs `embed_thumbnail`).
    #[serde(default)]
    pub square_cover: bool,
    /// Audio only: EBU R128 loudness normalization while re-encoding (not with `AudioFormat::Best`).
    #[serde(default)]
    pub normalize_volume: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub kind: MediaKind,
    pub video: VideoOptions,
    pub audio: AudioOptions,
    pub postprocess: PostProcess,
    /// Overrides the per-kind default folder.
    pub output_dir: Option<String>,
    pub builtin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    System,
    Es,
    En,
}

impl Language {
    /// `System` follows `system_locale` (a BCP 47 / POSIX tag) and, like the UI, falls back to
    /// Spanish.
    pub fn is_english(self, system_locale: Option<&str>) -> bool {
        match self {
            Self::En => true,
            Self::Es => false,
            Self::System => system_locale
                .map(|l| l.trim().to_ascii_lowercase())
                .is_some_and(|l| l.starts_with("en") && !l[2..].starts_with(char::is_alphabetic)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    Comfortable,
    Compact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Radius {
    Sharp,
    Soft,
    Round,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeSettings {
    pub mode: ThemeMode,
    /// Hex `#rrggbb`; `None` = the theme's own accent.
    pub accent: Option<String>,
    pub density: Density,
    pub radius: Radius,
    /// 0.875 – 1.25
    pub font_scale: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    Stable,
    Nightly,
    Master,
}

/// When ymd looks at the clipboard (only on window focus): never, for links to known
/// video/audio sites, or for any http(s) link (suggested, never auto-filled).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClipboardWatch {
    Off,
    #[default]
    Known,
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Browser {
    Brave,
    Chrome,
    Chromium,
    Edge,
    Firefox,
    Opera,
    Safari,
    Vivaldi,
    Whale,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum CookieSource {
    None,
    /// Read live from the browser on each download. Firefox and Safari only: Chromium browsers
    /// go through the extension (Windows encrypts their cookies so yt-dlp cannot read them).
    Browser {
        browser: Browser,
        profile: Option<String>,
    },
    /// ymd's cookies.txt in the app data dir, kept up to date by the ymd Cookies extension
    /// (Chromium browsers).
    Extension,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub language: Language,
    pub theme: ThemeSettings,
    pub video_dir: String,
    pub audio_dir: String,
    /// Ask for a folder on every enqueue.
    pub ask_each_time: bool,
    /// yt-dlp output template, relative to the target folder.
    pub filename_template: String,
    pub concurrency: u32,
    /// `None` = platform default (`%LOCALAPPDATA%\ymd\bin` on Windows).
    pub bin_dir: Option<String>,
    pub ytdlp_channel: UpdateChannel,
    pub auto_update: bool,
    pub use_download_archive: bool,
    pub use_aria2c: bool,
    pub cookies: CookieSource,
    pub presets: Vec<Preset>,
    pub default_preset_id: String,
    pub onboarded: bool,
    /// Clipboard link detection on window focus. Fields from here on default when a
    /// document leaves them out.
    #[serde(default)]
    pub clipboard_watch: ClipboardWatch,
    /// The window's X hides ymd to the system tray instead of quitting (default on).
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    /// The one-time «ymd sigue en la bandeja» notice was shown. Set by the backend.
    #[serde(default)]
    pub tray_hint_shown: bool,
    /// Download speed cap in MB/s for jobs that start afterwards (1..=1000). `None` =
    /// unlimited.
    #[serde(default)]
    pub limit_rate_mbps: Option<u32>,
    /// System notification when a download finishes or fails while ymd is in the background.
    /// Default on.
    #[serde(default = "default_true")]
    pub notify_downloads: bool,
    /// Proxy, IP version, timeout and retries for every yt-dlp run (downloads, link analysis,
    /// cookie test). Missing in older files = all defaults.
    #[serde(default)]
    pub network: NetworkSettings,
}

/// Which IP family yt-dlp connects over (`-4` / `-6`); `Auto` passes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IpVersion {
    #[default]
    Auto,
    V4,
    V6,
}

/// Network options passed to yt-dlp. `None` = yt-dlp's own default.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NetworkSettings {
    /// Normalized `scheme://host[:port]` (http, https, socks4, socks4a, socks5, socks5h).
    /// Never carries credentials: `settings::sanitize` drops a URL with user or password.
    pub proxy: Option<String>,
    pub ip_version: IpVersion,
    /// `--socket-timeout` in seconds (1..=300).
    pub socket_timeout_s: Option<u32>,
    /// `--retries` and `--fragment-retries` (0..=50).
    pub retries: Option<u32>,
}

fn default_true() -> bool {
    true
}

// ───────────────────────────── Jobs ─────────────────────────────

/// A UUID, so an id coming from the UI can be nothing else (it names the job's folder in
/// `tmp/`). A string on the wire.
pub type JobId = uuid::Uuid;

/// A time range of a single video to download (`--download-sections`), in seconds from the
/// start. Valid when both are finite and `0 <= start < end`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueRequest {
    pub url: String,
    pub preset_id: String,
    /// `None` = only one video, whatever the link is. `Some(vec![])` = whole playlist.
    pub playlist_items: Option<Vec<u32>>,
    pub output_dir: Option<String>,
    /// Transient secrets: kept in memory for this job only, never persisted.
    pub video_password: Option<String>,
    pub twofactor: Option<String>,
    /// Display metadata from the probe, so the row is meaningful before yt-dlp reports.
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    /// Only this time range of a single video; `None` = the whole video. Not allowed with
    /// `playlist_items`.
    #[serde(default)]
    pub clip: Option<Clip>,
    /// Where what it saves goes, besides the catalog.
    #[serde(default)]
    pub album: Option<AlbumChoice>,
}

/// The album that a download asks for.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlbumChoice {
    /// One that is there, by its `Album::id`.
    Id(i64),
    /// The one with this name. Its first file makes it if there is none.
    Name(String),
}

/// By hand: a name says something of the person, and what is printed can end in a log.
impl std::fmt::Debug for AlbumChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Id(id) => f.debug_tuple("Id").field(id).finish(),
            Self::Name(_) => f.write_str("Name([hidden])"),
        }
    }
}

/// By hand so that printing a request never shows its secrets. Naming every field makes a new
/// one a compile error here until someone decides whether it can be shown.
impl std::fmt::Debug for EnqueueRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            url,
            preset_id,
            playlist_items,
            output_dir,
            video_password,
            twofactor,
            title,
            thumbnail,
            clip,
            album,
        } = self;
        let hidden = |s: &Option<String>| s.as_ref().map(|_| "[hidden]");
        f.debug_struct("EnqueueRequest")
            .field("url", url)
            .field("preset_id", preset_id)
            .field("playlist_items", playlist_items)
            .field("output_dir", output_dir)
            .field("video_password", &hidden(video_password))
            .field("twofactor", &hidden(twofactor))
            .field("title", title)
            .field("thumbnail", thumbnail)
            .field("clip", clip)
            .field("album", album)
            .finish()
    }
}

/// Payload of `EVT_QUEUE_SCHEDULE`: when the queue starts (RFC 3339, UTC), or `None` when it
/// runs freely. Not persisted: a restart clears it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueSchedule {
    pub start_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobStage {
    Queued,
    Downloading,
    Merging,
    Postprocessing,
    /// Stopped by the user, to go on later: its partial files and its secrets are kept.
    Paused,
    Done,
    Error,
    Canceled,
}

impl JobStage {
    pub fn is_terminal(self) -> bool {
        matches!(self, JobStage::Done | JobStage::Error | JobStage::Canceled)
    }

    /// Holding a slot: yt-dlp is at work.
    pub fn is_running(self) -> bool {
        matches!(
            self,
            JobStage::Downloading | JobStage::Merging | JobStage::Postprocessing
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    BotCheck,
    RateLimited,
    AgeRestricted,
    LoginRequired,
    Private,
    Unavailable,
    Geoblocked,
    FfmpegMissing,
    JsRuntimeMissing,
    UnsupportedUrl,
    Network,
    CookiesLocked,
    CookiesDecrypt,
    DiskFull,
    PermissionDenied,
    BinaryMissing,
    /// The site has no captions that can be used for this file.
    NoCaptions,
    /// The file (or its catalog entry) changed or is gone since the work on it began.
    FileChanged,
    /// The folder of the file does not accept new files.
    FolderNotWritable,
    /// What it makes would take the place of a file of the catalog: `conflicts` of the run says which.
    InCatalog,
    /// It is neither a sound nor a video.
    NotMedia,
    /// By its name it is one of them, but it cannot be read.
    FileDamaged,
    /// The file is only in the cloud: reading it would download it.
    FileInCloud,
    /// It came after as many files as can be added at once.
    TooManyFiles,
    /// The disk of the file, or that of one before it, does not answer.
    DiskUnreachable,
    /// There is nothing to read in the name of an album.
    AlbumNameInvalid,
    /// Another album has that name.
    AlbumNameTaken,
    /// The album was deleted.
    AlbumGone,
    /// There are as many albums as there can be.
    TooManyAlbums,
    /// The file has no captions that can be used and the transcriber is not installed.
    TranscriberMissing,
    /// The transcriber does not know the language that is spoken.
    LanguageUnsupported,
    /// Nobody speaks in the file.
    NoSpeech,
    /// A transcript failed for a reason without a code of its own.
    TranscribeFailed,
    /// The translator or a language of it is not installed: `TranscriptJob::missing` says what.
    TranslatorMissing,
    /// A translation failed. The original is saved.
    TranslateFailed,
    /// The text is in the language it was going to be translated to. It is saved.
    SameLanguage,
    /// The video with its captions in the picture could not be made, for a reason without a code of
    /// its own. The text is saved.
    VideoFailed,
    /// The separator or the model of the quality asked for is not installed:
    /// `SeparationJob::missing` says how much it takes.
    SeparatorMissing,
    /// A separation failed for a reason without a code of its own.
    SeparateFailed,
    /// The file has no sound.
    NoAudio,
    /// The program that prepares and plays the songs of Karaoke is not installed.
    KaraokeMissing,
    /// A song could not be prepared or played, or the drawings that come with Karaoke could not be
    /// taken out, for a reason without a code of its own.
    KaraokeFailed,
    /// There are no words to sing.
    NoLyrics,
    /// Nobody sings in the original, and nothing else says when each line is sung.
    NoVoice,
    /// More text than the lyrics of a song have.
    LyricsTooLong,
    /// The file lasts longer than a song of Karaoke can.
    SongTooLong,
    /// What was prepared of a song is gone or damaged: it has to be prepared again.
    SongDamaged,
    /// There is no microphone, it could not be opened, or it was unplugged.
    MicrophoneFailed,
    /// The system does not let ymd use the microphone.
    MicrophoneBlocked,
    /// There is nowhere to play the tones that measure the delay.
    SpeakersFailed,
    /// The microphone did not hear those tones, as happens with headphones.
    DelayUnheard,
    /// There is no way to the gallery of characters and stages, or it did not answer.
    GalleryUnreachable,
    /// What the gallery sent is not signed by it, is older than what was seen or makes no sense.
    GalleryUntrusted,
    /// Something of a character failed for a reason without a code of its own.
    CharacterFailed,
    /// Something of a stage failed for a reason without a code of its own.
    VenueFailed,
    /// It is not the invitation to a room, or it goes to a place where there cannot be one.
    RoomInvitation,
    /// The room is over, or its invitation is no longer good.
    RoomNotFound,
    /// The server of the room does not answer.
    RoomUnreachable,
    /// The server gave all that is free in a day. `detail` is when it starts again (RFC 3339).
    RoomLimit,
    /// There is no server to open rooms in.
    RoomServerMissing,
    /// The copy of the song that there is here is another version than that of the host.
    RoomOtherVersion,
    /// Telegram does not accept the key of the bot, or it is no longer in the keychain.
    TelegramKey,
    /// Another program gets the messages of the bot.
    TelegramBusy,
    /// The bot may not write to the account: it was blocked, or its chat deleted.
    TelegramBlocked,
    /// Telegram does not take files this large from a bot.
    TelegramTooLarge,
    /// Telegram does not accept the `api_id` and the `api_hash`, or they are no longer in the
    /// keychain.
    TelegramApi,
    /// There is no way to Telegram, or it did not answer.
    TelegramUnreachable,
    /// Something of Telegram failed for a reason without a code of its own.
    TelegramFailed,
    /// The person did not give the permission of Cloudflare: they said no, closed the page or let the
    /// time pass.
    CloudflareDenied,
    /// The permission does not do: it is not enough, it is for another account or it is not good any
    /// more.
    CloudflarePermission,
    /// There is no way to Cloudflare from here.
    CloudflareUnreachable,
    /// The address of the Cloudflare account was not confirmed yet.
    CloudflareEmail,
    /// The account has something else with the name of the server.
    CloudflareNameTaken,
    /// Something of Cloudflare failed for a reason without a code of its own.
    CloudflareFailed,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobError {
    pub code: ErrorCode,
    /// Last meaningful yt-dlp stderr line (English, raw) for the details view.
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: JobId,
    /// Monotonic accession number shown in the UI.
    pub seq: u64,
    pub url: String,
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub preset_id: String,
    pub kind: MediaKind,
    pub stage: JobStage,
    /// 0.0 – 1.0 for the current item.
    pub progress: f64,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    /// bytes/s
    pub speed: Option<f64>,
    /// seconds
    pub eta: Option<u64>,
    pub output_dir: String,
    pub filepath: Option<String>,
    pub error: Option<JobError>,
    pub playlist_index: Option<u32>,
    pub playlist_count: Option<u32>,
    /// RFC3339
    pub created_at: String,
    pub finished_at: Option<String>,
    /// The time range being downloaded (display only); `None` = the whole video.
    #[serde(default)]
    pub clip: Option<Clip>,
    /// At least one of its files is on disk, but the catalog could not store it.
    #[serde(default)]
    pub not_filed: bool,
    /// There was no room for the album it was to make: what it saves is only in the catalog.
    #[serde(default)]
    pub no_album: bool,
}

/// A download that was queued or running when ymd closed (table `pending_jobs`). It keeps the
/// job id so the resumed job reuses `tmp/<id>`, where yt-dlp left its `.part` files. Transient
/// secrets are never stored: `needs_secret` only says the job had a video password or a 2FA
/// code, so it cannot be resumed without the person typing it again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingJob {
    pub id: JobId,
    pub seq: u64,
    pub url: String,
    pub preset_id: String,
    pub playlist_items: Option<Vec<u32>>,
    pub output_dir: String,
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub kind: MediaKind,
    /// RFC3339
    pub created_at: String,
    pub needs_secret: bool,
    /// The time range of the download, kept so a resumed job cuts the same section.
    #[serde(default)]
    pub clip: Option<Clip>,
    /// Its album: the name only until the first file is noted, and then which one it is.
    #[serde(default)]
    pub album: Option<AlbumChoice>,
}

/// What the UI may ask the system to open. Never a path: the backend looks it up, so the web
/// view has no way to open (or run) a file of its choice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OpenTarget {
    /// The file of a finished download in the list.
    Job { id: JobId },
    /// The file of a download in the history.
    History { id: i64 },
    /// The text of a download in the history.
    Transcript { id: i64 },
    /// The video of a download in the history with its captions in the picture, or the folder it
    /// is in. `language` is that of the captions ("es"), if it is known.
    CaptionedVideo {
        id: i64,
        language: Option<String>,
        folder: bool,
    },
    /// What was separated from a download in the history, or the folder it is in.
    Separation {
        id: i64,
        output: SeparationOutput,
        folder: bool,
    },
    /// The folder with the managed tools.
    BinDir,
    /// ymd's own data folder: history, logs, encrypted cookies.
    DataDir,
}

// ───────────────────────────── History ─────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub id: i64,
    /// Accession number the job had (`Job::seq`); `None` for rows recorded before v2.
    pub seq: Option<u64>,
    /// Preset id, so builtin presets can be shown translated; `None` before v2.
    pub preset_id: Option<String>,
    /// Page it was downloaded from; `None` for a file of the person, that no site has.
    pub url: Option<String>,
    pub title: String,
    pub filepath: String,
    pub kind: MediaKind,
    pub preset_name: String,
    pub size: Option<u64>,
    pub thumbnail: Option<String>,
    pub extractor: Option<String>,
    /// RFC3339
    pub completed_at: String,
    /// File still exists on disk.
    pub exists: bool,
    /// It has a transcript, and the text file is still there.
    pub transcript: bool,
    /// The albums it is in, by their `Album::id`.
    pub albums: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryQuery {
    pub search: Option<String>,
    pub kind: Option<MediaKind>,
    /// Only what is in this album. One that was deleted has nothing.
    #[serde(default)]
    pub album: Option<i64>,
    pub limit: u32,
    pub offset: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    pub items: Vec<HistoryItem>,
    pub total: u64,
}

/// Some entries of the catalog with a name. It is only a note: their files stay where they are, and
/// one can be in several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: i64,
    pub name: String,
    pub count: u64,
    /// The thumbnail of the newest of its entries that has one.
    pub cover: Option<String>,
}

/// Which albums some entries go in, and which ones they leave. All of it is done, or nothing.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumItemsChange {
    /// `HistoryItem::id`. One that is no longer there is left out.
    pub item_ids: Vec<i64>,
    pub add: Vec<i64>,
    pub remove: Vec<i64>,
}

/// The albums that an entry is in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemAlbums {
    /// `HistoryItem::id`.
    pub id: i64,
    pub albums: Vec<i64>,
}

/// What became of the files that the person chose to add to the catalog.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilesAdded {
    pub items: Vec<HistoryItem>,
    /// Those that were there. They stay as they were.
    pub already: Vec<HistoryItem>,
    pub refused: Vec<RefusedFile>,
    /// The album that the first two are in now. `None` if none was asked for, or if it was deleted
    /// meanwhile.
    pub album: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefusedFile {
    /// Without its folder.
    pub name: String,
    pub error: JobError,
}

/// A video as yt-dlp names it: its id is only unique within its site.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaRef {
    pub site: Option<String>,
    pub id: String,
}

/// A download that already holds one of the videos asked for; its file is on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnedItem {
    /// `MediaRef::id` it answers.
    pub video_id: String,
    pub item: HistoryItem,
}

// ───────────────────────────── Transcripts ─────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscribeRequest {
    /// `HistoryItem::id`.
    pub item_id: i64,
    /// Spoken language ("es"); `None` = whatever the site says.
    pub language: Option<String>,
    /// Whether the captions of the site are good enough, if it has them.
    pub use_captions: bool,
    /// Language to translate it to ("es"). A file that has its text already is only translated.
    #[serde(default)]
    pub translate_to: Option<String>,
    /// Whether to make also a video with the captions in the picture: the translation, if there is
    /// one. A file that has its text already gets it from that text. A song never has it.
    #[serde(default)]
    pub video: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptStage {
    /// Waiting for the one before it.
    Queued,
    /// Asking the site for its captions.
    Captions,
    /// Taking the audio out of the file.
    Audio,
    /// Speech to text on this computer.
    Transcribing,
    /// Into another language, also on this computer.
    Translating,
    Saving,
    /// Putting the captions in the picture of a new video. The text is saved.
    Burning,
    /// There are files with those names: `transcript_resolve` decides.
    Conflict,
    Done,
    Error,
    Canceled,
}

/// Where the text came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptSource {
    /// Captions a person wrote.
    Captions,
    /// The site's own speech recognition.
    AutoCaptions,
    /// The transcriber, on this computer.
    Local,
}

/// What has to be downloaded to translate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingModels {
    /// Models such as `en-es`. Empty while the language of the text is not known: only the
    /// translator can tell it.
    pub pairs: Vec<String>,
    /// Bytes, with the translator itself if it is not there.
    pub size: u64,
}

/// One request to transcribe a file of the catalog.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptJob {
    /// New on every attempt, so a late event of the previous one is told apart.
    pub run_id: JobId,
    pub item_id: i64,
    pub title: String,
    pub stage: TranscriptStage,
    /// From 0 to 1, in `Transcribing`, `Translating` and `Burning`.
    pub progress: Option<f64>,
    /// Known before there is any text: a failed run says with it where it was.
    pub source: Option<TranscriptSource>,
    /// Why it isn't using the captions of the site, when it was asked to.
    pub skipped: Option<ErrorCode>,
    pub language: Option<String>,
    pub translate_to: Option<String>,
    /// It makes also a video with the captions in the picture.
    pub video: bool,
    /// The text is saved, and that video is all that is left.
    pub only_video: bool,
    /// With `TranslatorMissing`: `translator_install` gets it.
    pub missing: Option<MissingModels>,
    /// Names (never paths) of the files in the way, in `Conflict` or with `InCatalog`.
    pub conflicts: Vec<String>,
    pub error: Option<JobError>,
}

// ───────────────────────────── Separations ─────────────────────────────

/// What can be saved of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeparationOutput {
    /// The music, without the voice.
    Instrumental,
    /// The voice, without the music.
    Vocals,
    /// The same video, without the voice.
    Karaoke,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeparationQuality {
    Fast,
    /// Cleaner. It needs a graphics card and a model of its own.
    Best,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeparateRequest {
    /// `HistoryItem::id`.
    pub item_id: i64,
    pub outputs: Vec<SeparationOutput>,
    pub quality: SeparationQuality,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeparationStage {
    /// Waiting for the one before it, which can be a transcript.
    Queued,
    /// Taking the audio out of the file.
    Audio,
    Separating,
    Saving,
    /// There are files with those names: `separation_resolve` decides.
    Conflict,
    Done,
    Error,
    Canceled,
}

/// One request to separate a file of the catalog.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeparationJob {
    /// New on every attempt, so a late event of the previous one is told apart.
    pub run_id: JobId,
    pub item_id: i64,
    pub title: String,
    pub outputs: Vec<SeparationOutput>,
    pub quality: SeparationQuality,
    pub stage: SeparationStage,
    /// From 0 to 1, in `Separating`.
    pub progress: Option<f64>,
    /// Seconds left of `Separating`, once there is a way to tell.
    pub eta: Option<u64>,
    /// With `SeparatorMissing`, bytes to download: `separator_install` gets it.
    pub missing: Option<u64>,
    /// Names (never paths) of the files in the way, in `Conflict` or with `InCatalog`.
    pub conflicts: Vec<String>,
    pub error: Option<JobError>,
}

/// Whether `SeparationQuality::Best` can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BestQuality {
    Ready,
    /// Its model has to be downloaded.
    Missing,
    /// This computer has no graphics card it can use, and without one it takes half an hour.
    Unsupported,
}

/// What there is to choose from before separating a file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeparationOptions {
    /// What the file has already, next to it.
    pub made: Vec<SeparationOutput>,
    pub best: BestQuality,
    /// Bytes of its model.
    pub best_size: u64,
}

// ───────────────────────────── Karaoke ─────────────────────────────

/// Where the lyrics of a song came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricsSource {
    /// Captions a person wrote.
    Written,
    /// Somebody chose them in LRCLIB.
    Found,
    Pasted,
    /// What a program heard: the site's own recognition or the transcriber.
    Draft,
    /// Those of the host of an online room, who had the song first.
    Room,
}

/// What of the lyrics can be marked while they are sung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricsMarks {
    Words,
    /// The times of the words are not good enough: only those of the lines.
    Lines,
}

/// How many semitones lower or higher than the original a song sounds. It has no other value than
/// those that a song can have.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "i64", into = "i64")]
pub struct SongKey(i8);

/// It is lower or higher than a song can go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a song goes from -{max} to {max} semitones, not {0}", max = SongKey::MOST)]
pub struct KeyOutOfRange(i64);

impl SongKey {
    /// As it was recorded.
    pub const ORIGINAL: Self = Self(0);
    /// The furthest from the original, to each side.
    pub const MOST: i8 = 6;

    pub fn semitones(self) -> i8 {
        self.0
    }
}

impl TryFrom<i64> for SongKey {
    type Error = KeyOutOfRange;

    fn try_from(semitones: i64) -> Result<Self, Self::Error> {
        i8::try_from(semitones)
            .ok()
            .filter(|key| (-Self::MOST..=Self::MOST).contains(key))
            .map(Self)
            .ok_or(KeyOutOfRange(semitones))
    }
}

impl From<SongKey> for i64 {
    fn from(key: SongKey) -> Self {
        key.0.into()
    }
}

/// A song that can be sung.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KaraokeSong {
    /// `HistoryItem::id`.
    pub item_id: i64,
    pub title: String,
    pub thumbnail: Option<String>,
    /// How long it is.
    pub ms: u64,
    pub source: LyricsSource,
    pub marks: LyricsMarks,
    /// Somebody has looked at its lyrics.
    pub reviewed: bool,
    /// Its file is not on disk. It can be sung, but not prepared again.
    pub missing: bool,
    /// The best mark of each difficulty that has one, from the easiest.
    pub best: Vec<SongMark>,
    /// The original has somebody singing. One that is already a karaoke does not, so there is
    /// nothing to compare who sings with, and it has no points.
    pub has_voice: bool,
    /// The one it sounds in when it is sung here. In an online room it always is the original.
    pub key: SongKey,
    /// The albums it is in, by their `Album::id`.
    pub albums: Vec<i64>,
}

/// How far from the melody a note can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SingDifficulty {
    Easy,
    Normal,
    Hard,
}

/// The most points that somebody had in a song. It is of its lyrics and its notes: with others, it
/// starts again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SongMark {
    pub difficulty: SingDifficulty,
    /// Up to 10 000.
    pub points: u32,
    /// Who did it.
    pub name: String,
}

/// What there is to choose from before preparing a song.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KaraokeOptions {
    /// Whether there is a site to ask: there is none for a section, nor for a file without a link.
    pub site: bool,
    /// Language ("es") of the captions a person wrote, if the site has them.
    pub written: Option<String>,
    /// Whether there is something to make a draft with.
    pub draft: bool,
    /// It is in Karaoke already.
    pub prepared: bool,
}

/// Lyrics of LRCLIB that can be those of a song. No `Debug`, like [`KaraokeLyricsFrom`].
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KaraokeFound {
    /// The one it has in LRCLIB.
    pub id: u64,
    pub title: String,
    pub artist: String,
    /// How long the song they were written for is, and how much longer than the one of the catalog.
    pub ms: u64,
    pub longer: i64,
    /// It has the name that was looked for, and lasts the same.
    pub likely: bool,
    /// How they begin.
    pub preview: Vec<String>,
}

/// It has no `Debug`, so that no log can have what somebody pasted.
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KaraokeLyricsFrom {
    Written,
    /// [`KaraokeFound::id`].
    Found {
        id: u64,
    },
    Pasted {
        text: String,
    },
    Draft,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KaraokePrepRequest {
    /// `HistoryItem::id`.
    pub item_id: i64,
    pub lyrics: KaraokeLyricsFrom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KaraokeStage {
    /// Waiting for the one before it, which can be a separation or a transcript.
    Queued,
    /// Asking the site for its captions.
    Lyrics,
    /// Taking the audio out of the file.
    Audio,
    /// The voice and the music apart.
    Separating,
    /// The notes and the beat, and the two tracks compressed.
    Melody,
    /// Finding when each word is sung.
    Timing,
    Done,
    Error,
    Canceled,
}

/// One request to prepare a song.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KaraokePrep {
    /// New on every attempt, so a late event of the previous one is told apart.
    pub run_id: JobId,
    pub item_id: i64,
    pub title: String,
    pub stage: KaraokeStage,
    /// From 0 to 1, in `Separating`, `Melody` and `Timing`.
    pub progress: Option<f64>,
    /// Seconds left of the stage, once there is a way to tell.
    pub eta: Option<u64>,
    /// With `KaraokeMissing`, `SeparatorMissing` or `TranscriberMissing`, bytes to download:
    /// `karaoke_install` gets everything that is not there.
    pub missing: Option<u64>,
    pub error: Option<JobError>,
}

/// Times of the song, in milliseconds, as everywhere in Karaoke.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricWord {
    pub text: String,
    pub start: u64,
    pub end: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub start: u64,
    pub end: u64,
    pub words: Vec<LyricWord>,
    /// Whether its times are known. If not they are a guess, and somebody has to look at them.
    pub sure: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KaraokeLyrics {
    pub item_id: i64,
    pub source: LyricsSource,
    pub marks: LyricsMarks,
    pub reviewed: bool,
    pub lines: Vec<LyricLine>,
}

/// A line as somebody leaves it. No `Debug`, like [`KaraokeLyricsFrom`].
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLineEdit {
    pub text: String,
    /// `None` for ymd to find it.
    pub start: Option<u64>,
}

/// A note of the melody, to be drawn. It is not what the points are counted with.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KaraokeNote {
    pub start: u64,
    pub end: u64,
    /// In semitones: 69 is the A of 440 Hz. `None` if it only asks for a voice, as in rap.
    pub pitch: Option<f64>,
}

/// What the music of a song does, for the stage to move with it. It changes no points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KaraokePulse {
    /// When each beat is, in milliseconds and in order. `None` if the song has no clear one.
    pub beats: Option<Vec<u64>>,
    /// How loud the music is, from 0 to 1, ten times a second.
    pub loudness: Vec<f64>,
}

/// A drawing of a character. `R` is the side of the microphone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CharacterPiece {
    Head,
    Torso,
    ArmL,
    ForeL,
    ArmR,
    ForeR,
    LegL,
    LegR,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterPoint {
    pub x: f64,
    pub y: f64,
}

/// Where a piece is in the sheet, in its pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterCut {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// What a pixel of the sheet measures in the character.
    pub scale: f64,
    /// Where it joins the body, from the corner of the piece.
    pub pivot: CharacterPoint,
    /// Seen in a mirror: the same drawing can be on both sides.
    #[serde(default)]
    pub flip: bool,
}

/// One for each [`CharacterPiece`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterCuts {
    pub head: CharacterCut,
    pub torso: CharacterCut,
    pub arm_l: CharacterCut,
    pub fore_l: CharacterCut,
    pub arm_r: CharacterCut,
    pub fore_r: CharacterCut,
    pub leg_l: CharacterCut,
    pub leg_r: CharacterCut,
}

/// From the hip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterJoints {
    pub neck: CharacterPoint,
    pub shoulder_l: CharacterPoint,
    pub shoulder_r: CharacterPoint,
    pub hip_l: CharacterPoint,
    pub hip_r: CharacterPoint,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterEye {
    pub w: f64,
    pub h: f64,
}

/// ymd draws the eyes and the mouth, from the neck.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterFace {
    pub scale: f64,
    pub eyes: [CharacterPoint; 2],
    pub mouth: CharacterPoint,
    pub eye: CharacterEye,
    /// Colors, as `#2a1840`.
    pub ink: String,
    pub white: String,
    pub iris: String,
    pub brow: String,
    pub lips: String,
    pub tongue: String,
}

/// What a character is like: the `Character` of `src/screens/karaoke/stage/characters.ts`. What
/// measures something is in units of its own: it is `tall` of them. What each number can be is in
/// `karaoke::characters::data`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterData {
    pub name: String,
    pub tall: f64,
    pub pieces: CharacterCuts,
    pub joints: CharacterJoints,
    /// From the shoulder to the elbow, and from the hip to the floor.
    pub arm: f64,
    pub leg: f64,
    /// The microphone, from the elbow.
    pub mic: CharacterPoint,
    pub face: CharacterFace,
}

/// Who can sing on the stage and does not come with ymd.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KaraokeCharacter {
    /// As in the gallery, such as `xolo-1`. The one that is being tried is `mine`.
    pub id: String,
    /// That of the gallery. Of the one that is being tried, how many times it was read: its sheet is
    /// another one each time.
    pub version: u32,
    pub author: String,
    pub license: String,
    /// The gallery no longer offers it. Whoever has it keeps it.
    pub withdrawn: bool,
    pub data: CharacterData,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GalleryState {
    New,
    /// It is in this computer.
    Here,
    /// An older version of it is in this computer.
    Newer,
}

/// One of those that the gallery offers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryCharacter {
    pub character: KaraokeCharacter,
    /// Its sheet, small, as a `data:image/png` address. Its pieces are in the same places, for the
    /// size it has.
    pub small: String,
    /// What there is to download.
    pub bytes: u64,
    pub state: GalleryState,
}

/// What is wrong in the folder of who draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CharacterFault {
    /// `sheet.png` or `character.json` is not there, or cannot be read.
    Missing,
    /// It is not a PNG of those that can be used.
    Format,
    /// The sheet does not measure what it should, or weighs too much.
    Size,
    /// There is nothing painted in a piece that has to be there.
    Empty,
    /// What is painted touches the edge of its cell.
    Edge,
    /// Something is painted outside the cells.
    Outside,
    /// `character.json` is not understood, or has something that is not known.
    Data,
    /// There is no name or author, it is too long or it has something that nobody sees.
    Text,
    /// A point is outside its cell, or leaves an arm or a leg that cannot be.
    Point,
}

/// How trying the folder of who draws went: a character, or what is wrong with it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterTrial {
    pub folder: String,
    pub character: Option<KaraokeCharacter>,
    pub fault: Option<CharacterFault>,
    /// When it is of only one.
    pub piece: Option<CharacterPiece>,
}

/// A drawing that comes with Karaoke, inside its program. A stage has three: what is behind, the
/// curtain, and its other pieces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IncludedArt {
    TheaterSky,
    TheaterDrape,
    TheaterProps,
    PatioSky,
    PatioDrape,
    PatioProps,
    TerraceSky,
    TerraceDrape,
    TerraceProps,
    Kiri,
    Amate,
}

/// A drawing of the place where a song is sung. Whoever draws calls it a stage, and the window names
/// it `venue`: its `stage` and its `scene` are already something else. What is on the left is seen on
/// the right too, in a mirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VenuePiece {
    Sky,
    /// Half of it, up to the middle.
    Curtain,
    Side,
    /// What hangs at the top. It repeats, as the floor does.
    Valance,
    Floor,
    /// What goes up when the stage blooms.
    Bloom,
    Branch,
    LampA,
    LampB,
    /// What falls when it blooms.
    PetalA,
    PetalB,
}

/// Where a piece is in the sheet, in its pixels. All of them are even, so in the small sheet
/// everything is at exactly half.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VenueBox {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

/// What a stage is like. What each number can be is in `karaoke::venues::data`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VenueData {
    pub name: String,
    /// All of them, always.
    pub pieces: BTreeMap<VenuePiece, VenueBox>,
}

/// Where a song can be sung that does not come with ymd.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KaraokeVenue {
    /// As in the gallery, such as `arrecife-31`. The one that is being tried is `mine`.
    pub id: String,
    /// That of the gallery. Of the one that is being tried, how many times it was read: its sheet is
    /// another one each time.
    pub version: u32,
    pub author: String,
    pub license: String,
    /// The gallery no longer offers it. Whoever has it keeps it.
    pub withdrawn: bool,
    pub data: VenueData,
}

/// One of those that the gallery offers. Its small sheet is asked for apart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryVenue {
    pub venue: KaraokeVenue,
    /// What there is to download.
    pub bytes: u64,
    pub state: GalleryState,
}

/// What is wrong in the folder of who draws a stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VenueFault {
    /// `sheet.png` or `stage.json` is not there, or cannot be read.
    Missing,
    /// It is not a PNG of those that can be used.
    Format,
    /// The sheet does not measure what it should, or weighs too much.
    Size,
    /// There is nothing painted in a piece.
    Empty,
    /// What is painted touches an edge of its cell where it would be cut.
    Edge,
    /// Something is painted outside the cells.
    Outside,
    /// `stage.json` is not understood, or has something that is not known.
    Data,
    /// There is no name or author, it is too long or it has something that nobody sees.
    Text,
    /// What is painted does not get to an edge where it has to, or the sky or the curtain let
    /// something be seen through them.
    Gap,
}

/// How trying the folder of who draws went: a stage, or what is wrong with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VenueTrial {
    pub folder: String,
    pub venue: Option<KaraokeVenue>,
    pub fault: Option<VenueFault>,
    /// When it is of only one.
    pub piece: Option<VenuePiece>,
}

/// A microphone, or somewhere to sound. Its name can have that of a person: no log gets it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundDevice {
    pub id: String,
    pub name: String,
    /// The one that the system uses.
    pub default: bool,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundDevices {
    pub microphones: Vec<SoundDevice>,
    pub outputs: Vec<SoundDevice>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundCheckKind {
    /// How loud somebody is heard, until it is told to stop.
    Level,
    /// How late a voice comes: it plays some tones and looks for them in the microphone.
    Delay,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundCheckRequest {
    pub kind: SoundCheckKind,
    /// [`SoundDevice::id`]. `None` for the one that the system uses.
    pub microphone: Option<String>,
    /// Whether the noise that never stops is taken out of what it hears. A delay is always measured
    /// with the sound as it comes.
    pub clean: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundCheckPhase {
    Opening,
    /// The microphone is open.
    Running,
    Ended,
    Error,
}

/// A microphone that is being tried before singing. It takes the same orders as a song.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundCheck {
    pub run_id: JobId,
    pub kind: SoundCheckKind,
    pub phase: SoundCheckPhase,
    /// How loud it is now, from 0 to 1.
    pub level: f64,
    /// Whether somebody was heard loud enough, or for long enough, to have points.
    pub heard: bool,
    /// How much of the measurement is done, from 0 to 1.
    pub progress: f64,
    /// What was measured, in milliseconds, once it is over.
    pub delay: Option<i32>,
    pub error: Option<JobError>,
}

/// Who sings, for the points.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingTurn {
    /// For the mark of the song.
    pub name: String,
    pub difficulty: SingDifficulty,
    /// [`SoundDevice::id`]. `None` for the one that the system uses.
    pub microphone: Option<String>,
    /// How much later than the program believes a voice comes, in milliseconds.
    pub delay: i32,
    /// [`SoundCheckRequest::clean`]. A song that goes on after a long pause keeps what it began with.
    pub clean: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingRequest {
    /// `HistoryItem::id`.
    pub item_id: i64,
    /// From 0 to 1.
    pub music: f64,
    pub voice: f64,
    /// `None` to sing without a microphone, and without points.
    pub turn: Option<SingTurn>,
    /// The run of this song that was closed after a long pause, to go on from its place and with its
    /// points. If it can't be, it starts again.
    pub after: Option<JobId>,
}

/// How a line went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SingVerdict {
    Perfect,
    Good,
    Almost,
    Missed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineVerdict {
    /// Its place in `KaraokeLyrics::lines`.
    pub line: u32,
    pub verdict: SingVerdict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingScore {
    /// Up to 10 000.
    pub points: u32,
    /// How much of what there is to sing in the whole song was sung well, from 0 to 100.
    pub hits: u32,
    /// The last line that is over. Each one is told, one by one.
    pub last: Option<LineVerdict>,
    /// The line that went best, if one went well.
    pub best: Option<u32>,
    /// The song is over, and nobody had so many points in this difficulty.
    pub record: bool,
}

/// A moment of who sings, some thirty times a second. It is all that is known of a voice.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingVoice {
    pub run_id: JobId,
    /// The place of the song that was being heard.
    pub ms: u64,
    /// In semitones, as in [`KaraokeNote`]. `None` if there is no clear note.
    pub note: Option<f64>,
    /// From 0 to 1.
    pub level: f64,
    /// Whether it is loud enough to be the voice of who sings: only then it counts.
    pub heard: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SingPhase {
    /// It is being opened. With `remote`, until something of who sings is heard here: they can take
    /// some seconds to begin.
    Loading,
    Paused,
    Playing,
    /// The song is over, or it was closed.
    Ended,
    Error,
}

/// Why a song is in pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SingPause {
    Asked,
    /// Where it sounds was unplugged, or could not be opened.
    Output,
    /// The same with the microphone.
    Microphone,
    /// The system does not let ymd use the microphone.
    Permission,
    /// Nobody said that the song was still in view.
    Silence,
    /// The voice of who sings, somewhere else, no longer arrives. It did before.
    Waiting,
}

/// How the song that is being sung goes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingState {
    pub run_id: JobId,
    pub item_id: i64,
    pub phase: SingPhase,
    /// The place of the song.
    pub ms: u64,
    /// When that was heard, in milliseconds since 1970: the window goes on from there by itself.
    pub at: i64,
    pub why: Option<SingPause>,
    /// Whether the microphone is open.
    pub microphone: bool,
    /// `None` when it is sung without points.
    pub score: Option<SingScore>,
    /// Somebody else sings it in an online room, and here it is heard: it only takes `Volume`,
    /// `Alive` and `Stop`.
    pub remote: bool,
    pub error: Option<JobError>,
}

/// What can be asked of the song that is being sung, or of a microphone that is being tried: that
/// one only knows `Alive` and `Stop`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum SingOrder {
    Play {
        /// Without it there are no more points, and those that there were are of no use.
        microphone: bool,
    },
    Pause,
    /// The points start again.
    Seek {
        ms: u64,
    },
    /// [`SingTurn::delay`], for the voice that comes from now on.
    Delay {
        ms: i32,
    },
    /// Both from 0 to 1.
    Volume {
        music: f64,
        voice: f64,
    },
    /// The song is still in view. Only the window knows, so only it says so.
    Alive,
    Stop,
}

// ───────────────────────────── Rooms ─────────────────────────────

/// A character of ymd or of its gallery, by its name there. The drawing never goes through a room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomCharacter {
    pub id: String,
    pub version: u32,
}

/// Who opens a room or comes into one. No `Debug`, as everything here that has a name.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomMe {
    pub name: String,
    pub character: Option<RoomCharacter>,
}

/// Why somebody is no longer in a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomOut {
    /// The host did not let them in.
    Refused,
    /// The host put them out.
    PutOut,
    /// Its time is over, or the host closed it.
    Over,
    /// There is no place for more people.
    Full,
    /// The server saw something that no ymd does.
    Rude,
    /// They came in again from another computer.
    Replaced,
    /// The connection was lost, and did not come back in time.
    Lost,
    /// The server gave all that is free in a day.
    Limit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RoomPhase {
    Connecting,
    /// Until the host lets them in.
    Waiting,
    In,
    /// Without a connection. ymd tries to come back by itself.
    Lost,
    Out {
        why: RoomOut,
        /// With `Limit`, when it starts again: milliseconds since 1970.
        until: Option<i64>,
    },
}

/// How the copy that somebody has of the song of the room is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RoomCopy {
    /// They do not have it, or it is not prepared.
    Missing,
    Preparing {
        /// From 0 to 1, of what it is doing now.
        progress: Option<f64>,
    },
    /// Looking at whether it is the same recording as that of the host.
    Checking,
    /// It is another version.
    Other,
    Ready,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomPerson {
    /// The host is always 0. From 256 on, the server lost the room, and they are waited for because they
    /// still have to sing.
    pub id: u16,
    pub name: String,
    pub character: Option<RoomCharacter>,
    /// They lost the connection, and their place waits for them until then: milliseconds since 1970.
    pub away_until: Option<i64>,
    /// They only want to listen: they are in no plan of who sings.
    pub listens: bool,
    /// Nobody hears them when they sing, because they want it so: only their points come.
    pub muted: bool,
    pub copy: RoomCopy,
}

/// Somebody at the door.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomKnock {
    /// For `room_admit` and `room_refuse`. Inside they will have another number.
    pub call: u32,
    pub name: String,
    pub character: Option<RoomCharacter>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomSong {
    /// `HistoryItem::id` of the copy of this computer, once it is in the catalog.
    pub item_id: Option<i64>,
    pub title: String,
    pub ms: u64,
    /// The name of the site that it is of.
    pub site: String,
    /// ymd can download it by itself. If not, whoever does not have it has to look for it there.
    pub gettable: bool,
    /// Why `room_get_song` could not.
    pub error: Option<JobError>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomTurnState {
    Next,
    Singing,
    Done,
    /// They passed, the host skipped it or stopped, or they left the room.
    Left,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomTurn {
    pub turn: u32,
    /// [`RoomPerson::id`], or from 256 on if they are no longer in the room: each of those has their own.
    pub who: u16,
    /// They may no longer be there when the table is shown.
    pub name: String,
    pub character: Option<RoomCharacter>,
    pub state: RoomTurnState,
    /// While they sing, it is only of now for whoever cannot hear them: the others have it in the
    /// `SingState` of what they hear. With [`RoomTurnState::Next`], they lost the connection in the middle
    /// and had that: they go on from there.
    pub score: Option<SingScore>,
}

/// An online room, as it is seen from here.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Room {
    pub room_id: JobId,
    pub phase: RoomPhase,
    /// The name of its server.
    pub server: String,
    /// [`RoomPerson::id`]. 0 for the host, and for who is not in yet.
    pub me: u8,
    pub host: bool,
    /// When its time is over, in milliseconds since 1970.
    pub ends_at: i64,
    /// Only for the host. It is another one when somebody is put out.
    pub invitation: Option<String>,
    pub people: Vec<RoomPerson>,
    pub knocks: Vec<RoomKnock>,
    pub song: Option<RoomSong>,
    pub difficulty: SingDifficulty,
    /// Who sings and in which order. While it is played, the first one that is not over is the one
    /// who sings.
    pub turns: Vec<RoomTurn>,
    /// From `room_start` until every turn is over, or the host stops it.
    pub playing: bool,
    /// Nobody hears who sings here: only their points go out.
    pub muted: bool,
    /// While somebody sings here, nothing comes from the server for some seconds: what they sing may
    /// not get to anybody now. The song goes on, and so does the connection if it can.
    pub unheard: bool,
}

/// By hand, and with nothing of who is there nor of how to come in.
impl std::fmt::Debug for Room {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut room = f.debug_struct("Room");
        room.field("room_id", &self.room_id);
        room.field("phase", &self.phase).finish_non_exhaustive()
    }
}

/// What the song of a room is sung with, which is the same for everybody. Its places are those of the
/// copy of this computer, if it has one that is the same song. No `Debug`: it has the lyrics.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomSheet {
    pub ms: u64,
    pub marks: LyricsMarks,
    pub lines: Vec<LyricLine>,
    pub notes: Vec<KaraokeNote>,
}

/// How somebody sings their turn in a room. The song, the difficulty and the name are those of the
/// room.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomSingRequest {
    /// From 0 to 1.
    pub music: f64,
    /// That of the original voice.
    pub voice: f64,
    /// [`SoundDevice::id`]. `None` for the one that the system uses.
    pub microphone: Option<String>,
    /// [`SingTurn::delay`].
    pub delay: i32,
    /// [`SingTurn::clean`].
    pub clean: bool,
}

// ───────────────────────────── Telegram ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TelegramStage {
    /// ymd does not connect to Telegram.
    Off,
    /// There is a bot, and nobody pressed its start button yet.
    Unlinked,
    On,
}

/// The Telegram account files are sent to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelegramAccount {
    pub id: i64,
    pub name: String,
    /// Without the `@`. Not everybody has one.
    pub username: Option<String>,
}

/// The data of the person's own Telegram app, with which the bot can send large files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TelegramApi {
    /// Only the bot, which is all it needs for the rest.
    #[default]
    Off,
    On,
    /// Telegram stopped accepting them: until there are others, it is as if there were none.
    Refused,
}

/// What there is of Telegram. Never the key of the bot, nor the data of the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelegramStatus {
    pub stage: TelegramStage,
    /// Username of the bot, without the `@`.
    pub bot: Option<String>,
    pub account: Option<TelegramAccount>,
    /// The address that links an account, while ymd waits for it to be used. It works once.
    pub link: Option<String>,
    /// The key is in the keychain of the system. Without one it goes when ymd closes.
    pub kept: bool,
    /// Why there is no bot any more, or why the wait for the account goes on. With an account, why
    /// it has to be linked again the next time ymd opens.
    pub trouble: Option<ErrorCode>,
    /// Why it takes no requests from the chat now. Without a connection it tries again by itself;
    /// for any other reason, once it is asked to.
    pub chat_trouble: Option<ErrorCode>,
    pub api: TelegramApi,
    /// Bytes of the largest file it takes: far more with `api`.
    pub file_limit: u64,
    /// Bytes of each part of an audio that is larger.
    pub part_size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TelegramSendStage {
    /// Waiting for the one before it.
    Queued,
    /// Looking at the file, or cutting it in parts.
    Preparing,
    Sending,
    /// There is no connection: it tries again by itself.
    Waiting,
    Done,
    Error,
    Canceled,
}

/// A file of the catalog on its way to the linked account.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelegramSend {
    /// New on every attempt, so a late event of the previous one is told apart.
    pub run_id: JobId,
    /// `HistoryItem::id`.
    pub item_id: i64,
    pub title: String,
    pub stage: TelegramSendStage,
    /// From 0 to 1, of everything there is to send.
    pub progress: Option<f64>,
    /// In how many it goes.
    pub parts: u32,
    pub error: Option<JobError>,
}

// ───────────────────────────── Rooms ─────────────────────────────

/// Where the server of the rooms is on its way to the Cloudflare account of the person. To take it
/// away, it goes from `Account` to `GivingBack`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomServerStep {
    /// Waiting for the person to agree in the browser, which ymd opened. `RoomServer::page` opens it
    /// again.
    Browser,
    /// Waiting for the person to create a permission in `RoomServer::page`, which ymd did not open,
    /// and to copy it. `room_server_paste` gives it too.
    Token,
    /// Looking at which accounts the permission is for.
    Account,
    /// Waiting for one of `RoomServer::accounts`: `room_server_make` with it goes on.
    Choice,
    /// The name that every server of the account ends in.
    Address,
    Upload,
    /// It is there, and does not answer yet.
    Starting,
    /// Without it ymd can do nothing else in the account. Whatever happened, this comes before it is
    /// told.
    GivingBack,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RoomServerState {
    None,
    /// It is being put there, or taken away.
    Making {
        step: RoomServerStep,
    },
    Ready {
        /// `ymd-rooms.<account>.workers.dev`
        name: String,
        /// This ymd brings a newer one.
        outdated: bool,
    },
    /// The last try. The server there was, if any, is still there: `room_server_cancel` forgets the
    /// failure and shows it.
    Failed {
        /// The one that did not go well.
        step: RoomServerStep,
        error: JobError,
    },
}

/// An account of Cloudflare the server can go in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomAccount {
    pub id: String,
    pub name: String,
}

/// The server of the rooms of the person. Never its key, nor the permission of Cloudflare.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomServer {
    pub state: RoomServerState,
    /// The permission can be given with a button of Cloudflare. If not, the only way is to create it
    /// there and copy it.
    pub signs_in: bool,
    /// The permission of now, or the one that was left, is one that the person copied.
    pub by_hand: bool,
    /// The ones to choose from, in `Choice`.
    pub accounts: Vec<RoomAccount>,
    /// The one it goes in, once it is known. Also after a failure.
    pub account: Option<RoomAccount>,
    /// The name the server will have, once it is known. Also after a failure.
    pub address: Option<String>,
    /// What there is to open now in Cloudflare: where the permission is given or, with `leftover`,
    /// where it is deleted.
    pub page: Option<String>,
    /// A permission is still good and only the person can delete it. Until they say that they did,
    /// with `room_server_forget_permission`.
    pub leftover: bool,
}

// ───────────────────────────── Auth ─────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserProfile {
    /// Directory / profile id passed to yt-dlp (`Default`, `Profile 1`, Firefox profile path).
    pub id: String,
    /// Human name shown in the browser itself.
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserInfo {
    pub browser: Browser,
    pub profiles: Vec<BrowserProfile>,
    /// False only for Firefox when it is not installed: it is still listed because on Windows it
    /// is the one browser whose cookies yt-dlp can read (Chromium uses app-bound encryption).
    pub installed: bool,
    /// Best-effort: the browser process is currently running (cookie DB likely locked on Windows).
    pub running: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieFileInfo {
    /// RFC3339 of when the copy was written.
    pub created_at: String,
    /// "extension:brave", or "unknown" when the meta file is missing.
    pub origin: String,
    pub cookie_count: u32,
    pub domains: Vec<String>,
    /// Sites with a signed-in session in this jar ("youtube.com"), told from cookie names only.
    #[serde(default)]
    pub signed_in: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieTestResult {
    pub ok: bool,
    pub error: Option<JobError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteCredential {
    /// yt-dlp extractor key, e.g. "vimeo".
    pub extractor: String,
    pub username: String,
}

// ───────────────────────────── Cookie bridge (extension) ─────────────────────────────

/// Where the native-messaging host is registered for one Chromium browser.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeTarget {
    pub browser: Browser,
    /// The browser looks like it is installed on this machine.
    pub installed: bool,
    /// ymd wrote its host registration for this browser (registry key / manifest file).
    pub registered: bool,
}

/// Last sync received from the extension (from the cookie meta with origin `extension:*`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionSync {
    /// RFC3339
    pub at: String,
    /// "brave", "chrome", "edge", ...
    pub browser: String,
    pub cookie_count: u32,
    pub domains: Vec<String>,
    /// Sites with a signed-in session in the synced jar ("youtube.com").
    #[serde(default)]
    pub signed_in: Vec<String>,
    /// Manifest version of the extension that synced ("1.4.1"); `None` when the stored meta
    /// has no valid version.
    #[serde(default)]
    pub extension_version: Option<String>,
    /// The Chrome Web Store build synced (it updates itself, so a newer bundled version asks
    /// nothing of the user).
    #[serde(default)]
    pub from_store: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionStatus {
    pub extension_id: String,
    /// Folder to "Load unpacked" from (bundled resources); `None` in dev builds without it.
    pub extension_dir: Option<String>,
    /// Version of the bundled extension (`manifest.json`), `None` when there is no folder.
    /// Newer than [`ExtensionSync::extension_version`] of the folder build: the user must reload
    /// the extension (the store build updates itself).
    #[serde(default)]
    pub bundled_version: Option<String>,
    /// Path of the host manifest JSON ymd maintains.
    pub host_manifest: Option<String>,
    pub targets: Vec<BridgeTarget>,
    pub last_sync: Option<ExtensionSync>,
    /// The user's default web browser, when it can be told (drives which browser the card targets).
    pub default_browser: Option<Browser>,
    /// Display name of the default browser, also for Chromium forks yt-dlp has no key for
    /// (Arc, Yandex, Opera GX…).
    pub default_browser_name: Option<String>,
    /// The default browser is Chromium-based, so the ymd extension can be installed in it.
    pub default_browser_chromium: bool,
}

// ───────────────────────────── Errors ─────────────────────────────

/// Error returned by every command: a stable code the UI translates, plus raw detail. People copy
/// the detail to report it, so it doesn't say whose computer it is.
#[derive(Debug, Clone, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{code:?}: {detail}")]
pub struct CommandError {
    pub code: ErrorCode,
    pub detail: String,
}

impl CommandError {
    pub fn new(code: ErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: without_home(&detail.into()),
        }
    }
    pub fn unknown(detail: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::Unknown, detail.to_string())
    }
}

impl From<anyhow::Error> for CommandError {
    fn from(e: anyhow::Error) -> Self {
        match e.downcast::<CommandError>() {
            Ok(ce) => ce,
            Err(e) => CommandError::unknown(format!("{e:#}")),
        }
    }
}

pub type CmdResult<T> = Result<T, CommandError>;

// ───────────────────────────── Event names ─────────────────────────────

pub const EVT_JOB_UPDATE: &str = "job://update";
pub const EVT_JOB_REMOVED: &str = "job://removed";
/// The scheduled queue start changed (set, replaced, cleared or reached); payload
/// `QueueSchedule`.
pub const EVT_QUEUE_SCHEDULE: &str = "queue://schedule";
pub const EVT_TRANSCRIPT_UPDATE: &str = "transcript://update";
/// Payload: `SeparationJob`.
pub const EVT_SEPARATION_UPDATE: &str = "separation://update";
/// Payload: `KaraokePrep`.
pub const EVT_KARAOKE_PREP: &str = "karaoke://prep";
/// The songs of Karaoke are others, have other lyrics or are in other albums; no payload.
pub const EVT_KARAOKE_SONGS: &str = "karaoke://songs";
/// Payload: `SingState`.
pub const EVT_KARAOKE_SING: &str = "karaoke://sing";
/// Payload: `SingVoice`.
pub const EVT_KARAOKE_VOICE: &str = "karaoke://voice";
/// Payload: `SoundCheck`.
pub const EVT_KARAOKE_CHECK: &str = "karaoke://check";
/// Payload: `Room`.
pub const EVT_ROOM_UPDATE: &str = "room://update";
/// Payload: `TelegramStatus`.
pub const EVT_TELEGRAM_STATUS: &str = "telegram://status";
/// Payload: `TelegramSend`.
pub const EVT_TELEGRAM_SEND: &str = "telegram://send";
/// Payload: `RoomServer`.
pub const EVT_ROOM_SERVER: &str = "room://server";
pub const EVT_DEPS_PROGRESS: &str = "deps://progress";
pub const EVT_DEPS_CHANGED: &str = "deps://changed";
/// A link from the browser is waiting (`take_pending_url`); no payload.
pub const EVT_OPEN_URL: &str = "app://open-url";
/// The window's X hid ymd to the tray for the first time (show the notice once); no payload.
pub const EVT_HIDDEN_TO_TRAY: &str = "app://hidden-to-tray";
/// The window's X would leave the person's own room open behind it: they say what to do with it, and
/// `hide_window` comes next. No payload.
pub const EVT_CLOSING_WITH_ROOM: &str = "app://closing-with-room";
/// The window begins or stops taking the whole screen, whoever asked for it; payload `bool`.
pub const EVT_FULL_SCREEN: &str = "app://full-screen";
/// Files are dragged over the window, or not any more; payload `bool`. Nothing of which ones.
pub const EVT_FILES_OVER: &str = "files://over";
/// Files that were dropped on the window are waiting (`files_add_dropped`); no payload.
pub const EVT_FILES_DROPPED: &str = "files://dropped";

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    /// S1 of the key: neither the window nor anybody else can say another one.
    #[test]
    fn the_key_of_a_song_is_one_of_thirteen() {
        let read = |text: &str| serde_json::from_str::<SongKey>(text);
        for semitones in -6..=6 {
            let key = SongKey::try_from(semitones).unwrap();
            assert_eq!(i64::from(key.semitones()), semitones);
            let text = serde_json::to_string(&key).unwrap();
            assert_eq!(
                (&*text, read(&text).unwrap()),
                (&*semitones.to_string(), key)
            );
        }
        assert_eq!(SongKey::default(), SongKey::ORIGINAL);
        for semitones in [-7, 7, 256, i64::MIN, i64::MAX] {
            assert!(SongKey::try_from(semitones).is_err(), "{semitones}");
        }
        for text in ["7", "-7", "258", "2.5", "\"2\"", "null", "true", "1e3"] {
            assert!(read(text).is_err(), "{text}");
        }
        let why = read("-7").unwrap_err().to_string();
        assert_eq!(why, "a song goes from -6 to 6 semitones, not -7");
    }

    #[test]
    fn the_detail_of_an_error_does_not_say_whose_it_is() {
        let io = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        let why = format!("create ~/ymd/a: {io}");
        let e = anyhow::Error::new(io).context("create /home/ana/ymd/a");
        assert_eq!(CommandError::from(e).detail, why);
        let e = CommandError::new(ErrorCode::DiskFull, r"C:\Users\ana\ymd\a");
        assert_eq!(e.detail, r"~\ymd\a");
    }

    /// As `src/ipc/types.ts` has them.
    #[test]
    fn the_window_says_the_albums_with_these_names() {
        let change = json!({ "itemIds": [1], "add": [2], "remove": [3] });
        let change: AlbumItemsChange = serde_json::from_value(change).unwrap();
        assert_eq!(
            (change.item_ids, change.add, change.remove),
            (vec![1], vec![2], vec![3])
        );
        let query = json!({ "search": null, "kind": null, "album": 4, "limit": 1, "offset": 0 });
        let query: HistoryQuery = serde_json::from_value(query).unwrap();
        assert_eq!(query.album, Some(4));
        let of = ItemAlbums {
            id: 1,
            albums: vec![4],
        };
        assert_eq!(
            serde_json::to_value(of).unwrap(),
            json!({ "id": 1, "albums": [4] })
        );
        let added = FilesAdded {
            items: vec![],
            already: vec![],
            refused: vec![],
            album: Some(4),
        };
        let said = json!({ "items": [], "already": [], "refused": [], "album": 4 });
        assert_eq!(serde_json::to_value(added).unwrap(), said);
        let request = |album: serde_json::Value| -> EnqueueRequest {
            let mut request = json!({ "url": "a", "presetId": "b" });
            request["album"] = album;
            serde_json::from_value(request).unwrap()
        };
        assert_eq!(request(json!(null)).album, None);
        assert_eq!(request(json!({ "id": 4 })).album, Some(AlbumChoice::Id(4)));
        let named = request(json!({ "name": "Terapia" }));
        assert_eq!(named.album, Some(AlbumChoice::Name("Terapia".into())));
        // It can end in a log.
        let printed = format!("{named:?} {:?}", request(json!({ "id": 4 })));
        assert!(!printed.contains("Terapia") && printed.contains("Id(4)"));
        let codes = [
            ErrorCode::AlbumNameInvalid,
            ErrorCode::AlbumNameTaken,
            ErrorCode::AlbumGone,
            ErrorCode::TooManyAlbums,
        ];
        let said = json!([
            "album_name_invalid",
            "album_name_taken",
            "album_gone",
            "too_many_albums"
        ]);
        assert_eq!(serde_json::to_value(codes).unwrap(), said);
    }
}
