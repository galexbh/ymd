// IPC contract — mirror of `src-tauri/core/src/model.rs`. Change both in the same commit.

// ───────────── Dependencies ─────────────
export type DepId =
  | "ytdlp"
  | "ffmpeg"
  | "node"
  | "aria2c"
  | "atomicparsley"
  | "transcriber"
  | "translator"
  | "separator"
  | "karaoke";
export type DepLevel = "required" | "recommended" | "optional";
export type DepState = "installed" | "system" | "missing" | "installing" | "error";

export interface DepStatus {
  id: DepId;
  level: DepLevel;
  state: DepState;
  version: string | null;
  path: string | null;
  latest: string | null;
  updateAvailable: boolean;
  verified: boolean;
  canInstall: boolean;
  manualHint: string | null;
  /** bytes it takes on disk, or to download while it is missing; only for the add-ons */
  size: number | null;
  /** models the translator has, such as "en-es"; empty for every other tool */
  languages: string[];
  error: string | null;
}

export type JsRuntimeName = "deno" | "node" | "bun" | "quickjs";

export interface JsRuntimeInfo {
  name: JsRuntimeName;
  path: string;
  version: string | null;
  managed: boolean;
}

/** What goes if the person removes ymd, and what does not. */
export interface RemovalPreview {
  /** the tools and the add-ons, also those in folders that are not in use any more */
  toolsBytes: number;
  /** the songs of Karaoke, its characters and its stages */
  songsBytes: number;
  /** the catalog, the cookies, the settings and what the window keeps */
  dataBytes: number;
  /** files of the catalog that are in their place; they stay */
  downloads: number;
  /** the person has a server for the rooms in their account of Cloudflare; it stays */
  roomServer: boolean;
  /** the person has a bot in Telegram; it stays */
  telegramBot: boolean;
  /** the uninstaller of the system does it; if not, the person takes the program away after */
  uninstaller: boolean;
}

export interface DepsReport {
  binDir: string;
  deps: DepStatus[];
  jsRuntime: JsRuntimeInfo | null;
  jsRuntimesFound: JsRuntimeInfo[];
}

export type DepPhase =
  | "resolving"
  | "downloading"
  | "verifying"
  | "extracting"
  | "done"
  /** `depsCancel` stopped it: nothing changed */
  | "canceled"
  | "error";

export interface DepProgress {
  id: DepId;
  phase: DepPhase;
  received: number;
  total: number | null;
  message: string | null;
}

// ───────────── Probe ─────────────
export type ProbeKind = "video" | "playlist";

export interface FormatInfo {
  formatId: string;
  ext: string;
  height: number | null;
  fps: number | null;
  vcodec: string | null;
  acodec: string | null;
  abr: number | null;
  filesize: number | null;
  note: string | null;
}

export interface PlaylistEntry {
  /** 1-based index for --playlist-items */
  index: number;
  id: string | null;
  /** yt-dlp's name for the entry's site ("Youtube"); with `id`, what `historyOwned` asks for */
  site: string | null;
  title: string | null;
  duration: number | null;
  thumbnail: string | null;
  url: string | null;
}

export interface ProbeResult {
  kind: ProbeKind;
  url: string;
  id: string | null;
  /** yt-dlp's name for the site ("Youtube"), without the variant `extractor` carries */
  site: string | null;
  title: string;
  uploader: string | null;
  duration: number | null;
  thumbnail: string | null;
  extractor: string | null;
  formats: FormatInfo[];
  maxHeight: number | null;
  entries: PlaylistEntry[];
}

// ───────────── Presets & settings ─────────────
export type MediaKind = "video" | "audio";
export type VideoContainer = "mp4" | "mkv" | "webm" | "any";
export type AudioFormat = "best" | "mp3" | "m4a" | "opus" | "flac";

export interface VideoOptions {
  maxHeight: number | null;
  container: VideoContainer;
}

export interface AudioOptions {
  format: AudioFormat;
  /** "0".."10" (VBR) or bitrate like "320K" */
  quality: string;
}

export interface PostProcess {
  embedThumbnail: boolean;
  embedMetadata: boolean;
  embedSubs: boolean;
  subLangs: string;
  sponsorblockRemove: string[];
  /** Audio only: split an "Artist - Title" video title into tags (needs `embedMetadata`). */
  splitArtistTitle: boolean;
  /** Audio only: center-crop the embedded cover to a square (needs `embedThumbnail`). */
  squareCover: boolean;
  /** Audio only: loudness normalization while re-encoding (ignored with format `best`). */
  normalizeVolume: boolean;
}

export interface Preset {
  id: string;
  name: string;
  kind: MediaKind;
  video: VideoOptions;
  audio: AudioOptions;
  postprocess: PostProcess;
  outputDir: string | null;
  builtin: boolean;
}

export type Language = "system" | "es" | "en";
export type ThemeMode = "system" | "light" | "dark";
export type Density = "comfortable" | "compact";
export type Radius = "sharp" | "soft" | "round";

export interface ThemeSettings {
  mode: ThemeMode;
  /** #rrggbb or null = theme default */
  accent: string | null;
  density: Density;
  radius: Radius;
  /** 0.875 – 1.25 */
  fontScale: number;
}

export type UpdateChannel = "stable" | "nightly" | "master";
export type Browser =
  | "brave"
  | "chrome"
  | "chromium"
  | "edge"
  | "firefox"
  | "opera"
  | "safari"
  | "vivaldi"
  | "whale";

/** What the backend may open for the UI. Never a path: it looks the file up itself. */
export type OpenTarget =
  | { kind: "job"; id: JobId }
  | { kind: "history"; id: number }
  /** the text of a catalog entry */
  | { kind: "transcript"; id: number }
  /** the video of a catalog entry with its captions in the picture, or the folder it is in;
   * `language` is that of the captions, if it is known */
  | { kind: "captionedVideo"; id: number; language: string | null; folder: boolean }
  /** what was separated from a catalog entry, or the folder it is in */
  | { kind: "separation"; id: number; output: SeparationOutput; folder: boolean }
  | { kind: "binDir" }
  | { kind: "dataDir" };

export type CookieSource =
  | { kind: "none" }
  | { kind: "browser"; browser: Browser; profile: string | null }
  /** the same cookies.txt, kept up to date by the ymd Cookies extension */
  | { kind: "extension" };

/** When ymd looks at the clipboard (on window focus only). */
export type ClipboardWatch = "off" | "known" | "any";

export interface Settings {
  language: Language;
  theme: ThemeSettings;
  videoDir: string;
  audioDir: string;
  askEachTime: boolean;
  filenameTemplate: string;
  concurrency: number;
  binDir: string | null;
  ytdlpChannel: UpdateChannel;
  autoUpdate: boolean;
  useDownloadArchive: boolean;
  useAria2c: boolean;
  cookies: CookieSource;
  presets: Preset[];
  defaultPresetId: string;
  onboarded: boolean;
  clipboardWatch: ClipboardWatch;
  /** the window's X hides ymd to the system tray instead of quitting */
  closeToTray: boolean;
  /** the one-time tray notice was shown (written by the backend) */
  trayHintShown: boolean;
  /** download speed cap in MB/s (1..=1000) for jobs that start afterwards; null = unlimited */
  limitRateMbps: number | null;
  /** system notification when a download ends while ymd is in the background */
  notifyDownloads: boolean;
  /** proxy, IP version, timeout and retries for every yt-dlp run */
  network: NetworkSettings;
}

/** Which IP family yt-dlp connects over (`-4` / `-6`); `auto` passes nothing. */
export type IpVersion = "auto" | "v4" | "v6";

/** Network options passed to yt-dlp; `null` = yt-dlp's own default. */
export interface NetworkSettings {
  /** normalized `scheme://host[:port]`; never carries a user or password */
  proxy: string | null;
  ipVersion: IpVersion;
  /** `--socket-timeout` in seconds (1..=300) */
  socketTimeoutS: number | null;
  /** `--retries` and `--fragment-retries` (0..=50) */
  retries: number | null;
}

// ───────────── Jobs ─────────────
export type JobId = string;

/** Payload of `EVT_QUEUE_SCHEDULE`: RFC 3339 (UTC) start of the queue, or null. In memory only. */
export interface QueueSchedule {
  startAt: string | null;
}

/** A time range of a single video, in seconds from the start (`0 <= start < end`). */
export interface Clip {
  start: number;
  end: number;
}

export interface EnqueueRequest {
  url: string;
  presetId: string;
  /** null = only one video, whatever the link is; [] = whole playlist; else selected 1-based
   * indexes */
  playlistItems: number[] | null;
  outputDir: string | null;
  videoPassword: string | null;
  twofactor: string | null;
  title: string | null;
  thumbnail: string | null;
  /** only this time range (`--download-sections`); null = the whole video. Not with playlists. */
  clip: Clip | null;
  /** where what it saves goes, besides the catalog */
  album: AlbumChoice | null;
}

/** One that is there, or the one with that name: its first file makes it if there is none. */
export type AlbumChoice = { id: number } | { name: string };

export type JobStage =
  | "queued"
  | "downloading"
  | "merging"
  | "postprocessing"
  /** stopped by the user, to go on later; not a final state */
  | "paused"
  | "done"
  | "error"
  | "canceled";

export const TERMINAL_STAGES: readonly JobStage[] = ["done", "error", "canceled"];

export type ErrorCode =
  | "bot_check"
  | "rate_limited"
  | "age_restricted"
  | "login_required"
  | "private"
  | "unavailable"
  | "geoblocked"
  | "ffmpeg_missing"
  | "js_runtime_missing"
  | "unsupported_url"
  | "network"
  | "cookies_locked"
  | "cookies_decrypt"
  | "disk_full"
  | "permission_denied"
  | "binary_missing"
  /** the site has no captions that can be used for this file */
  | "no_captions"
  /** the file, or its catalog entry, changed or is gone */
  | "file_changed"
  | "folder_not_writable"
  /** what it makes would take the place of a file of the catalog: `conflicts` of the run says which */
  | "in_catalog"
  /** it is neither a sound nor a video */
  | "not_media"
  /** by its name it is one of them, but it cannot be read */
  | "file_damaged"
  /** the file is only in the cloud: reading it would download it */
  | "file_in_cloud"
  /** it came after as many files as can be added at once */
  | "too_many_files"
  /** the disk of the file, or that of one before it, does not answer */
  | "disk_unreachable"
  /** there is nothing to read in the name of an album */
  | "album_name_invalid"
  /** another album has that name */
  | "album_name_taken"
  /** the album was deleted */
  | "album_gone"
  /** there are as many albums as there can be */
  | "too_many_albums"
  /** no captions that can be used, and the transcriber is not installed */
  | "transcriber_missing"
  /** the transcriber does not know the language that is spoken */
  | "language_unsupported"
  | "no_speech"
  | "transcribe_failed"
  /** the translator or a language of it is not installed: `TranscriptJob.missing` says what */
  | "translator_missing"
  /** the original is saved */
  | "translate_failed"
  /** the text is in the language it was going to be translated to; it is saved */
  | "same_language"
  | "video_failed"
  /** the separator, or the model of the quality asked for, is not installed:
   * `SeparationJob.missing` says how much it takes */
  | "separator_missing"
  | "separate_failed"
  /** the file has no sound */
  | "no_audio"
  /** the karaoke, or something of it, is not installed: `KaraokePrep.missing` says how much it
   * takes */
  | "karaoke_missing"
  | "karaoke_failed"
  /** there was nothing to sing in the lyrics that were asked for */
  | "no_lyrics"
  /** nobody sings in the original, and the lyrics do not say when each line is sung */
  | "no_voice"
  /** pasted lyrics over `LYRICS_MAX` */
  | "lyrics_too_long"
  /** what was prepared can't be read: the song has to be prepared again */
  | "song_damaged"
  /** there is no microphone, it could not be opened, or it was unplugged */
  | "microphone_failed"
  /** the system does not let ymd use the microphone */
  | "microphone_blocked"
  /** there is nowhere to play the tones that measure the delay */
  | "speakers_failed"
  /** the microphone did not hear those tones, as happens with headphones */
  | "delay_unheard"
  | "song_too_long"
  /** there is no way to the gallery of characters or of stages, or it did not answer */
  | "gallery_unreachable"
  /** the list of the gallery is not signed by who takes care of it, or it is an old one */
  | "gallery_untrusted"
  /** something of a character failed for a reason that is not of its drawing */
  | "character_failed"
  /** the same, of a stage */
  | "venue_failed"
  /** it is not the invitation to a room, or it goes to a place where there cannot be one */
  | "room_invitation"
  /** the room is over, or its invitation is no longer good */
  | "room_not_found"
  /** the server of the room does not answer */
  | "room_unreachable"
  /** the server gave all that is free in a day. `detail` is when it starts again (RFC 3339) */
  | "room_limit"
  /** there is no server to open rooms in */
  | "room_server_missing"
  /** the copy of the song that there is here is another version than that of the host */
  | "room_other_version"
  /** Telegram does not accept the key of the bot, or it is no longer in the keychain */
  | "telegram_key"
  /** another program gets the messages of the bot */
  | "telegram_busy"
  /** the bot may not write to the account: it was blocked, or its chat deleted */
  | "telegram_blocked"
  /** Telegram does not take files this large from a bot */
  | "telegram_too_large"
  /** Telegram does not accept the `api_id` and the `api_hash`, or they are no longer in the keychain */
  | "telegram_api"
  /** there is no way to Telegram, or it did not answer */
  | "telegram_unreachable"
  /** something of Telegram failed for a reason without a code of its own */
  | "telegram_failed"
  /** the person did not give the permission of Cloudflare: they said no, closed the page or let the
   * time pass */
  | "cloudflare_denied"
  /** the permission does not do: it is not enough, it is for another account or it is not good any
   * more */
  | "cloudflare_permission"
  /** there is no way to Cloudflare from here */
  | "cloudflare_unreachable"
  /** the address of the Cloudflare account was not confirmed yet */
  | "cloudflare_email"
  /** the account has something else with the name of the server */
  | "cloudflare_name_taken"
  /** something of Cloudflare failed for a reason without a code of its own */
  | "cloudflare_failed"
  | "unknown";

export interface JobError {
  code: ErrorCode;
  detail: string;
}

export interface Job {
  id: JobId;
  /** accession number */
  seq: number;
  url: string;
  title: string | null;
  thumbnail: string | null;
  presetId: string;
  kind: MediaKind;
  stage: JobStage;
  /** 0..1 */
  progress: number;
  downloadedBytes: number | null;
  totalBytes: number | null;
  /** bytes/s */
  speed: number | null;
  /** seconds */
  eta: number | null;
  outputDir: string;
  filepath: string | null;
  error: JobError | null;
  playlistIndex: number | null;
  playlistCount: number | null;
  createdAt: string;
  finishedAt: string | null;
  /** the time range being downloaded; null = the whole video */
  clip: Clip | null;
  /** at least one of its files is on disk, but the catalog could not store it */
  notFiled: boolean;
  /** there was no room for the album it was to make: what it saves is only in the catalog */
  noAlbum: boolean;
}

/**
 * A download left unfinished when ymd closed. Keeps its id (so yt-dlp continues from its
 * partial files) and number. Secrets are never stored: `needsSecret` marks the ones that had a
 * video password or 2FA code and must be pasted again.
 */
export interface PendingJob {
  id: JobId;
  seq: number;
  url: string;
  presetId: string;
  playlistItems: number[] | null;
  outputDir: string;
  title: string | null;
  thumbnail: string | null;
  kind: MediaKind;
  createdAt: string;
  needsSecret: boolean;
  /** time range kept for the resumed download */
  clip: Clip | null;
  /** the name only until the first file is noted, and then which one it is */
  album: AlbumChoice | null;
}

// ───────────── History ─────────────
export interface HistoryItem {
  id: number;
  /** accession number; null for rows archived before schema v2 */
  seq: number | null;
  /** preset id (builtins are translated by id); null before schema v2 */
  presetId: string | null;
  /** null for a file of the person, that no site has */
  url: string | null;
  title: string;
  filepath: string;
  kind: MediaKind;
  presetName: string;
  size: number | null;
  thumbnail: string | null;
  extractor: string | null;
  completedAt: string;
  exists: boolean;
  /** it has a transcript, and the text file is still there */
  transcript: boolean;
  /** the albums it is in, by their `Album.id` */
  albums: number[];
}

export interface HistoryQuery {
  search: string | null;
  kind: MediaKind | null;
  /** only what is in this album; one that was deleted has nothing */
  album: number | null;
  limit: number;
  offset: number;
}

export interface HistoryPage {
  items: HistoryItem[];
  total: number;
}

/** Some entries of the catalog with a name. It is only a note: their files stay where they are, and
 * one can be in several. */
export interface Album {
  id: number;
  name: string;
  count: number;
  /** the thumbnail of the newest of its entries that has one */
  cover: string | null;
}

/** Which albums some entries go in, and which ones they leave: all of it, or nothing. */
export interface AlbumItemsChange {
  /** `HistoryItem.id`; one that is no longer there is left out */
  itemIds: number[];
  add: number[];
  remove: number[];
}

/** The albums that an entry is in. */
export interface ItemAlbums {
  /** `HistoryItem.id` */
  id: number;
  albums: number[];
}

/** What became of the files that the person chose to add to the catalog. */
export interface FilesAdded {
  items: HistoryItem[];
  /** those that were there: they stay as they were */
  already: HistoryItem[];
  refused: RefusedFile[];
  /** the album that the first two are in now: null if none was asked for, or if it was deleted
   * meanwhile */
  album: number | null;
}

export interface RefusedFile {
  /** without its folder */
  name: string;
  error: JobError;
}

/** A video as yt-dlp names it: its id is only unique within its site. */
export interface MediaRef {
  site: string | null;
  id: string;
}

/** A download that already holds one of the videos asked for; its file is on disk. */
export interface OwnedItem {
  /** the `MediaRef.id` it answers */
  videoId: string;
  item: HistoryItem;
}

// ───────────── Transcripts ─────────────
export interface TranscribeRequest {
  /** `HistoryItem.id` */
  itemId: number;
  /** spoken language ("es"); null = whatever the site says */
  language: string | null;
  /** whether the captions of the site are good enough, if it has them */
  useCaptions: boolean;
  /** language to translate it to ("es"); a file that has its text already is only translated */
  translateTo: string | null;
  /** make also a video with the captions in the picture: the translation, if there is one. A file
   * that has its text already gets it from that text */
  video: boolean;
}

export type TranscriptStage =
  /** waiting for the one before it */
  | "queued"
  /** asking the site for its captions */
  | "captions"
  /** taking the audio out of the file */
  | "audio"
  /** speech to text on this computer */
  | "transcribing"
  /** into another language, also on this computer */
  | "translating"
  | "saving"
  /** putting the captions in the picture of a new video; the text is saved */
  | "burning"
  /** there are files with those names: `transcriptResolve` decides */
  | "conflict"
  | "done"
  | "error"
  | "canceled";

/** Captions a person wrote, the site's own speech recognition, or the transcriber. */
export type TranscriptSource = "captions" | "auto_captions" | "local";

/** What has to be downloaded to translate. */
export interface MissingModels {
  /** such as "en-es"; empty while the language of the text is not known, which only the
   * translator can tell */
  pairs: string[];
  /** bytes, with the translator itself if it is not there */
  size: number;
}

/** One request to transcribe a catalog entry. */
export interface TranscriptJob {
  /** new on every attempt */
  runId: string;
  itemId: number;
  title: string;
  stage: TranscriptStage;
  /** from 0 to 1, in `transcribing`, `translating` and `burning` */
  progress: number | null;
  /** known before there is any text: a failed run says with it where it was */
  source: TranscriptSource | null;
  /** why it isn't using the captions of the site, when it was asked to */
  skipped: ErrorCode | null;
  language: string | null;
  translateTo: string | null;
  /** it makes also a video with the captions in the picture */
  video: boolean;
  /** the text is saved, and that video is all that is left */
  onlyVideo: boolean;
  /** with `translator_missing`: `translatorInstall` gets it */
  missing: MissingModels | null;
  /** names (never paths) of the files in the way, in `conflict` or with `in_catalog` */
  conflicts: string[];
  error: JobError | null;
}

// ───────────── Separations ─────────────
/** The music, the voice, or the same video without the voice. */
export type SeparationOutput = "instrumental" | "vocals" | "karaoke";
/** `best` is cleaner, and needs a graphics card and a model of its own. */
export type SeparationQuality = "fast" | "best";

export interface SeparateRequest {
  /** `HistoryItem.id` */
  itemId: number;
  outputs: SeparationOutput[];
  quality: SeparationQuality;
}

export type SeparationStage =
  /** waiting for the one before it, which can be a transcript */
  | "queued"
  /** taking the audio out of the file */
  | "audio"
  | "separating"
  | "saving"
  /** there are files with those names: `separationResolve` decides */
  | "conflict"
  | "done"
  | "error"
  | "canceled";

/** One request to separate a catalog entry. */
export interface SeparationJob {
  /** new on every attempt */
  runId: string;
  itemId: number;
  title: string;
  outputs: SeparationOutput[];
  quality: SeparationQuality;
  stage: SeparationStage;
  /** from 0 to 1, in `separating` */
  progress: number | null;
  /** seconds left of `separating`, once there is a way to tell */
  eta: number | null;
  /** with `separator_missing`, bytes to download: `separatorInstall` gets it */
  missing: number | null;
  /** names (never paths) of the files in the way, in `conflict` or with `in_catalog` */
  conflicts: string[];
  error: JobError | null;
}

/** What there is to choose from before separating a catalog entry. */
export interface SeparationOptions {
  /** what it has already, next to it */
  made: SeparationOutput[];
  /** whether `best` can be used: its model may have to be downloaded, or there may be no graphics
   * card for it */
  best: "ready" | "missing" | "unsupported";
  /** bytes of its model */
  bestSize: number;
}

// ───────────── Karaoke ─────────────
/** Characters that pasted lyrics can have. */
export const LYRICS_MAX = 20_000;

/** Where the lyrics came from: a person who wrote them on the site, the person who uses ymd, or
 * what a program heard. `room`: those of the host of an online room, who had the song first. */
export type LyricsSource = "written" | "found" | "pasted" | "draft" | "room";
/** Whether each word has its time, or only the whole line. */
export type LyricsMarks = "words" | "lines";

/** Semitones that a song can go lower or higher than the original. */
export const KEY_MAX = 6;

/** A song that is ready to be sung. */
export interface KaraokeSong {
  itemId: number;
  title: string;
  thumbnail: string | null;
  ms: number;
  source: LyricsSource;
  marks: LyricsMarks;
  /** somebody looked at its lyrics */
  reviewed: boolean;
  /** its file left the disk: it can be sung, and not prepared again */
  missing: boolean;
  /** the best mark of each difficulty that has one, from the easiest */
  best: SongMark[];
  /** Somebody sings in the original. If not, as when it is already a karaoke, it has no points. */
  hasVoice: boolean;
  /** How many semitones lower (negative) or higher than the original it sounds, up to `KEY_MAX`. In an
   * online room it always is the original. */
  key: number;
  /** the `Album.id` of those it is in */
  albums: number[];
}

/** How far from the melody a note can be. */
export type SingDifficulty = "easy" | "normal" | "hard";

/** The most points that somebody had in a song, with these lyrics and these notes. */
export interface SongMark {
  difficulty: SingDifficulty;
  /** up to 10 000 */
  points: number;
  /** who did it */
  name: string;
}

/** What there is to choose from before preparing a song. */
export interface KaraokeOptions {
  /** there is a site to ask: there is none for a section, nor for a file without a link */
  site: boolean;
  /** the language of the captions somebody wrote, if the site has them */
  written: string | null;
  /** there is a way to make a draft */
  draft: boolean;
  /** it is in Karaoke already */
  prepared: boolean;
}

/** Lyrics of LRCLIB that can be those of a song. */
export interface KaraokeFound {
  /** the one it has in LRCLIB */
  id: number;
  title: string;
  artist: string;
  /** how long the song they were written for is; 0 when it does not say */
  ms: number;
  /** how much longer than the one of the catalog, in milliseconds */
  longer: number;
  /** it has the name that was looked for, and lasts the same */
  likely: boolean;
  /** how they begin */
  preview: string[];
}

export type KaraokeLyricsFrom =
  | { kind: "written" }
  /** `KaraokeFound.id` */
  | { kind: "found"; id: number }
  /** plain text; a blank line separates verses. It goes in no log. */
  | { kind: "pasted"; text: string }
  | { kind: "draft" };

export interface KaraokePrepRequest {
  itemId: number;
  lyrics: KaraokeLyricsFrom;
}

export type KaraokePrepStage =
  | "queued"
  | "lyrics"
  | "audio"
  | "separating"
  | "melody"
  | "timing"
  | "done"
  | "error"
  | "canceled";

/** One preparation. Payload of `EVT_KARAOKE_PREP`. */
export interface KaraokePrep {
  /** new on every attempt */
  runId: string;
  itemId: number;
  title: string;
  stage: KaraokePrepStage;
  /** from 0 to 1, of its stage */
  progress: number | null;
  /** seconds left of its stage, once there is a way to tell */
  eta: number | null;
  /** bytes to download when an add-on is missing, whichever it is: `karaokeInstall` gets them */
  missing: number | null;
  error: JobError | null;
}

/** Times are in milliseconds of the song. */
export interface LyricWord {
  text: string;
  start: number;
  end: number;
}

export interface LyricLine {
  start: number;
  end: number;
  words: LyricWord[];
  /** false: its times are a guess, so somebody should look at it */
  sure: boolean;
}

export interface KaraokeLyrics {
  itemId: number;
  source: LyricsSource;
  marks: LyricsMarks;
  reviewed: boolean;
  lines: LyricLine[];
}

/** A line as it was left in the review. */
export interface LyricLineEdit {
  text: string;
  /** null: ymd finds its time */
  start: number | null;
}

/** A note of the melody, to be drawn. It is not what the points are counted with. */
export interface KaraokeNote {
  start: number;
  end: number;
  /** in semitones: 69 is the A of 440 Hz; null if it only asks for a voice, as in rap */
  pitch: number | null;
}

/** What the music of a song does, for the stage to move with it. It changes no points. */
export interface KaraokePulse {
  /** when each beat is, in milliseconds and in order; null if the song has no clear one */
  beats: number[] | null;
  /** how loud the music is, from 0 to 1, ten times a second */
  loudness: number[];
}

/** Somewhere in a character. */
export interface Point {
  x: number;
  y: number;
}

export type CharacterPiece =
  | "head"
  | "torso"
  | "armL"
  | "foreL"
  | "armR"
  | "foreR"
  | "legL"
  | "legR";

/** A piece in the drawing. */
export interface PieceData {
  x: number;
  y: number;
  w: number;
  h: number;
  /** what a pixel of the drawing measures in the character */
  scale: number;
  /** where it joins the body, from the corner of the piece */
  pivot: Point;
  /** seen in a mirror: the same drawing can be on both sides */
  flip?: boolean;
}

/** Facing the right, with its feet at the origin. `L` is the free side, and `R` has the microphone.
 * What measures something is in units of its own: it is `tall` of them. */
export interface CharacterData {
  name: string;
  tall: number;
  pieces: Record<CharacterPiece, PieceData>;
  /** from the hip */
  joints: Record<"neck" | "shoulderL" | "shoulderR" | "hipL" | "hipR", Point>;
  /** from the shoulder to the elbow, and from the hip to the floor */
  arm: number;
  leg: number;
  /** the microphone, from the elbow */
  mic: Point;
  /** ymd draws the eyes and the mouth, from the neck */
  face: {
    scale: number;
    eyes: Point[];
    mouth: Point;
    eye: { w: number; h: number };
    ink: string;
    white: string;
    iris: string;
    brow: string;
    lips: string;
    tongue: string;
  };
}

/** The `KaraokeCharacter.id` of the one in the folder that is being tried. */
export const TRIED = "mine";

/** A character that was downloaded, or that is being tried. Its drawing is asked for apart. What it
 * says was written by others: it is text, and nothing else. */
export interface KaraokeCharacter {
  /** `TRIED` for the one of the folder */
  id: string;
  version: number;
  author: string;
  /** as SPDX names it */
  license: string;
  /** it left the gallery, so it can't be downloaded again */
  withdrawn: boolean;
  data: CharacterData;
}

/** Whether one of the gallery is on this computer: not yet, as it is, or an older one. */
export type GalleryState = "new" | "here" | "newer";

export interface GalleryCharacter {
  character: KaraokeCharacter;
  /** its drawing with half of its width and of its height: `data:image/png` */
  small: string;
  /** what its drawing weighs */
  bytes: number;
  state: GalleryState;
}

/** What is wrong with a folder that is being tried. */
export type CharacterFault =
  /** one of its files is not there, or it can't be read */
  | "missing"
  /** it is not a PNG that can be used */
  | "format"
  /** the drawing does not measure what it has to, or weighs too much */
  | "size"
  /** a piece that has to be there is not painted */
  | "empty"
  /** a piece gets to the edge of its cell, and would be cut */
  | "edge"
  /** something is painted out of the cells */
  | "outside"
  /** `character.json` has something that is not understood */
  | "data"
  /** the name or the author is not there, is too long or has something that nobody sees */
  | "text"
  /** a point is out of its cell, or no arm or leg could be like that */
  | "point";

/** A folder that somebody is painting. It has either a character or a fault. */
export interface CharacterTrial {
  folder: string;
  character: KaraokeCharacter | null;
  fault: CharacterFault | null;
  /** where the fault is, if it is in one piece */
  piece: CharacterPiece | null;
}

/** What a stage is made of. Of `side`, `bloom`, `branch` and `curtain` only the left one is drawn:
 * the other one is the same in a mirror. `valance` and `floor` repeat from side to side. */
export type VenuePiece =
  | "sky"
  | "curtain"
  | "side"
  | "valance"
  | "floor"
  | "bloom"
  | "branch"
  | "lampA"
  | "lampB"
  | "petalA"
  | "petalB";

/** A drawing that comes with Karaoke, inside its program. A stage has three: what is behind, the
 * curtain, and its other pieces. */
export type IncludedArt =
  | `${"theater" | "patio" | "terrace"}-${"sky" | "drape" | "props"}`
  | "kiri"
  | "amate";

export interface VenueBox {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface VenueData {
  name: string;
  /** where each one is in the sheet; all of these numbers are even */
  pieces: Record<VenuePiece, VenueBox>;
}

/** A stage that was downloaded, or that is being tried. Its sheet is asked for apart. */
export interface KaraokeVenue {
  /** `TRIED` for the one of the folder */
  id: string;
  version: number;
  author: string;
  license: string;
  withdrawn: boolean;
  data: VenueData;
}

export interface GalleryVenue {
  venue: KaraokeVenue;
  /** what its sheet weighs */
  bytes: number;
  state: GalleryState;
}

/** The same as with a character, but for what only a body has. */
export type VenueFault =
  | Exclude<CharacterFault, "point">
  /** a piece that has to fill its cell leaves something without paint */
  | "gap";

/** A folder that somebody is painting. It has either a stage or a fault. */
export interface VenueTrial {
  folder: string;
  venue: KaraokeVenue | null;
  fault: VenueFault | null;
  piece: VenuePiece | null;
}

/** A microphone, or somewhere to sound. Its name can have that of a person: no log gets it. */
export interface SoundDevice {
  id: string;
  name: string;
  /** the one that the system uses */
  default: boolean;
}

export interface SoundDevices {
  microphones: SoundDevice[];
  outputs: SoundDevice[];
}

export type SoundCheckKind =
  /** how loud somebody is heard, until it is told to stop */
  | "level"
  /** how late a voice comes: it plays some tones and looks for them in the microphone */
  | "delay";

export interface SoundCheckRequest {
  kind: SoundCheckKind;
  /** `SoundDevice.id`; null for the one that the system uses */
  microphone: string | null;
  /** Whether the noise that never stops is taken out of what it hears. A delay is always measured
   * with the sound as it comes. */
  clean: boolean;
}

/** A microphone that is being tried before singing; `running` is with it open. It takes `alive` and
 * `stop`, like a song, and without them it closes in two seconds. Payload of `EVT_KARAOKE_CHECK`. */
export interface SoundCheck {
  runId: string;
  kind: SoundCheckKind;
  phase: "opening" | "running" | "ended" | "error";
  /** how loud it is now, from 0 to 1 */
  level: number;
  /** somebody was heard loud enough, or for long enough, to have points */
  heard: boolean;
  /** how much of the measurement is done, from 0 to 1 */
  progress: number;
  /** what was measured, in milliseconds, once it is over */
  delay: number | null;
  error: JobError | null;
}

/** Who sings, for the points. */
export interface SingTurn {
  /** for the mark of the song */
  name: string;
  difficulty: SingDifficulty;
  /** `SoundDevice.id`; null for the one that the system uses */
  microphone: string | null;
  /** how much later than the program believes a voice comes, in milliseconds */
  delay: number;
  /** `SoundCheckRequest.clean`. A song that goes on after a long pause keeps what it began with. */
  clean: boolean;
}

export interface SingRequest {
  itemId: number;
  /** both from 0 to 1 */
  music: number;
  voice: number;
  /** null: without a microphone, and without points */
  turn: SingTurn | null;
  /** The run of this song that was closed after a long pause, to go on from its place and with its
   * points. If it can't be, it starts again. */
  after: string | null;
}

/** How a line went. */
export type SingVerdict = "perfect" | "good" | "almost" | "missed";

export interface SingScore {
  /** up to 10 000 */
  points: number;
  /** how much of what there is to sing in the whole song was sung well, from 0 to 100 */
  hits: number;
  /** the last line that is over, by its place in the lyrics; each one is told, one by one */
  last: { line: number; verdict: SingVerdict } | null;
  /** the line that went best, if one went well */
  best: number | null;
  /** the song is over, and nobody had so many points in this difficulty */
  record: boolean;
}

/** A moment of who sings, some thirty times a second: all that is known of a voice. Payload of
 * `EVT_KARAOKE_VOICE`. */
export interface SingVoice {
  runId: string;
  /** the place of the song that was being heard */
  ms: number;
  /** in semitones, as in `KaraokeNote`; null if there is no clear note */
  note: number | null;
  /** from 0 to 1 */
  level: number;
  /** loud enough to be the voice of who sings: only then it counts */
  heard: boolean;
}

/** `loading`: it is being opened. With `remote`, until something of who sings is heard here: they can
 * take some seconds to begin. */
export type SingPhase = "loading" | "paused" | "playing" | "ended" | "error";

/** How the song that is being sung goes. Payload of `EVT_KARAOKE_SING`. */
export interface SingState {
  /** new every time a song is opened */
  runId: string;
  itemId: number;
  phase: SingPhase;
  /** what was heard at `at` (milliseconds since 1970): between two events the window goes on by
   * itself */
  ms: number;
  at: number;
  /** why it stopped: it was asked, there is no way to the speakers or to the microphone, the system
   * does not let ymd use that one, nobody was there, or the voice of who sings somewhere else no
   * longer arrives (`waiting`). With `ended`, `silence` says that it was closed after a long pause, and
   * null that the song is over. */
  why: "asked" | "output" | "microphone" | "permission" | "silence" | "waiting" | null;
  /** whether the microphone is open */
  microphone: boolean;
  /** null when it is sung without points */
  score: SingScore | null;
  /** Somebody else sings it in an online room, and here it is heard: it only takes `volume`,
   * `alive` and `stop`. */
  remote: boolean;
  error: JobError | null;
}

export type SingOrder =
  /** without the microphone there are no more points, and those that there were are of no use */
  | { do: "play"; microphone: boolean }
  | { do: "pause" }
  /** the points start again */
  | { do: "seek"; ms: number }
  /** `SingTurn.delay`, for the voice that comes from now on */
  | { do: "delay"; ms: number }
  /** both from 0 to 1 */
  | { do: "volume"; music: number; voice: number }
  /** the screen is still in view: without an order for two seconds, the song stops */
  | { do: "alive" }
  | { do: "stop" };

// ───────────── Rooms ─────────────
/** Where the server of the rooms is on its way to the Cloudflare account of the person. To take it
 * away, it goes from `account` to `giving_back`. */
export type RoomServerStep =
  /** waiting for the person to agree in the browser, which ymd opened. `RoomServer.page` opens it
   * again */
  | "browser"
  /** waiting for the person to create a permission in `RoomServer.page`, which ymd did not open, and
   * to copy it. `roomServerPaste` gives it too */
  | "token"
  /** looking at which accounts the permission is for */
  | "account"
  /** waiting for one of `RoomServer.accounts`: `roomServerMake` with it goes on */
  | "choice"
  /** the name that every server of the account ends in */
  | "address"
  | "upload"
  /** it is there, and does not answer yet */
  | "starting"
  /** without it ymd can do nothing else in the account. Whatever happened, this comes before it is
   * told */
  | "giving_back";

export type RoomServerState =
  | { kind: "none" }
  /** it is being put there, or taken away */
  | { kind: "making"; step: RoomServerStep }
  /** `name` is `ymd-rooms.<account>.workers.dev`; `outdated`: this ymd brings a newer one */
  | { kind: "ready"; name: string; outdated: boolean }
  /** the last try, and the step that did not go well. The server there was, if any, is still there:
   * `roomServerCancel` forgets the failure and shows it */
  | { kind: "failed"; step: RoomServerStep; error: JobError };

/** An account of Cloudflare the server can go in. */
export interface RoomAccount {
  id: string;
  name: string;
}

/** The server of the rooms of the person. Payload of `EVT_ROOM_SERVER`. */
export interface RoomServer {
  state: RoomServerState;
  /** the permission can be given with a button of Cloudflare. If not, the only way is to create it
   * there and copy it */
  signsIn: boolean;
  /** the permission of now, or the one that was left, is one that the person copied */
  byHand: boolean;
  /** the ones to choose from, in `choice` */
  accounts: RoomAccount[];
  /** the one it goes in, once it is known. Also after a failure */
  account: RoomAccount | null;
  /** the name the server will have, once it is known. Also after a failure */
  address: string | null;
  /** what there is to open now in Cloudflare: where the permission is given or, with `leftover`,
   * where it is deleted */
  page: string | null;
  /** a permission is still good and only the person can delete it. Until they say that they did, with
   * `roomServerForgetPermission` */
  leftover: boolean;
}

/** A character of ymd or of its gallery, by its name there. */
export interface RoomCharacter {
  id: string;
  version: number;
}

/** Who opens a room or comes into one. */
export interface RoomMe {
  name: string;
  character: RoomCharacter | null;
}

export type RoomOut =
  /** the host did not let them in */
  | "refused"
  /** the host put them out */
  | "put_out"
  /** its time is over, or the host closed it */
  | "over"
  /** there is no place for more people */
  | "full"
  /** the server saw something that no ymd does */
  | "rude"
  /** they came in again from another computer */
  | "replaced"
  /** the connection was lost, and did not come back in time */
  | "lost"
  /** the server gave all that is free in a day */
  | "limit";

export type RoomPhase =
  | { kind: "connecting" }
  /** until the host lets them in */
  | { kind: "waiting" }
  | { kind: "in" }
  /** without a connection: ymd tries to come back by itself */
  | { kind: "lost" }
  /** with `limit`, `until` is when it starts again: milliseconds since 1970 */
  | { kind: "out"; why: RoomOut; until: number | null };

/** How the copy that somebody has of the song of the room is. */
export type RoomCopy =
  /** they do not have it, or it is not prepared */
  | { kind: "missing" }
  /** from 0 to 1, of what it is doing now */
  | { kind: "preparing"; progress: number | null }
  /** looking at whether it is the same recording as that of the host */
  | { kind: "checking" }
  /** it is another version */
  | { kind: "other" }
  | { kind: "ready" };

export interface RoomPerson {
  /** The host is always 0. From 256 on, the server lost the room, and they are waited for because they
   * still have to sing. */
  id: number;
  name: string;
  character: RoomCharacter | null;
  /** they lost the connection, and their place waits for them until then: milliseconds since 1970 */
  awayUntil: number | null;
  /** they only want to listen: they are in no plan of who sings */
  listens: boolean;
  /** nobody hears them when they sing, because they want it so: only their points come */
  muted: boolean;
  copy: RoomCopy;
}

/** Somebody at the door. */
export interface RoomKnock {
  /** for `roomAdmit` and `roomRefuse`; inside they will have another number */
  call: number;
  name: string;
  character: RoomCharacter | null;
}

export interface RoomSong {
  /** `HistoryItem.id` of the copy of this computer, once it is in the catalog */
  itemId: number | null;
  title: string;
  ms: number;
  /** the name of the site that it is of */
  site: string;
  /** ymd can download it by itself. If not, whoever does not have it has to look for it there. */
  gettable: boolean;
  /** why `roomGetSong` could not */
  error: JobError | null;
}

export type RoomTurnState =
  | "next"
  | "singing"
  | "done"
  /** they passed, the host skipped it or stopped, or they left the room */
  | "left";

export interface RoomTurn {
  turn: number;
  /** `RoomPerson.id`, or from 256 on if they are no longer in the room: each of those has their own */
  who: number;
  /** they may no longer be there when the table is shown */
  name: string;
  character: RoomCharacter | null;
  state: RoomTurnState;
  /** While they sing, it is only of now for whoever cannot hear them: the others have it in the
   * `SingState` of what they hear. With `next`, they lost the connection in the middle and had that:
   * they go on from there. */
  score: SingScore | null;
}

/** An online room, as it is seen from here. Payload of `EVT_ROOM_UPDATE`. */
export interface Room {
  roomId: string;
  phase: RoomPhase;
  /** the name of its server */
  server: string;
  /** `RoomPerson.id`: 0 for the host, and for who is not in yet */
  me: number;
  host: boolean;
  /** when its time is over, in milliseconds since 1970; 0 until it is known */
  endsAt: number;
  /** only for the host. It is another one when somebody is put out. */
  invitation: string | null;
  people: RoomPerson[];
  knocks: RoomKnock[];
  song: RoomSong | null;
  difficulty: SingDifficulty;
  /** Who sings and in which order. While it is played, the first one that is not over is the one who
   * sings. */
  turns: RoomTurn[];
  /** from `roomStart` until every turn is over, or the host stops it */
  playing: boolean;
  /** nobody hears who sings here: only their points go out */
  muted: boolean;
  /** While somebody sings here, nothing comes from the server for some seconds: what they sing may
   * not get to anybody now. The song goes on, and so does the connection if it can. */
  unheard: boolean;
}

/** What the song of a room is sung with, which is the same for everybody. Its places are those of the
 * copy of this computer, if it has one that is the same song. */
export interface RoomSheet {
  /** how long the song is, in milliseconds */
  ms: number;
  marks: LyricsMarks;
  lines: LyricLine[];
  notes: KaraokeNote[];
}

/** How somebody sings their turn in a room. The song, the difficulty and the name are those of the
 * room. */
export interface RoomSingRequest {
  /** from 0 to 1 */
  music: number;
  /** that of the original voice */
  voice: number;
  /** `SoundDevice.id`; null for the one that the system uses */
  microphone: string | null;
  /** `SingTurn.delay` */
  delay: number;
  /** `SingTurn.clean` */
  clean: boolean;
}

// ───────────── Telegram ─────────────
export type TelegramStage =
  /** ymd does not connect to Telegram */
  | "off"
  /** there is a bot, and nobody pressed its start button yet */
  | "unlinked"
  | "on";

/** The Telegram account that asks for files, and that they are sent to. */
export interface TelegramAccount {
  id: number;
  name: string;
  /** without the `@`; not everybody has one */
  username: string | null;
}

/** The data of the person's own Telegram app, with which the bot can send large files. */
export type TelegramApi =
  /** only the bot, which is all it needs for the rest */
  | "off"
  | "on"
  /** Telegram stopped accepting them: until there are others, it is as if there were none */
  | "refused";

/** What there is of Telegram. Never the key of the bot, nor the data of the app. */
export interface TelegramStatus {
  stage: TelegramStage;
  /** username of the bot, without the `@` */
  bot: string | null;
  account: TelegramAccount | null;
  /** the address that links an account, while ymd waits for it to be used; it works once */
  link: string | null;
  /** the key is in the keychain of the system; without one it goes when ymd closes */
  kept: boolean;
  /** why there is no bot any more, or why the wait for the account goes on; with an account, why
   * it has to be linked again the next time ymd opens */
  trouble: ErrorCode | null;
  /** with an account, why ymd takes no requests from the chat now; without a connection it tries
   * again by itself, and with anything else it stopped */
  chatTrouble: ErrorCode | null;
  api: TelegramApi;
  /** bytes of the largest file it takes: far more with `api` */
  fileLimit: number;
  /** bytes of each part of an audio that is larger */
  partSize: number;
}

export type TelegramSendStage =
  /** waiting for the one before it */
  | "queued"
  /** looking at the file, or cutting it in parts */
  | "preparing"
  | "sending"
  /** there is no connection: it tries again by itself */
  | "waiting"
  | "done"
  | "error"
  | "canceled";

/** A file of the catalog on its way to the linked account. */
export interface TelegramSend {
  /** new on every attempt */
  runId: string;
  itemId: number;
  title: string;
  stage: TelegramSendStage;
  /** from 0 to 1, of everything there is to send */
  progress: number | null;
  /** in how many it goes */
  parts: number;
  error: JobError | null;
}

// ───────────── Auth ─────────────
export interface BrowserProfile {
  id: string;
  name: string;
}

export interface BrowserInfo {
  browser: Browser;
  profiles: BrowserProfile[];
  /** false only for Firefox when absent: listed because it is the Windows-friendly option */
  installed: boolean;
  running: boolean;
}

export interface CookieFileInfo {
  createdAt: string;
  origin: string;
  cookieCount: number;
  domains: string[];
  /** sites with a signed-in session in this jar ("youtube.com"), from cookie names only */
  signedIn: string[];
}

export interface CookieTestResult {
  ok: boolean;
  error: JobError | null;
}

export interface SiteCredential {
  extractor: string;
  username: string;
}

// ───────────── Cookie bridge (extension) ─────────────
export interface BridgeTarget {
  browser: Browser;
  installed: boolean;
  registered: boolean;
}

export interface ExtensionSync {
  at: string;
  browser: string;
  cookieCount: number;
  domains: string[];
  /** sites with a signed-in session in the synced jar */
  signedIn: string[];
  /** manifest version of the extension that synced ("1.4.1"); null when the stored meta has no valid version */
  extensionVersion: string | null;
  /** the Chrome Web Store build synced (it updates itself) */
  fromStore: boolean;
}

export interface ExtensionStatus {
  extensionId: string;
  /** folder to "Load unpacked" from; null in dev builds without bundled resources */
  extensionDir: string | null;
  /** version of the bundled extension (its manifest.json); null without the folder */
  bundledVersion: string | null;
  hostManifest: string | null;
  targets: BridgeTarget[];
  lastSync: ExtensionSync | null;
  /** the user's default web browser, when it can be told */
  defaultBrowser: Browser | null;
  /** display name of the default browser, also for Chromium forks yt-dlp has no key for */
  defaultBrowserName: string | null;
  /** the default browser is Chromium-based (the ymd extension can be installed in it) */
  defaultBrowserChromium: boolean;
}

// ───────────── Errors & events ─────────────
/** Shape of every rejected command promise. */
export interface CommandError {
  code: ErrorCode;
  detail: string;
}

export const EVT_JOB_UPDATE = "job://update";
export const EVT_JOB_REMOVED = "job://removed";
/** the scheduled queue start changed; payload `QueueSchedule` */
export const EVT_QUEUE_SCHEDULE = "queue://schedule";
export const EVT_TRANSCRIPT_UPDATE = "transcript://update";
export const EVT_SEPARATION_UPDATE = "separation://update";
export const EVT_KARAOKE_PREP = "karaoke://prep";
/** No payload: the songs changed, or the albums they are in, and are read again. */
export const EVT_KARAOKE_SONGS = "karaoke://songs";
export const EVT_KARAOKE_SING = "karaoke://sing";
export const EVT_KARAOKE_VOICE = "karaoke://voice";
export const EVT_KARAOKE_CHECK = "karaoke://check";
export const EVT_ROOM_UPDATE = "room://update";
export const EVT_ROOM_SERVER = "room://server";
export const EVT_TELEGRAM_STATUS = "telegram://status";
export const EVT_TELEGRAM_SEND = "telegram://send";
export const EVT_DEPS_PROGRESS = "deps://progress";
export const EVT_DEPS_CHANGED = "deps://changed";
/** A link from the browser is waiting (`take_pending_url`); no payload. */
export const EVT_OPEN_URL = "app://open-url";
/** The window's X hid ymd to the tray for the first time (show the notice once); no payload. */
export const EVT_HIDDEN_TO_TRAY = "app://hidden-to-tray";
/** The window's X would leave the person's own room open behind it: they say what to do with it, and
 * `hideWindow` comes next. No payload. */
export const EVT_CLOSING_WITH_ROOM = "app://closing-with-room";
/** The window begins or stops taking the whole screen, whoever asked for it; payload `boolean`. */
export const EVT_FULL_SCREEN = "app://full-screen";
/** Files are dragged over the window, or not any more; payload `boolean`. Nothing of which ones. */
export const EVT_FILES_OVER = "files://over";
/** Files that were dropped on the window are waiting (`files_add_dropped`); no payload. */
export const EVT_FILES_DROPPED = "files://dropped";
