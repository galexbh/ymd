// Stateful fake of the Rust backend. Implements every command in `../commands.ts` and emits the
// events in `../events.ts`. Pure TypeScript: the transport (mockIPC + event mocking) is wired in
// `./index.ts`, so this class can also be driven directly in unit tests via `invoke()`.
import {
  EVT_DEPS_CHANGED,
  EVT_DEPS_PROGRESS,
  EVT_CLOSING_WITH_ROOM,
  EVT_FILES_DROPPED,
  EVT_FILES_OVER,
  EVT_FULL_SCREEN,
  EVT_HIDDEN_TO_TRAY,
  EVT_JOB_REMOVED,
  EVT_JOB_UPDATE,
  EVT_QUEUE_SCHEDULE,
  EVT_SEPARATION_UPDATE,
  EVT_TELEGRAM_SEND,
  EVT_TELEGRAM_STATUS,
  EVT_TRANSCRIPT_UPDATE,
  TERMINAL_STAGES,
  type Browser,
  type BrowserInfo,
  type ClipboardWatch,
  type CommandError,
  type CookieFileInfo,
  type CookieSource,
  type CookieTestResult,
  type DepId,
  type DepProgress,
  type Album,
  type AlbumItemsChange,
  type DepsReport,
  type DepStatus,
  type EnqueueRequest,
  type FilesAdded,
  type ErrorCode,
  type ExtensionStatus,
  type ExtensionSync,
  type HistoryItem,
  type HistoryPage,
  type HistoryQuery,
  type ItemAlbums,
  type MediaRef,
  type OwnedItem,
  type MediaKind,
  type Job,
  type JobError,
  type JobId,
  type OpenTarget,
  type JsRuntimeInfo,
  type PendingJob,
  type Preset,
  type IpVersion,
  type NetworkSettings,
  type ProbeResult,
  type QueueSchedule,
  type RemovalPreview,
  type SeparateRequest,
  type SeparationJob,
  type SeparationOptions,
  type SeparationOutput,
  type SeparationQuality,
  type TelegramApi,
  type TelegramSend,
  type TelegramStage,
  type TelegramStatus,
  type Settings,
  type SiteCredential,
  type TranscribeRequest,
  type TranscriptJob,
  type TranscriptSource,
} from "../types";
import {
  RETRIES_MAX,
  TIMEOUT_MAX,
  TIMEOUT_MIN,
  inRange,
  normalizeProxy,
} from "../../screens/settings/network";
import { albumNamed, cleanAlbumName } from "../../store/albumName";
import { ManualClock, RealClock, type MockClock, type TimerId } from "./clock";
import { MockKaraoke } from "./karaoke";
import { MockRooms, type RoomsOptions } from "./rooms";
import {
  BRIDGE_BROWSERS,
  DEFAULT_FILENAME_TEMPLATE,
  EXTENSION_ID,
  DEP_CATALOG,
  BEST_BYTES,
  LANGUAGE_BYTES,
  DEP_ORDER,
  browsersFixture,
  bridgeTargetsFixture,
  builtinPresets,
  defaultSettings,
  extensionDirFor,
  BUNDLED_EXTENSION_VERSION,
  hash,
  hostManifestFor,
  isPlaylistUrl,
  joinPath,
  platformPaths,
  probePlaylist,
  probeVideo,
  rng,
  safeFileName,
  clipNameSuffix,
  ALBUM_SEED,
  MORE_ALBUMS,
  seedHistory,
  seedOwnFiles,
  ownEntry,
  PICKED,
  type PickedFile,
  seedSongs,
  songEntry,
  siteFor,
  thumbnail,
  videoIdFor,
  type MockPlatform,
  type PlatformPaths,
} from "./fixtures";

/** Dependency situations the UI must handle. */
export type DepsScenario =
  /** Nothing installed, no JS runtime anywhere, not onboarded, empty history. */
  | "first-run"
  /** yt-dlp + ffmpeg managed and current; Node.js detected on the system; optionals missing. */
  | "ready"
  /** Like `ready`, but the managed yt-dlp is old and an update is available. */
  | "outdated"
  /** Everything installed, including Node.js (managed), aria2c and AtomicParsley. */
  | "complete"
  /** Like `ready`, but yt-dlp is only an old copy found on PATH (system), with an update out. */
  | "system-outdated";

export interface MockDelays {
  /** Latency added to every command (ms of simulated time). */
  command: number;
  /** Extra time `probe` takes. */
  probe: number;
  /** Extra time cookie snapshot/test take. */
  auth: number;
}

export interface MockBackendOptions {
  scenario?: DepsScenario;
  /** "real" (default) uses timers; "manual" only moves when you call `clock.advance()`. */
  clock?: "real" | "manual";
  /** Real clock speed factor (2 = everything twice as fast). Default 1. */
  speed?: number;
  /** Simulated start time (epoch ms or ISO string). Manual clock default: 2026-10-08T15:00Z. */
  startTime?: number | string;
  platform?: MockPlatform;
  /** Seed ~25 history rows. Default: true, except in the `first-run` scenario. */
  seedHistory?: boolean;
  /** Brave is open (cookie DB locked). Default true. */
  braveRunning?: boolean;
  /** false = Firefox listed as not installed (the owner's real Windows setup) */
  firefoxInstalled?: boolean;
  /** Dependencies whose install fails at the verification step (checksum mismatch). */
  failDeps?: DepId[];
  /** a system ymd's own programs, the add-ons, are not built for */
  noAddons?: boolean;
  /** no graphics card the large model of the separator can use */
  noGraphics?: boolean;
  /** With songs, the add-on and the separator are installed too. Default "empty". */
  karaoke?: "empty" | "songs";
  /** Three files of the person, without a link, first in the catalog. Default false. */
  ownFiles?: boolean;
  /** The albums at the start: four, or more than fit in a line. Default "none". */
  albums?: "none" | "some" | "many";
  /** The server of the rooms at the start, and whether others do things by themselves in one.
   * Default: no server, and nobody does. */
  rooms?: RoomsOptions;
  /** Where Telegram is at the start. Default "off". */
  telegram?: TelegramStage;
  /** whether its bot has the API of Telegram. Default "off". */
  telegramApi?: TelegramApi;
  /** the system has no keychain: the key of the bot is not kept */
  noKeychain?: boolean;
  /** Simulated latencies. Default all 0 (tests); the dev boot uses realistic values. */
  delays?: Partial<MockDelays>;
  /** Overrides merged into the default settings (then sanitized). */
  settings?: Partial<Settings>;
  /** Seed for speed jitter. */
  seed?: number;
  /** Text on the simulated system clipboard (`plugin:clipboard-manager|read_text`). */
  clipboard?: string | null;
  /** A link sent from the browser before start-up (cold start: `ymd --open-url`). */
  pendingUrl?: string | null;
  /** Cookie bridge state. */
  extension?: MockExtensionOptions;
}

/** State of the cookie bridge (ymd Cookies extension ↔ native host). */
export interface MockExtensionOptions {
  /** ymd registered its native-messaging host with the browsers. Default true. */
  registered?: boolean;
  /** The build bundles the extension folder (false = dev build). Default true. */
  extensionDir?: boolean;
  /**
   * Version of the bundled extension. Default `BUNDLED_EXTENSION_VERSION` ("1.4.1"), or null
   * without the folder (like the real build).
   */
  bundledVersion?: string | null;
  /** Last sync delivered by the extension. Default null (installed, nothing synced yet). */
  lastSync?: ExtensionSync | null;
  /** The user's default browser. Default "brave". */
  defaultBrowser?: Browser | null;
  /** Display name of the default browser (forks: "Opera GX", "Arc"…). Default from defaultBrowser. */
  defaultBrowserName?: string | null;
  /** Default browser is Chromium-based. Default: true unless Firefox/Safari/none. */
  defaultBrowserChromium?: boolean;
}

const BROWSER_LABELS: Record<Browser, string> = {
  brave: "Brave",
  chrome: "Chrome",
  chromium: "Chromium",
  edge: "Edge",
  firefox: "Firefox",
  opera: "Opera",
  safari: "Safari",
  vivaldi: "Vivaldi",
  whale: "Whale",
};

function defaultBrowserFields(o: MockExtensionOptions): {
  defaultBrowser: Browser | null;
  defaultBrowserName: string | null;
  defaultBrowserChromium: boolean;
} {
  const browser = o.defaultBrowser === undefined ? "brave" : o.defaultBrowser;
  const name = o.defaultBrowserName ?? (browser ? BROWSER_LABELS[browser] : null);
  const chromium =
    o.defaultBrowserChromium ?? (browser !== null && browser !== "firefox" && browser !== "safari");
  return { defaultBrowser: browser, defaultBrowserName: name, defaultBrowserChromium: chromium };
}

export type MockEmitter = (event: string, payload: unknown) => void;

export interface MockCall {
  cmd: string;
  args: Record<string, unknown> | undefined;
}

export interface MockEvent {
  event: string;
  payload: unknown;
}

/** URL substrings that make a download (not the probe) fail, checked in order. */
export const FAILURE_RULES: { match: string; code: ErrorCode; detail: string }[] = [
  {
    match: "bot",
    code: "bot_check",
    detail:
      "ERROR: [youtube] Sign in to confirm you’re not a bot. Use --cookies-from-browser or --cookies for the authentication.",
  },
  {
    match: "private",
    code: "private",
    detail: "ERROR: [youtube] Private video. Sign in if you've been granted access to this video",
  },
  {
    match: "age",
    code: "age_restricted",
    detail:
      "ERROR: [youtube] Sign in to confirm your age. This video may be inappropriate for some users.",
  },
  {
    match: "geo",
    code: "geoblocked",
    detail: "ERROR: [generic] The uploader has not made this video available in your country",
  },
  {
    match: "nofmt",
    code: "ffmpeg_missing",
    detail: "ERROR: You have requested merging of multiple formats but ffmpeg is not installed",
  },
];

/** URL substrings that make `probe` itself reject. */
export const PROBE_FAILURE_RULES: { match: string; code: ErrorCode; detail: string }[] = [
  {
    match: "notfound",
    code: "unavailable",
    detail: "ERROR: [youtube] Video unavailable. This video has been removed by the uploader",
  },
  {
    match: "offline",
    code: "network",
    detail: "ERROR: Unable to download webpage: <urlopen error [Errno 11001] getaddrinfo failed>",
  },
  {
    match: "ratelimit",
    code: "rate_limited",
    detail: "ERROR: [youtube] No player URL available; please report this issue",
  },
];

const TICK_MS = 250; // ~4 Hz, like the real throttle
const POST_STAGE_MS = 1200;
const ACTIVE: Job["stage"][] = ["downloading", "merging", "postprocessing"];

interface SimJob {
  job: Job;
  req: EnqueueRequest;
  preset: Preset;
  timer: TimerId | null;
  items: { title: string; id: string; total: number }[];
  itemIdx: number;
  itemBytes: number;
  baseSpeed: number;
  failure: JobError | null;
  rand: () => number;
  /** place in the queue: the lowest starts first */
  turn: number;
}

/** `MOST` in Rust. */
const OWN_FILES_MAX = 50;
/** `MOST` of the albums in Rust. */
const ALBUMS_MAX = 500;
const atMost = (ids: number[]) => {
  if (ids.length > ALBUMS_MAX) throw commandError("unknown", `at most ${ALBUMS_MAX} at once`);
};
/** What Karaoke can prepare. */
const SONG_MAX_SECONDS = 20 * 60;

export function commandError(code: ErrorCode, detail: string): CommandError {
  return { code, detail };
}

/** Like `AlbumName::new`. */
function readableName(text: string): string {
  const name = cleanAlbumName(text);
  if (!name) throw commandError("album_name_invalid", "there is nothing to read in the name");
  return name;
}

function clone<T>(v: T): T {
  return v === undefined ? v : (JSON.parse(JSON.stringify(v)) as T);
}

function isTerminal(stage: Job["stage"]): boolean {
  return TERMINAL_STAGES.includes(stage);
}

const HEX = /^#[0-9a-f]{6}$/i;
const CLIPBOARD_WATCH: readonly ClipboardWatch[] = ["off", "known", "any"];
const IP_VERSIONS: readonly IpVersion[] = ["auto", "v4", "v6"];

/** Finished jobs kept in the session list (mirrors `jobs::MAX_FINISHED_JOBS`); older ones
 * are evicted with `job://removed`. */
export const MAX_FINISHED_JOBS = 200;

/** Mirrors `settings::sanitize` (concurrency 1..=8, fontScale clamp, accent hex, presets). */
export function sanitizeSettings(input: Settings, fallback: Settings): Settings {
  const s = clone(input);
  const num = (v: unknown, d: number) => (typeof v === "number" && Number.isFinite(v) ? v : d);
  s.concurrency = Math.min(8, Math.max(1, Math.round(num(s.concurrency, fallback.concurrency))));
  s.theme = { ...fallback.theme, ...s.theme };
  s.theme.fontScale = Math.min(1.25, Math.max(0.875, num(s.theme.fontScale, 1)));
  s.theme.accent =
    typeof s.theme.accent === "string" && HEX.test(s.theme.accent.trim())
      ? s.theme.accent.trim().toLowerCase()
      : null;
  if (!s.filenameTemplate || !s.filenameTemplate.trim()) {
    s.filenameTemplate = DEFAULT_FILENAME_TEMPLATE;
  }
  if (!s.videoDir || !s.videoDir.trim()) s.videoDir = fallback.videoDir;
  if (!s.audioDir || !s.audioDir.trim()) s.audioDir = fallback.audioDir;
  if (s.binDir !== null && !String(s.binDir).trim()) s.binDir = null;
  const seen = new Set<string>();
  s.presets = (Array.isArray(s.presets) ? s.presets : []).filter((p) => {
    if (!p || !p.id || seen.has(p.id)) return false;
    seen.add(p.id);
    return true;
  });
  // `#[serde(default)]` on the audio tidy-up flags: older presets load them as off.
  for (const p of s.presets) {
    if (!p.postprocess) continue;
    p.postprocess.splitArtistTitle = p.postprocess.splitArtistTitle === true;
    p.postprocess.squareCover = p.postprocess.squareCover === true;
    p.postprocess.normalizeVolume = p.postprocess.normalizeVolume === true;
  }
  if (s.presets.length === 0) s.presets = builtinPresets();
  if (!s.presets.some((p) => p.id === s.defaultPresetId)) s.defaultPresetId = s.presets[0].id;
  if (!CLIPBOARD_WATCH.includes(s.clipboardWatch)) s.clipboardWatch = fallback.clipboardWatch;
  if (typeof s.closeToTray !== "boolean") s.closeToTray = true;
  if (typeof s.trayHintShown !== "boolean") s.trayHintShown = false;
  const rate = s.limitRateMbps;
  s.limitRateMbps =
    typeof rate === "number" && Number.isInteger(rate) && rate >= 1 && rate <= 1000 ? rate : null;
  if (typeof s.notifyDownloads !== "boolean") s.notifyDownloads = true;
  // Same rules as `settings::sanitize_network`: a proxy with credentials or out of shape is
  // dropped, timeout 1..=300 s, retries 0..=50; a missing block loads as all defaults.
  const net: Partial<NetworkSettings> = s.network && typeof s.network === "object" ? s.network : {};
  s.network = {
    proxy: normalizeProxy(net.proxy),
    ipVersion: IP_VERSIONS.includes(net.ipVersion as IpVersion)
      ? (net.ipVersion as IpVersion)
      : "auto",
    socketTimeoutS: inRange(net.socketTimeoutS, TIMEOUT_MIN, TIMEOUT_MAX),
    retries: inRange(net.retries, 0, RETRIES_MAX),
  };
  return s;
}

/** How long a site takes to hand over its captions. */
const TRANSCRIPT_MS = 2500;
/** Each tenth of a transcript made on this computer. */
const TRANSCRIBE_STEP_MS = 400;
const TRANSLATE_STEP_MS = 150;
/** Each tenth of a video that gets its captions in the picture. */
const BURN_STEP_MS = 300;
/** Each tenth of a separation, and what the audio takes before it. */
const SEPARATE_STEP_MS: Record<SeparationQuality, number> = { fast: 400, best: 1200 };

const OWN: DepId[] = ["transcriber", "translator", "separator", "karaoke"];

/** What it takes to look at a file for Telegram, and each tenth of sending it. */
const SEND_LOOK_MS = 600;
const SEND_STEP_MS = 400;
/** What the person takes to create the bot and copy its key, and to press its start button. */
const BOTFATHER_MS = 3000;
const START_MS = 1500;
/** What it takes to ask Telegram for the chat again. */
const LISTEN_MS = 600;
const LINK_MS = 10 * 60_000;
/** What it takes to try the data of the API. */
const API_MS = 1500;
const BOT_KEY = /^[0-9]{5,20}:[A-Za-z0-9_-]{30,}$/;
/** Not the key of any bot. */
export const MOCK_BOT_KEY = "123456789:AAExampleExampleExample-Example_Exa";
const BOT = "ymd_k7p3x_bot";
/** Not the data of any app. */
export const MOCK_API = { id: "1234567", hash: "0123456789abcdef0123456789abcdef" };
/** What it says of the API, with the limits that come with it. */
const withApi = (api: TelegramApi) =>
  api === "on"
    ? { api, fileLimit: 2_000_000_000, partSize: 1_900_000_000 }
    : { api, fileLimit: 50_000_000, partSize: 48_000_000 };

/** The models between two languages, like `translator::route`. */
const route = (from: string, to: string) =>
  from === "en" || to === "en" ? [`${from}-${to}`] : [`${from}-en`, `en-${to}`];

/** Bytes per second of `limitRateMbps` (yt-dlp's `M` suffix is a mebibyte). */
const MIB = 1024 * 1024;

export class MockBackend {
  readonly clock: MockClock;
  readonly platform: MockPlatform;
  readonly paths: PlatformPaths;
  /** Every command received, in order (plugin commands included). */
  readonly calls: MockCall[] = [];
  /** Last 500 events emitted. */
  readonly events: MockEvent[] = [];

  private emitter: MockEmitter;
  /** the window takes the whole screen */
  private fullScreen = false;
  /** link sent from the browser, waiting for `take_pending_url` */
  private pendingUrl: string | null = null;
  private readonly delays: MockDelays;
  private readonly failDeps: Set<DepId>;
  private readonly noAddons: boolean;
  private readonly noGraphics: boolean;
  private settings: Settings;
  private readonly settingsFallback: Settings;
  private deps = new Map<DepId, DepStatus>();
  private jsRuntimesFound: JsRuntimeInfo[] = [];
  private jsRuntime: JsRuntimeInfo | null = null;
  /** what stops each install under way */
  private installing = new Map<DepId, () => void>();
  private jobs = new Map<JobId, SimJob>();
  /** downloads a "previous session" left unfinished (`simulateRestart`), by id */
  private pending = new Map<JobId, PendingJob>();
  private seq = 0;
  /** next place at the back of the queue, and at its front for resumed downloads */
  private backTurn = 1;
  private frontTurn = 0;
  /** scheduled queue start (simulated epoch ms), like `JobManager::start_at`; in memory only */
  private startAt: number | null = null;
  private scheduleTimer: TimerId | null = null;
  private history: HistoryItem[] = [];
  private nextHistoryId = 1;
  /** which entries are in each one, the entries say */
  private albums: Pick<Album, "id" | "name">[] = [];
  private nextAlbumId = 1;
  /** the video each simulated download is of, by its catalog id */
  private videoIds = new Map<number, string>();
  /** transcripts under way, waiting for an answer or failed, in order */
  private transcripts: TranscriptJob[] = [];
  /** models of the translator */
  private readonly languages = new Set<string>();
  /** the language of each text saved since the start, null while nobody knows it */
  private readonly spoken = new Map<number, string | null>();
  /** translations that are saved, as `id.language` */
  private readonly translations = new Set<string>();
  /** the videos with their captions in the picture, as `id.language` */
  private readonly captioned = new Set<string>();
  /** transcripts that may replace the video that is there */
  private readonly videoAgreed = new Set<string>();
  /** separations under way, waiting for an answer or failed, in order */
  private separations: SeparationJob[] = [];
  /** the large model of the separator is there */
  private bestModel = false;
  private folderReadOnly = false;
  private picked: PickedFile[] | null = PICKED;
  /** what was dropped on the window, until it is asked for */
  private dropped: PickedFile[] = [];
  /** what each catalog entry has separated, as `id.output` */
  private readonly separated = new Set<string>();
  readonly karaoke: MockKaraoke;
  readonly rooms: MockRooms;
  private telegram: TelegramStatus;
  /** what Telegram says of the next key, or null when it takes it */
  private telegramRefuses: ErrorCode | null = null;
  /** the keychain does not let go of the key */
  private telegramOffFails = false;
  /** what it says of the next data of the API, or null when it takes them */
  private telegramApiFails: ErrorCode | null = null;
  /** why the chat can't be listened to again, or null when it can */
  private telegramListenFails: ErrorCode | null = null;
  /** the last key that was of no use */
  private uselessKey: { key: string; code: ErrorCode } | null = null;
  private linkExpires: TimerId | null = null;
  /** files on their way to Telegram or failed, in order */
  private sends: TelegramSend[] = [];
  /** runs that were told to replace the files with their names */
  private readonly replacing = new Set<string>();
  /** runs that were told not to use the captions of the site */
  private withoutCaptions = new Set<string>();
  private nextRun = 1;
  private cookies: CookieFileInfo | null = null;
  private cookiesRefused: JobError | null = null;
  private credentials = new Map<string, { username: string; password: string }>();
  private braveRunning: boolean;
  private firefoxInstalled: boolean;
  private probeCache = new Map<string, ProbeResult>();
  private extension: ExtensionStatus;
  private seed: number;
  private clipboard: string | null;
  /** the next «Exportar diagnóstico» save dialog is closed without picking a file */
  private saveDialogCancels = false;
  private removalFails: string | null = null;
  /** who removes ymd was started: ymd would be closed by now */
  private handedOver = false;
  private catalogFull = false;
  private disposed = false;

  constructor(options: MockBackendOptions = {}, emitter: MockEmitter = () => {}) {
    const start =
      typeof options.startTime === "string" ? Date.parse(options.startTime) : options.startTime;
    this.clock =
      options.clock === "manual"
        ? new ManualClock(start)
        : new RealClock(options.speed ?? 1, start);
    this.emitter = emitter;
    this.platform = options.platform ?? "windows";
    this.paths = platformPaths(this.platform);
    this.delays = { command: 0, probe: 0, auth: 0, ...options.delays };
    this.failDeps = new Set(options.failDeps ?? []);
    this.noAddons = options.noAddons ?? false;
    this.noGraphics = options.noGraphics ?? false;
    const stage = options.telegram ?? "off";
    this.telegram = {
      stage,
      bot: stage === "off" ? null : BOT,
      account: stage === "on" ? { id: 77, name: "Ana", username: "ana_demo" } : null,
      link: null,
      kept: !options.noKeychain,
      trouble: null,
      chatTrouble: null,
      ...withApi((stage !== "off" && options.telegramApi) || "off"),
    };
    this.braveRunning = options.braveRunning ?? true;
    this.firefoxInstalled = options.firefoxInstalled ?? true;
    this.seed = options.seed ?? 7;
    this.clipboard = options.clipboard ?? null;
    this.pendingUrl = options.pendingUrl ?? null;
    const ext = options.extension ?? {};
    const bundled = ext.extensionDir ?? true;
    this.extension = {
      extensionId: EXTENSION_ID,
      extensionDir: bundled ? extensionDirFor(this.platform) : null,
      bundledVersion:
        ext.bundledVersion !== undefined
          ? ext.bundledVersion
          : bundled
            ? BUNDLED_EXTENSION_VERSION
            : null,
      hostManifest: hostManifestFor(this.platform),
      targets: bridgeTargetsFixture(ext.registered ?? true),
      lastSync: clone(ext.lastSync ?? null),
      ...defaultBrowserFields(ext),
    };
    this.settingsFallback = defaultSettings(this.platform);
    this.settings = sanitizeSettings(
      { ...this.settingsFallback, ...options.settings } as Settings,
      this.settingsFallback,
    );
    const scenario = options.scenario ?? "ready";
    this.applyScenario(scenario);
    this.karaoke = new MockKaraoke({
      clock: this.clock,
      speed: options.speed ?? 1,
      emit: (event, payload) => this.emit(event, payload),
      item: (id) => this.history.find((h) => h.id === id),
      installed: (id) => this.deps.get(id)!.state === "installed",
      install: (id) => this.installDep(id, {}),
      next: () => this.nextTranscript(),
    });
    this.rooms = new MockRooms(
      {
        clock: this.clock,
        emit: (event, payload) => this.emit(event, payload),
        karaoke: this.karaoke,
        entry: (title) => this.history.find((h) => h.title === title)?.id ?? null,
        download: (title) => this.downloadSong(title),
      },
      options.rooms,
    );
    if (scenario === "first-run" && options.settings?.onboarded === undefined) {
      this.settings.onboarded = false;
    }
    if (options.seedHistory ?? scenario !== "first-run") {
      this.history = seedHistory(this.clock.now(), this.platform);
      if (options.karaoke === "songs") {
        for (const id of ["separator", "karaoke"] as const) {
          this.deps.set(id, this.depStatus(id, "installed", DEP_CATALOG[id].latest));
        }
        const songs = seedSongs(this.clock.now(), this.platform, this.history.length);
        this.history.unshift(...songs);
        this.karaoke.seed(songs);
      }
      if (options.ownFiles) {
        this.history.unshift(...seedOwnFiles(this.clock.now(), this.platform, this.history.length));
      }
      if (options.albums === "some" || options.albums === "many") {
        for (const { name, titles } of ALBUM_SEED) {
          const { id } = this.albumCreate(name);
          const items = this.history.filter((h) => titles.includes(h.title));
          items.forEach((item) => item.albums.push(id));
        }
      }
      if (options.albums === "many") MORE_ALBUMS.forEach((name) => this.albumCreate(name));
      this.nextHistoryId = this.history.length + 1;
      // accession numbers continue from the archive, like the real backend
      this.seq = Math.max(0, ...this.history.map((h) => h.seq ?? 0));
    }
  }

  // ───────────── Test / dev controls ─────────────

  get manualClock(): ManualClock {
    if (!(this.clock instanceof ManualClock)) {
      throw new Error("MockBackend was created with a real clock; pass { clock: 'manual' }");
    }
    return this.clock;
  }

  setEmitter(emitter: MockEmitter): void {
    this.emitter = emitter;
  }

  /** Reset dependency state to a scenario (emits `deps://changed`). */
  setScenario(scenario: DepsScenario): void {
    this.applyScenario(scenario);
    this.emit(EVT_DEPS_CHANGED, this.report(false));
  }

  setBrowserRunning(browser: Browser, running: boolean): void {
    if (browser === "brave") this.braveRunning = running;
  }

  /** What YouTube answers to cookies ymd can read: an error, or `null` when it takes them. */
  setCookiesRefused(error: JobError | null): void {
    this.cookiesRefused = error;
  }

  /** Make the next diagnostics save dialogs cancel (true) or pick a file (false). */
  setSaveDialogCancels(cancel: boolean): void {
    this.saveDialogCancels = cancel;
  }

  /** Why ymd can't be removed from the window, or `null` when it can. */
  setRemovalFails(why: string | null): void {
    this.removalFails = why;
  }

  /** Nothing more fits in the catalog: what is downloaded from now on has no entry. */
  setCatalogFull(full: boolean): void {
    this.catalogFull = full;
  }

  /** Put text on the simulated system clipboard (null = empty, reading fails like the OS). */
  setClipboard(text: string | null): void {
    this.clipboard = text;
  }

  /**
   * «Descargar con ymd» from the browser: the link waits for the UI, and a running app is told
   * (like the single-instance callback). Before the UI listens it is just picked up on start.
   */
  simulateOpenUrl(url: string): void {
    this.pendingUrl = url;
    this.emit("app://open-url", null);
  }

  /**
   * The window's X (like the Rust `tray::on_window_event`): with «closeToTray» the window hides;
   * the first time the flag is stored and `app://hidden-to-tray` is emitted. With the own room open
   * it asks first, and `hide_window` comes next. Returns whether ymd goes on (false = it would quit).
   */
  simulateWindowClose(): boolean {
    if (!this.settings.closeToTray) return false;
    if (this.rooms.isHosting()) {
      this.emit(EVT_CLOSING_WITH_ROOM, null);
      return true;
    }
    return this.hideWindow();
  }

  /** The window takes the whole screen, or not any more: `full_screen` asks for it, and the system
   * can do it by itself. The page is told only what changes, like `shell::tell_full_screen`. */
  simulateFullScreen(on: boolean): void {
    if (this.fullScreen === on) return;
    this.fullScreen = on;
    this.emit(EVT_FULL_SCREEN, on);
  }

  /** Like `tray::hide_after_asking`. */
  private hideWindow(): boolean {
    if (!this.settings.closeToTray) return false;
    this.simulateFullScreen(false);
    if (!this.settings.trayHintShown) {
      this.settings.trayHintShown = true;
      this.emit(EVT_HIDDEN_TO_TRAY, null);
    }
    return true;
  }

  /**
   * ymd quit and started again (like `JobManager::shutdown` + the next launch): queued and
   * running jobs become pending rows (secrets dropped, only flagged), and the session's list
   * empties (`job://removed` for each, so a running UI starts clean). Returns the new rows.
   */
  simulateRestart(): PendingJob[] {
    const given = (v: string | null | undefined) => typeof v === "string" && v.length > 0;
    const added: PendingJob[] = [];
    const sims = [...this.jobs.values()].sort((a, b) => a.job.seq - b.job.seq);
    for (const sim of sims) {
      this.stopTimer(sim);
      const j = sim.job;
      if (!isTerminal(j.stage)) {
        const row: PendingJob = {
          id: j.id,
          seq: j.seq,
          url: j.url,
          presetId: j.presetId,
          playlistItems: sim.req.playlistItems ? [...sim.req.playlistItems] : null,
          outputDir: j.outputDir,
          title: j.title,
          thumbnail: j.thumbnail,
          kind: j.kind,
          createdAt: j.createdAt,
          needsSecret: given(sim.req.videoPassword) || given(sim.req.twofactor),
          clip: j.clip ? { ...j.clip } : null,
          album: sim.req.album,
        };
        this.pending.set(row.id, row);
        added.push(clone(row));
      }
      this.jobs.delete(j.id);
      this.emit(EVT_JOB_REMOVED, j.id);
    }
    return added;
  }

  /**
   * The extension delivered `count` cookies from `browser` (writes cookies.txt + meta).
   * `extensionVersion` is the sender's manifest version (default: the bundled one; null = no
   * valid version stored); `fromStore`, whether the Chrome Web Store build sent it.
   */
  simulateExtensionSync(
    browser: string,
    count: number,
    domains: string[],
    signedIn: string[] = domains.some((d) => /youtube\.com$/.test(d)) ? ["youtube.com"] : [],
    extensionVersion: string | null = BUNDLED_EXTENSION_VERSION,
    fromStore = false,
  ): ExtensionSync {
    const at = new Date(this.clock.now()).toISOString();
    const sync: ExtensionSync = {
      at,
      browser,
      cookieCount: count,
      domains: [...domains],
      signedIn: [...signedIn],
      extensionVersion,
      fromStore,
    };
    this.extension.lastSync = sync;
    // a message got through, so the host is registered for that browser
    for (const t of this.extension.targets) {
      if (t.browser === browser) t.registered = true;
    }
    this.cookies = {
      createdAt: at,
      origin: `extension:${browser}`,
      cookieCount: count,
      domains: [...domains],
      signedIn: [...signedIn],
    };
    return clone(sync);
  }

  /** Change the bridge registration / bundled folder / last sync. */
  setExtensionState(state: MockExtensionOptions): void {
    if (state.registered !== undefined) {
      for (const t of this.extension.targets) t.registered = state.registered;
    }
    if (state.extensionDir !== undefined) {
      this.extension.extensionDir = state.extensionDir ? extensionDirFor(this.platform) : null;
      this.extension.bundledVersion = state.extensionDir ? BUNDLED_EXTENSION_VERSION : null;
    }
    if (state.bundledVersion !== undefined) this.extension.bundledVersion = state.bundledVersion;
    if (state.lastSync !== undefined) this.extension.lastSync = clone(state.lastSync);
    if (
      state.defaultBrowser !== undefined ||
      state.defaultBrowserName !== undefined ||
      state.defaultBrowserChromium !== undefined
    ) {
      Object.assign(this.extension, defaultBrowserFields(state));
    }
  }

  setDepFails(id: DepId, fails: boolean): void {
    if (fails) this.failDeps.add(id);
    else this.failDeps.delete(id);
  }

  /** What the person chooses in «Agregar archivos»; null when they close the dialog. */
  setPicked(files: PickedFile[] | null): void {
    this.picked = files;
  }

  /** Files are dragged over the window, or taken out of it. */
  dragFiles(over = true): void {
    this.emit(EVT_FILES_OVER, over);
  }

  /** Files are dropped on the window. A link or a text is not one: ymd says nothing of it. */
  dropFiles(files: PickedFile[]): void {
    this.dropped = files;
    this.dragFiles(false);
    if (files.length > 0) this.emit(EVT_FILES_DROPPED, null);
  }

  /** Whether nothing can be saved in the folders of the catalog. */
  setFolderReadOnly(on: boolean): void {
    this.folderReadOnly = on;
  }

  /** A catalog entry has its text already, in Spanish. */
  addTranscript(itemId: number): void {
    this.keepText(
      this.history.find((h) => h.id === itemId)!,
      "es",
    );
  }

  /** Ends the transcript of a catalog entry with an error, whatever it was doing. */
  failTranscript(
    itemId: number,
    code: ErrorCode,
    detail = "",
    more: Partial<TranscriptJob> = {},
  ): void {
    const run = this.transcripts.find((r) => r.itemId === itemId);
    if (!run) throw new Error(`item ${itemId} has no transcript under way`);
    this.setTranscript(run, { ...more, stage: "error", error: { code, detail } });
  }

  /** The same with a separation. */
  failSeparation(itemId: number, code: ErrorCode, detail = ""): void {
    const run = this.separations.find((r) => r.itemId === itemId);
    if (!run) throw new Error(`item ${itemId} has no separation under way`);
    this.failRun(run, code, detail);
  }

  /** The same with a file for Telegram. */
  failSend(itemId: number, code: ErrorCode, detail = ""): void {
    const run = this.sends.find((r) => r.itemId === itemId);
    if (!run) throw new Error(`item ${itemId} is not on its way to Telegram`);
    this.setSend(run, { stage: "error", progress: null, error: { code, detail } });
    this.nextSend();
  }

  /** What Telegram says of the keys from now on; null = it takes them. */
  setTelegramRefuses(code: ErrorCode | null): void {
    this.telegramRefuses = code;
  }

  /** What setting up the API fails with from now on; null = Telegram takes the data. */
  setTelegramApiFails(code: ErrorCode | null): void {
    this.telegramApiFails = code;
  }

  /** Telegram stops taking the data of the API that ymd has. */
  refuseTelegramApi(): void {
    if (this.telegram.api !== "on") throw new Error("the API is not in use");
    this.setTelegram(withApi("refused"));
  }

  /** The keychain is locked, so Telegram can't be turned off, nor its API removed. */
  setTelegramOffFails(fails: boolean): void {
    this.telegramOffFails = fails;
  }

  /** The person presses the start button of the bot, at the address ymd gave. */
  pressStart(): void {
    if (!this.telegram.link) throw new Error("ymd is not waiting for anybody");
    this.stopLinking();
    this.setTelegram({
      stage: "on",
      account: { id: 77, name: "Ana", username: "ana_demo" },
    });
  }

  /** ymd could not write down whose the bot is. */
  loseAccount(): void {
    this.setTelegram({ trouble: "disk_full" });
  }

  /** With an account: why ymd takes no requests from the chat; null = it takes them. */
  troubleChat(code: ErrorCode | null): void {
    if (this.telegram.stage !== "on") throw new Error("there is no account to listen to");
    this.setTelegram({ chatTrouble: code });
  }

  /** What listening to the chat again fails with from now on; null = it works. */
  setTelegramListenFails(code: ErrorCode | null): void {
    this.telegramListenFails = code;
  }

  /** While ymd waits for the account: the connection goes, or the address expires, or the bot is
   * of no use. */
  troubleLinking(code: ErrorCode | null): void {
    if (code === "telegram_unreachable") return this.setTelegram({ trouble: code });
    if (code === null) return this.setTelegram({ link: null });
    this.telegramOff();
    this.setTelegram({ trouble: code });
  }

  /** Snapshot of the internal state (deep copies). */
  snapshot() {
    return {
      settings: clone(this.settings),
      fullScreen: this.fullScreen,
      deps: this.report(false),
      jobs: [...this.jobs.values()].map((j) => clone(j.job)),
      queueStartAt: this.scheduleString(),
      history: clone(this.history),
      albums: this.albumsList(),
      transcripts: clone(this.transcripts),
      separations: clone(this.separations),
      karaoke: this.karaoke.snapshot(),
      rooms: this.rooms.snapshot(),
      telegram: clone(this.telegram),
      sends: clone(this.sends),
      cookies: clone(this.cookies),
      credentials: this.credentialList(),
      extension: clone(this.extension),
      pending: [...this.pending.values()].map((p) => clone(p)),
      handedOver: this.handedOver,
    };
  }

  dispose(): void {
    this.disposed = true;
    for (const sim of this.jobs.values()) this.stopTimer(sim);
    this.clearScheduleTimer();
    this.clock.dispose();
  }

  // ───────────── Transport entry point ─────────────

  /** Handle one IPC call. Rejections carry a `CommandError`, like the real backend. */
  async invoke(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
    this.calls.push({ cmd, args: clone(args) });
    if (this.delays.command > 0 && !cmd.startsWith("plugin:")) {
      await this.wait(this.delays.command);
    }
    return this.dispatch(cmd, args ?? {});
  }

  private dispatch(cmd: string, a: Record<string, unknown>): unknown {
    switch (cmd) {
      // deps
      case "deps_report":
        return this.report(Boolean(a.checkLatest));
      case "deps_install":
        return this.installDep(a.id as DepId);
      case "translator_install":
        return this.installForRun(String(a.runId));
      case "separator_install":
        return this.installSeparator(String(a.runId));
      case "deps_cancel":
        this.installing.get(a.id as DepId)?.();
        return null;
      case "deps_remove":
        return this.removeDep(a.id as DepId);
      case "deps_install_recommended":
        return this.installRecommended();
      // jobs
      case "probe":
        return this.probe(String(a.url ?? ""));
      case "enqueue":
        return this.enqueue(a.req as EnqueueRequest);
      case "jobs_list":
        return [...this.jobs.values()]
          .sort((x, y) => x.job.seq - y.job.seq)
          .map((s) => clone(s.job));
      case "job_cancel":
        return this.cancel(a.id as JobId);
      case "jobs_pause":
        return this.pause((a.ids as JobId[] | undefined) ?? []);
      case "job_retry":
        return this.retry(a.id as JobId);
      case "job_remove":
        return this.remove(a.id as JobId);
      case "jobs_clear_finished":
        return this.clearFinished();
      case "jobs_next_seq":
        return this.seq + 1;
      case "queue_schedule":
        return this.setSchedule((a.at as string | null | undefined) ?? null);
      case "queue_schedule_get":
        return this.scheduleString();
      case "jobs_pending":
        return [...this.pending.values()].sort((x, y) => x.seq - y.seq).map((p) => clone(p));
      case "jobs_resume":
        return this.resume((a.ids as JobId[] | undefined) ?? []);
      case "jobs_discard_pending":
        for (const id of (a.ids as JobId[] | undefined) ?? []) this.pending.delete(id);
        return null;
      case "open_item":
        return this.openItem(a.target as OpenTarget);
      case "open_link":
        return this.openLink(String(a.url));
      // history
      case "history_query":
        return this.historyQuery(a.query as HistoryQuery);
      case "history_delete":
        this.history = this.history.filter((h) => h.id !== a.id);
        this.forgetRuns();
        return null;
      case "history_clear":
        this.history = [];
        this.forgetRuns();
        return null;
      case "history_missing":
        return this.history.filter((h) => !h.exists).length;
      case "history_clear_missing":
        this.history = this.history.filter((h) => h.exists);
        this.forgetRuns();
        return null;
      case "history_owned":
        return this.owned(a.videos as MediaRef[]);
      case "files_add": {
        const added = this.addOwn(this.picked ?? [], a.album as number | null);
        return this.picked && added;
      }
      case "files_add_dropped": {
        const files = this.dropped;
        this.dropped = [];
        return this.addOwn(files, a.album as number | null);
      }
      case "files_forget_dropped":
        this.dropped = [];
        return null;
      case "albums_list":
        return this.albumsList();
      case "album_create":
        return this.albumCreate(a.name as string);
      case "album_rename":
        return this.albumRename(a.id as number, a.name as string);
      case "album_delete":
        return this.albumDelete(a.id as number);
      case "album_items_change":
        return this.albumItemsChange(a.change as AlbumItemsChange);
      case "albums_of":
        return this.albumsOf(a.itemIds as number[]);
      // transcripts
      case "transcript_start":
        return this.transcriptStart(a.req as TranscribeRequest);
      case "transcript_resolve":
        return this.transcriptResolve(String(a.runId), a.replace === true);
      case "transcript_cancel":
        this.dropTranscripts((r) => r.runId === a.runId);
        return null;
      case "transcripts_list":
        return clone(this.transcripts);
      // separations
      case "separation_options":
        return this.separationOptions(Number(a.itemId));
      case "separation_start":
        return this.separationStart(a.req as SeparateRequest);
      case "separation_resolve":
        return this.separationResolve(String(a.runId), a.replace === true);
      case "separation_cancel":
        this.dropSeparations((r) => r.runId === a.runId);
        return null;
      case "separations_list":
        return clone(this.separations);
      // telegram
      case "telegram_status":
        return clone(this.telegram);
      case "telegram_look_for_key":
        return this.lookForKey();
      case "telegram_set_key":
        return this.useKey(String(a.key ?? "").trim());
      case "telegram_set_api":
        return this.useApi(String(a.apiId ?? ""), String(a.apiHash ?? ""));
      case "telegram_forget_api":
        if (this.telegramOffFails) throw commandError("unknown", "the keychain is locked");
        this.setTelegram(withApi("off"));
        return clone(this.telegram);
      case "telegram_link":
        return this.telegramLink();
      case "telegram_stop_linking":
        this.stopLinking();
        return null;
      case "telegram_listen":
        return this.telegramListen();
      case "telegram_off":
        if (this.telegramOffFails) throw commandError("unknown", "the keychain is locked");
        return this.telegramOff();
      case "telegram_send":
        return this.telegramSend(Number(a.itemId));
      case "telegram_cancel_send":
        this.dropSends((r) => r.runId === a.runId);
        return null;
      case "telegram_sends":
        return clone(this.sends);
      // settings
      case "settings_get":
        return clone(this.settings);
      case "settings_set":
        return this.setSettings(a.settings as Settings);
      case "take_pending_url": {
        const url = this.pendingUrl;
        this.pendingUrl = null;
        return url;
      }
      // auth
      case "browsers_detect":
        return clone(browsersFixture(this.braveRunning, this.firefoxInstalled)) as BrowserInfo[];
      case "cookies_info":
        return clone(this.cookies);
      case "cookies_clear":
        this.cookies = null;
        return null;
      case "cookies_test":
        return this.cookiesTest(a.source as CookieSource);
      case "credentials_list":
        return this.credentialList();
      case "credentials_set":
        return this.credentialSet(
          String(a.extractor ?? ""),
          String(a.username ?? ""),
          String(a.password ?? ""),
        );
      case "credentials_delete":
        this.credentials.delete(String(a.extractor ?? "").trim());
        return this.credentialList();
      // cookie bridge
      case "extension_status":
        return clone(this.extension);
      case "extension_open_page":
        if (typeof a.store !== "boolean") throw commandError("unknown", "missing store");
        return this.extensionOpenPage((a.browser as Browser | null | undefined) ?? null);
      // diagnostics
      case "diagnostics_export":
        return this.diagnosticsExport();
      // removing ymd
      case "removal_preview":
        return this.removalPreview();
      case "remove_everything":
        if (this.removalFails) throw commandError("unknown", this.removalFails);
        this.handedOver = true;
        return null;
      default:
        if (cmd === "hide_window") {
          this.hideWindow();
          return null;
        }
        if (cmd === "full_screen") {
          this.simulateFullScreen(a.on === true);
          return null;
        }
        if (cmd.startsWith("karaoke_")) return this.karaoke.handle(cmd, a);
        if (cmd === "room" || cmd.startsWith("room_")) return this.rooms.handle(cmd, a);
        if (cmd.startsWith("plugin:")) return this.plugin(cmd, a);
        throw commandError("unknown", `mock backend: unhandled command "${cmd}"`);
    }
  }

  // ───────────── Dependencies ─────────────

  private applyScenario(scenario: DepsScenario): void {
    this.deps.clear();
    for (const id of DEP_ORDER) this.deps.set(id, this.depStatus(id, "missing", null));
    this.jsRuntimesFound = [];
    this.jsRuntime = null;
    const node: JsRuntimeInfo = {
      name: "node",
      path:
        this.platform === "windows" ? "C:\\Program Files\\nodejs\\node.exe" : "/usr/local/bin/node",
      version: "22.11.0",
      managed: false,
    };
    if (scenario === "first-run") return;
    this.deps.set("ytdlp", this.depStatus("ytdlp", "installed", DEP_CATALOG.ytdlp.latest));
    this.deps.set("ffmpeg", this.depStatus("ffmpeg", "installed", DEP_CATALOG.ffmpeg.latest));
    if (scenario === "system-outdated") {
      const sys = this.depStatus("ytdlp", "system", "2026.03.17");
      sys.path = this.platform === "windows" ? "C:\\yt-dlp\\yt-dlp.exe" : "/usr/local/bin/yt-dlp";
      sys.latest = DEP_CATALOG.ytdlp.latest;
      sys.updateAvailable = true;
      this.deps.set("ytdlp", sys);
    }
    if (scenario === "outdated") {
      const old = this.depStatus("ytdlp", "installed", "2025.12.08");
      old.latest = DEP_CATALOG.ytdlp.latest;
      old.updateAvailable = true;
      this.deps.set("ytdlp", old);
    }
    if (scenario === "complete") {
      ["en-es", "es-en"].forEach((pair) => this.languages.add(pair));
      for (const id of ["node", "aria2c", "atomicparsley", ...OWN] as DepId[]) {
        this.deps.set(id, this.depStatus(id, "installed", DEP_CATALOG[id].latest));
      }
      this.setNodeRuntime(true);
    } else {
      this.jsRuntimesFound = [node];
      this.jsRuntime = node;
      this.deps.set("node", this.systemNodeStatus() ?? this.depStatus("node", "missing", null));
    }
  }

  private binDir(): string {
    return this.settings.binDir ?? this.paths.binDir;
  }

  private depCanInstall(id: DepId): boolean {
    if (OWN.includes(id)) return !this.noAddons;
    return !(id === "aria2c" && this.platform !== "windows");
  }

  private depStatus(id: DepId, state: DepStatus["state"], version: string | null): DepStatus {
    const c = DEP_CATALOG[id];
    const installed = state === "installed";
    const canInstall = this.depCanInstall(id);
    const languages = id === "translator" && installed ? [...this.languages].sort() : [];
    const models = languages.length * LANGUAGE_BYTES;
    const best = id === "separator" && installed && this.bestModel ? BEST_BYTES : 0;
    return {
      id,
      level: c.level,
      state,
      version,
      path: installed ? joinPath(this.paths.sep, this.binDir(), c.file + this.paths.exe) : null,
      latest: null,
      updateAvailable: false,
      verified: installed && c.verified,
      canInstall,
      manualHint:
        canInstall || OWN.includes(id)
          ? null
          : this.platform === "macos"
            ? "brew install aria2"
            : "sudo apt install aria2",
      size: OWN.includes(id) ? c.size + models + best : null,
      languages,
      error: null,
    };
  }

  /** The `node` dependency as found on PATH (state `system`), when a system Node exists. */
  private systemNodeStatus(): DepStatus | null {
    const sys = this.jsRuntimesFound.find((r) => r.name === "node" && !r.managed);
    if (!sys) return null;
    return { ...this.depStatus("node", "system", sys.version), path: sys.path };
  }

  private setNodeRuntime(present: boolean): void {
    this.jsRuntimesFound = this.jsRuntimesFound.filter((r) => !(r.name === "node" && r.managed));
    if (present) {
      const node: JsRuntimeInfo = {
        name: "node",
        path: joinPath(this.paths.sep, this.binDir(), "node" + this.paths.exe),
        version: DEP_CATALOG.node.latest.replace(/^v/, ""),
        managed: true,
      };
      this.jsRuntimesFound.unshift(node);
    }
    // Managed copies win over system ones.
    this.jsRuntime = this.jsRuntimesFound[0] ?? null;
  }

  private report(checkLatest: boolean): DepsReport {
    if (checkLatest) {
      for (const d of this.deps.values()) {
        d.latest = DEP_CATALOG[d.id].latest;
        d.updateAvailable =
          (d.state === "installed" || d.state === "system") && d.version !== d.latest;
      }
    }
    return clone({
      binDir: this.binDir(),
      deps: DEP_ORDER.map((id) => this.deps.get(id)!),
      jsRuntime: this.jsRuntime,
      jsRuntimesFound: this.jsRuntimesFound,
    });
  }

  private activeJobs(): number {
    let n = 0;
    for (const s of this.jobs.values()) if (ACTIVE.includes(s.job.stage)) n++;
    return n;
  }

  /** What a run could not go on without can come while others go on: the languages of the
   * translator or the large model of the separator, and the program itself if it is missing. */
  private installDep(id: DepId, run?: { pairs?: string[]; best?: boolean }): Promise<DepsReport> {
    const c = DEP_CATALOG[id];
    if (!c) return Promise.reject(commandError("unknown", `unknown dependency "${String(id)}"`));
    if (this.installing.has(id)) {
      return Promise.reject(commandError("unknown", `${id} is already being installed`));
    }
    const locked = run ? null : this.inUse(id);
    if (locked) return Promise.reject(locked);
    const prev = this.deps.get(id)!;
    const missing = (run?.pairs ?? []).filter((pair) => !this.languages.has(pair));
    const best = run?.best === true && !this.bestModel;
    const there = run !== undefined && prev.state === "installed";
    const models = missing.length * LANGUAGE_BYTES + (best ? BEST_BYTES : 0);
    const size = (there ? 0 : c.size) + models;
    if (!prev.canInstall) {
      return Promise.reject(
        commandError("unknown", prev.manualHint ?? `${id} cannot be installed`),
      );
    }
    this.deps.set(id, { ...prev, state: "installing", error: null });

    const progress = (p: Omit<DepProgress, "id">) => this.emit(EVT_DEPS_PROGRESS, { id, ...p });
    const fails = this.failDeps.has(id);
    const STEPS = 12;
    const STEP_MS = 100;

    return new Promise<DepsReport>((resolve, reject) => {
      let canceled = false;
      this.installing.set(id, () => {
        canceled = true;
        this.installing.delete(id);
        this.deps.set(id, prev);
        progress({ phase: "canceled", received: 0, total: null, message: null });
        const report = this.report(false);
        this.emit(EVT_DEPS_CHANGED, report);
        resolve(report);
      });
      const at = (ms: number, fn: () => void) =>
        this.clock.setTimeout(() => {
          if (!this.disposed && !canceled) fn();
        }, ms);
      progress({ phase: "resolving", received: 0, total: null, message: null });
      for (let i = 1; i <= STEPS; i++) {
        at(i * STEP_MS, () =>
          progress({
            phase: "downloading",
            received: Math.round((size * i) / STEPS),
            total: size,
            message: null,
          }),
        );
      }
      const tVerify = STEPS * STEP_MS + 100;
      at(tVerify, () => {
        if (fails) {
          const detail = `SHA-256 mismatch for ${c.file}: download discarded, existing copy untouched`;
          this.installing.delete(id);
          this.deps.set(
            id,
            prev.state === "installed"
              ? { ...prev, error: detail }
              : { ...prev, state: "error", error: detail },
          );
          progress({ phase: "error", received: size, total: size, message: detail });
          this.emit(EVT_DEPS_CHANGED, this.report(false));
          reject(commandError("unknown", detail));
          return;
        }
        progress({
          phase: "verifying",
          received: size,
          total: size,
          message: c.verified
            ? null
            : "No checksum published; downloaded over HTTPS from the official host",
        });
      });
      if (fails) return;
      const tExtract = tVerify + 300;
      if (c.archive) {
        at(tExtract, () =>
          progress({ phase: "extracting", received: size, total: size, message: null }),
        );
      }
      at(2000, () => {
        this.installing.delete(id);
        missing.forEach((pair) => this.languages.add(pair));
        if (best) this.bestModel = true;
        const next = this.depStatus(id, "installed", c.latest);
        next.latest = c.latest;
        this.deps.set(id, next);
        if (id === "node") this.setNodeRuntime(true);
        progress({ phase: "done", received: size, total: size, message: null });
        const report = this.report(false);
        this.emit(EVT_DEPS_CHANGED, report);
        resolve(report);
      });
    });
  }

  private removeDep(id: DepId): DepsReport {
    if (!DEP_CATALOG[id]) throw commandError("unknown", `unknown dependency "${String(id)}"`);
    if (this.installing.has(id)) throw commandError("unknown", `${id} is being installed`);
    const locked = this.inUse(id);
    if (locked) throw locked;
    if (id === "translator") this.languages.clear();
    if (id === "separator") this.bestModel = false;
    this.deps.set(id, this.depStatus(id, "missing", null));
    if (id === "node") {
      this.setNodeRuntime(false);
      // Like the real backend: a Node.js on PATH shows up again as the system copy.
      const sys = this.systemNodeStatus();
      if (sys) this.deps.set(id, sys);
    }
    const report = this.report(false);
    this.emit(EVT_DEPS_CHANGED, report);
    return report;
  }

  private async installRecommended(): Promise<DepsReport> {
    const wanted = DEP_ORDER.filter((id) => {
      const d = this.deps.get(id)!;
      const want =
        d.level === "required" || (d.level === "recommended" && (id !== "node" || !this.jsRuntime));
      const absent =
        d.state === "missing" ||
        d.state === "error" ||
        (id === "node" && d.state === "system" && !this.jsRuntime);
      return want && absent && d.canInstall;
    });
    for (const id of wanted) await this.installDep(id);
    return this.report(false);
  }

  // ───────────── Probe & jobs ─────────────

  private async probe(url: string): Promise<ProbeResult> {
    const u = url.trim();
    if (this.delays.probe > 0) await this.wait(this.delays.probe);
    if (!/^https?:\/\/\S+\.\S+/i.test(u)) {
      throw commandError("unsupported_url", `ERROR: '${u}' is not a valid URL`);
    }
    const lower = u.toLowerCase();
    for (const r of PROBE_FAILURE_RULES) {
      if (lower.includes(r.match)) throw commandError(r.code, r.detail);
    }
    if (!this.ytdlpUsable()) {
      throw commandError("binary_missing", "yt-dlp is not installed");
    }
    const result = isPlaylistUrl(u) ? probePlaylist(u) : probeVideo(u);
    this.probeCache.set(u, result);
    return clone(result);
  }

  private ytdlpUsable(): boolean {
    const s = this.deps.get("ytdlp")!.state;
    return s === "installed" || s === "system";
  }

  private findPreset(id: string): Preset {
    const p = this.settings.presets.find((x) => x.id === id);
    if (!p) throw commandError("unknown", `unknown preset "${id}"`);
    return p;
  }

  /** Like `JobManager::pause`, but yt-dlp stops at once. */
  private pause(ids: JobId[]): null {
    for (const id of ids) {
      const sim = this.jobs.get(id);
      if (!sim || (sim.job.stage !== "queued" && !ACTIVE.includes(sim.job.stage))) continue;
      this.stopTimer(sim);
      sim.job.stage = "paused";
      sim.job.speed = null;
      sim.job.eta = null;
      this.emitJob(sim);
    }
    this.pump();
    return null;
  }

  /**
   * Like `jobs_resume`: paused downloads go back to the front of the queue, and the ones of a
   * previous session keep their id and number; secret-needing rows are skipped.
   */
  private resume(ids: JobId[]): Job[] {
    const paused = [...this.jobs.values()]
      .filter((s) => ids.includes(s.job.id) && s.job.stage === "paused")
      .sort((a, b) => b.job.seq - a.job.seq);
    for (const sim of paused) {
      sim.job.stage = "queued";
      sim.turn = this.frontTurn--;
      this.emitJob(sim);
    }
    const out = paused.map((s) => clone(s.job)).reverse();
    this.pump();
    const rows = ids
      .map((id) => this.pending.get(id))
      .filter((p): p is PendingJob => p !== undefined && !p.needsSecret && !this.jobs.has(p.id))
      .sort((x, y) => x.seq - y.seq);
    for (const p of rows) {
      this.pending.delete(p.id);
      out.push(
        this.enqueue(
          {
            url: p.url,
            presetId: p.presetId,
            playlistItems: p.playlistItems,
            outputDir: p.outputDir,
            videoPassword: null,
            twofactor: null,
            title: p.title,
            thumbnail: p.thumbnail,
            clip: p.clip ?? null,
            album: p.album ?? null,
          },
          p,
        ),
      );
    }
    return out;
  }

  private enqueue(req: EnqueueRequest, resumed?: PendingJob): Job {
    if (!req || typeof req.url !== "string" || !req.url.trim()) {
      throw commandError("unsupported_url", "empty URL");
    }
    const preset = this.findPreset(req.presetId);
    const clip = req.clip ?? null;
    if (clip) {
      // same rules and messages as `jobs::validate_clip`
      if (req.playlistItems) {
        throw commandError(
          "unknown",
          "a time range can only be downloaded from a single video, not a playlist",
        );
      }
      const finite = Number.isFinite(clip.start) && Number.isFinite(clip.end);
      if (!finite || clip.start < 0 || clip.start >= clip.end) {
        throw commandError(
          "unknown",
          `invalid time range ${clip.start}-${clip.end}: start must be at least 0 and before the end`,
        );
      }
    }
    let album = req.album ?? null;
    if (album && "name" in album) album = { name: readableName(album.name) };
    if (!this.ytdlpUsable()) {
      throw commandError("binary_missing", "yt-dlp is not installed");
    }
    const url = req.url.trim();
    const probed =
      this.probeCache.get(url) ?? (isPlaylistUrl(url) ? probePlaylist(url) : probeVideo(url));
    const outputDir =
      req.outputDir ??
      preset.outputDir ??
      (preset.kind === "audio" ? this.settings.audioDir : this.settings.videoDir);

    let items: SimJob["items"];
    if (probed.kind === "playlist") {
      const entries =
        req.playlistItems && req.playlistItems.length > 0
          ? probed.entries.filter((e) => req.playlistItems!.includes(e.index))
          : probed.entries;
      items = entries.map((e) => ({
        title: e.title ?? `Entry ${e.index}`,
        id: e.id ?? videoIdFor(`${url}#${e.index}`),
        total: this.sizeFor(`${url}#${e.index}`, preset),
      }));
    } else {
      items = [
        { title: probed.title, id: probed.id ?? videoIdFor(url), total: this.sizeFor(url, preset) },
      ];
    }

    const now = new Date(this.clock.now()).toISOString();
    const id =
      resumed?.id ?? `job-${hash(`${url}|${this.seq}|${now}`).toString(16)}-${this.seq + 1}`;
    const seq = resumed ? resumed.seq : this.seq + 1;
    this.seq = Math.max(this.seq, seq);
    const job: Job = {
      id,
      seq,
      url,
      title: req.title ?? probed.title,
      thumbnail: req.thumbnail ?? probed.thumbnail ?? thumbnail(url, preset.kind),
      presetId: preset.id,
      kind: preset.kind,
      stage: "queued",
      progress: 0,
      downloadedBytes: null,
      totalBytes: null,
      speed: null,
      eta: null,
      outputDir,
      filepath: null,
      error: null,
      playlistIndex: probed.kind === "playlist" ? 1 : null,
      playlistCount: probed.kind === "playlist" ? items.length : null,
      createdAt: resumed?.createdAt ?? now,
      finishedAt: null,
      clip: clip ? { ...clip } : null,
      notFiled: false,
      noAlbum: false,
    };
    const lower = url.toLowerCase();
    const rule = FAILURE_RULES.find((r) => lower.includes(r.match));
    const rand = rng(hash(url) ^ this.seed ^ this.seq);
    const sim: SimJob = {
      job,
      req: { ...clone(req), album },
      preset,
      timer: null,
      items,
      itemIdx: 0,
      itemBytes: 0,
      baseSpeed: 3_500_000 + rand() * 6_500_000,
      failure: rule ? { code: rule.code, detail: rule.detail } : null,
      rand,
      turn: this.backTurn++,
    };
    this.jobs.set(id, sim);
    this.emitJob(sim);
    const queued = clone(sim.job);
    this.pump();
    return queued;
  }

  private sizeFor(seed: string, preset: Preset): number {
    const r = rng(hash(seed))();
    if (preset.kind === "audio") return Math.round(3_000_000 + r * 9_000_000);
    const h = preset.video.maxHeight ?? 1080;
    const scale = h >= 1080 ? 1 : h >= 720 ? 0.55 : 0.3;
    return Math.round((25_000_000 + r * 70_000_000) * scale);
  }

  /** Start queued jobs while there are free slots (settings.concurrency). */
  private pump(): void {
    if (this.startAt !== null && this.clock.now() < this.startAt) return;
    let free = this.settings.concurrency - this.activeJobs();
    const queued = [...this.jobs.values()]
      .filter((s) => s.job.stage === "queued")
      .sort((a, b) => a.turn - b.turn);
    for (const sim of queued) {
      if (free <= 0) break;
      free--;
      this.start(sim);
    }
  }

  private start(sim: SimJob): void {
    const j = sim.job;
    j.stage = "downloading";
    // a resumed download goes on from what it has
    if (j.downloadedBytes === null) {
      sim.itemIdx = 0;
      sim.itemBytes = 0;
      j.totalBytes = sim.items[0]?.total ?? null;
      j.downloadedBytes = 0;
      j.progress = 0;
    }
    this.emitJob(sim);
    this.schedule(sim, TICK_MS, () => this.tick(sim));
  }

  private schedule(sim: SimJob, ms: number, fn: () => void): void {
    this.stopTimer(sim);
    sim.timer = this.clock.setTimeout(() => {
      sim.timer = null;
      if (!this.disposed) fn();
    }, ms);
  }

  private stopTimer(sim: SimJob): void {
    if (sim.timer !== null) {
      this.clock.clearTimeout(sim.timer);
      sim.timer = null;
    }
  }

  private tick(sim: SimJob): void {
    const j = sim.job;
    if (j.stage !== "downloading") return;
    if (sim.failure) {
      this.finish(sim, "error", sim.failure);
      return;
    }
    const item = sim.items[sim.itemIdx];
    const cap = this.settings.limitRateMbps;
    const raw = sim.baseSpeed * (0.7 + sim.rand() * 0.6);
    // the real cap applies when the job starts; a live one keeps the simulation simple
    const speed = cap === null ? raw : Math.min(raw, cap * MIB);
    sim.itemBytes = Math.min(item.total, sim.itemBytes + speed * (TICK_MS / 1000));
    const count = sim.items.length;
    j.speed = Math.round(speed);
    j.downloadedBytes = Math.round(sim.itemBytes);
    j.totalBytes = item.total;
    j.eta = Math.max(0, Math.round((item.total - sim.itemBytes) / speed));
    j.progress = Math.min(1, (sim.itemIdx + sim.itemBytes / item.total) / count);
    if (j.playlistCount !== null) j.playlistIndex = sim.itemIdx + 1;

    if (sim.itemBytes >= item.total) {
      if (sim.itemIdx + 1 < count) {
        this.fileItem(sim);
        sim.itemIdx++;
        sim.itemBytes = 0;
        this.emitJob(sim);
        this.schedule(sim, TICK_MS, () => this.tick(sim));
        return;
      }
      j.stage = sim.preset.kind === "audio" ? "postprocessing" : "merging";
      j.progress = 1;
      j.speed = null;
      j.eta = null;
      this.emitJob(sim);
      this.schedule(sim, POST_STAGE_MS, () => this.finish(sim, "done", null));
      return;
    }
    this.emitJob(sim);
    this.schedule(sim, TICK_MS, () => this.tick(sim));
  }

  private extFor(preset: Preset): string {
    if (preset.kind === "audio")
      return preset.audio.format === "best" ? "opus" : preset.audio.format;
    return preset.video.container === "any" ? "mkv" : preset.video.container;
  }

  private finish(sim: SimJob, stage: "done" | "error" | "canceled", error: JobError | null): void {
    this.stopTimer(sim);
    const j = sim.job;
    const now = new Date(this.clock.now()).toISOString();
    j.stage = stage;
    j.error = error;
    j.speed = null;
    j.eta = null;
    j.finishedAt = now;
    if (stage === "done") {
      j.progress = 1;
      this.fileItem(sim);
    }
    this.emitJob(sim);
    this.evictFinished();
    this.pump();
  }

  /** The item being downloaded is saved: it enters the catalog now, not when the job ends. */
  private fileItem(sim: SimJob): void {
    const j = sim.job;
    const it = sim.items[sim.itemIdx];
    const listed = j.playlistCount !== null;
    // a section carries the ` [1.30-2.45]` suffix `ytdlp::args::clip_suffix` adds
    const suffix = j.clip ? clipNameSuffix(j.clip) : "";
    const path = (id: string) => {
      const name = `${safeFileName(it.title)}${id}${suffix}.${this.extFor(sim.preset)}`;
      return joinPath(this.paths.sep, j.outputDir, name);
    };
    // like `jobs::names`: the id stays only when another file has the name
    const taken = this.history.some((h) => h.exists && h.filepath === path(""));
    const filepath = path(taken ? ` [${it.id}]` : "");
    j.filepath = filepath;
    if (this.catalogFull) {
      j.notFiled = true;
      return;
    }
    if (!j.clip) this.videoIds.set(this.nextHistoryId, it.id);
    // one entry per file: the new one goes in the albums of the one it replaces
    const had = this.history.find((h) => h.filepath === filepath)?.albums ?? [];
    const asked = this.placeIn(sim);
    const albums = asked === null || had.includes(asked) ? had : [...had, asked];
    this.history = this.history.filter((h) => h.filepath !== filepath);
    this.history.unshift({
      id: this.nextHistoryId++,
      seq: j.seq,
      presetId: sim.preset.id,
      url: listed ? `https://www.youtube.com/watch?v=${it.id}` : j.url,
      title: it.title,
      filepath,
      kind: j.kind,
      presetName: sim.preset.name,
      size: it.total,
      thumbnail: listed ? thumbnail(it.id, j.kind) : j.thumbnail,
      extractor: siteFor(j.url),
      completedAt: new Date(this.clock.now()).toISOString(),
      exists: true,
      transcript: false,
      albums,
    });
    this.forgetRuns();
  }

  /**
   * The album of what a download saves, like `albums::place`: one that only has a name is made with
   * the first file, and from then on the download remembers which one it is.
   */
  private placeIn(sim: SimJob): number | null {
    const { album } = sim.req;
    if (!album) return null;
    let there: Pick<Album, "id"> | undefined;
    if ("id" in album) {
      there = this.albums.find((a) => a.id === album.id);
    } else {
      there = albumNamed(this.albums, album.name);
      if (!there && this.albums.length < ALBUMS_MAX) there = this.albumCreate(album.name);
      if (!there) sim.job.noAlbum = true;
    }
    sim.req.album = there ? { id: there.id } : null;
    return there?.id ?? null;
  }

  /** Like `JobManager`: keep only the newest MAX_FINISHED_JOBS finished rows in memory. */
  private evictFinished(): void {
    const finished = [...this.jobs.values()]
      .filter((s) => isTerminal(s.job.stage))
      .sort((a, b) => b.job.seq - a.job.seq);
    for (const sim of finished.slice(MAX_FINISHED_JOBS)) {
      this.jobs.delete(sim.job.id);
      this.emit(EVT_JOB_REMOVED, sim.job.id);
    }
  }

  private getJob(id: JobId): SimJob {
    const sim = this.jobs.get(id);
    if (!sim) throw commandError("unknown", `no such job: ${id}`);
    return sim;
  }

  private cancel(id: JobId): null {
    const sim = this.getJob(id);
    if (!isTerminal(sim.job.stage)) this.finish(sim, "canceled", null);
    return null;
  }

  private retry(id: JobId): Job {
    const sim = this.getJob(id);
    if (sim.job.stage !== "error" && sim.job.stage !== "canceled") {
      throw commandError("unknown", "only failed or canceled jobs can be retried");
    }
    Object.assign(sim.job, {
      stage: "queued",
      progress: 0,
      downloadedBytes: null,
      totalBytes: null,
      speed: null,
      eta: null,
      filepath: null,
      error: null,
      finishedAt: null,
      playlistIndex: sim.job.playlistCount !== null ? 1 : null,
      notFiled: false,
      noAlbum: false,
    } satisfies Partial<Job>);
    this.emitJob(sim);
    const queued = clone(sim.job);
    this.pump();
    return queued;
  }

  private remove(id: JobId): null {
    const sim = this.getJob(id);
    if (!isTerminal(sim.job.stage)) {
      throw commandError("unknown", "cancel the job before removing it");
    }
    this.jobs.delete(id);
    this.emit(EVT_JOB_REMOVED, id);
    return null;
  }

  private clearFinished(): JobId[] {
    const ids: JobId[] = [];
    for (const [id, sim] of this.jobs) {
      if (isTerminal(sim.job.stage)) ids.push(id);
    }
    for (const id of ids) {
      this.jobs.delete(id);
      this.emit(EVT_JOB_REMOVED, id);
    }
    return ids;
  }

  private emitJob(sim: SimJob): void {
    this.emit(EVT_JOB_UPDATE, clone(sim.job));
  }

  // ───────────── Scheduled start (mirrors `JobManager::set_start_at`) ─────────────

  private scheduleString(): string | null {
    // RFC 3339 in UTC with whole seconds, like `SecondsFormat::Secs`
    return this.startAt === null
      ? null
      : new Date(this.startAt).toISOString().replace(/\.\d{3}Z$/, "Z");
  }

  private clearScheduleTimer(): void {
    if (this.scheduleTimer !== null) {
      this.clock.clearTimeout(this.scheduleTimer);
      this.scheduleTimer = null;
    }
  }

  private setSchedule(at: string | null): string | null {
    let when: number | null = null;
    if (at !== null && at.trim()) {
      when = Date.parse(at);
      if (Number.isNaN(when)) throw commandError("unknown", `invalid time "${at}"`);
      when = Math.floor(when / 1000) * 1000;
    }
    // an instant that already passed means «start now»
    if (when !== null && when <= this.clock.now()) when = null;
    this.clearScheduleTimer();
    this.startAt = when;
    this.emit(EVT_QUEUE_SCHEDULE, { startAt: this.scheduleString() } satisfies QueueSchedule);
    if (when === null) {
      this.pump();
    } else {
      this.scheduleTimer = this.clock.setTimeout(() => {
        this.scheduleTimer = null;
        if (this.disposed) return;
        this.startAt = null;
        this.emit(EVT_QUEUE_SCHEDULE, { startAt: null } satisfies QueueSchedule);
        this.pump();
      }, when - this.clock.now());
    }
    return this.scheduleString();
  }

  // ───────────── History ─────────────

  private historyQuery(q: Partial<HistoryQuery> | undefined): HistoryPage {
    const search = (q?.search ?? "").trim().toLowerCase();
    const kind = q?.kind ?? null;
    const album = q?.album ?? null;
    const limit = Math.max(0, q?.limit ?? 50);
    const offset = Math.max(0, q?.offset ?? 0);
    const rows = this.history
      .filter((h) => !kind || h.kind === kind)
      .filter((h) => album === null || h.albums.includes(album))
      .filter(
        (h) =>
          !search ||
          (/^\d+$/.test(search) && h.seq === Number(search)) ||
          h.title.toLowerCase().includes(search) ||
          h.url?.toLowerCase().includes(search) ||
          h.filepath.toLowerCase().includes(search),
      )
      .sort((a, b) => b.completedAt.localeCompare(a.completedAt) || b.id - a.id);
    return { items: clone(rows.slice(offset, offset + limit)), total: rows.length };
  }

  private albumsList(): Album[] {
    const newest = [...this.history].sort((a, b) => b.id - a.id);
    return this.albums
      .map(({ id, name }) => {
        const items = newest.filter((h) => h.albums.includes(id));
        const cover = items.find((h) => h.thumbnail)?.thumbnail ?? null;
        return { id, name, count: items.length, cover };
      })
      .sort((a, b) => (a.name.toLowerCase() < b.name.toLowerCase() ? -1 : 1));
  }

  /** Like `AlbumName::new`; `id` is the album that has the name already. */
  private albumName(text: string, id: number | null = null): string {
    const clean = readableName(text);
    const others = this.albums.filter((a) => a.id !== id);
    if (albumNamed(others, clean)) {
      throw commandError("album_name_taken", "another album has that name");
    }
    return clean;
  }

  private albumCreate(text: string): Album {
    const name = this.albumName(text);
    if (this.albums.length >= ALBUMS_MAX) {
      throw commandError("too_many_albums", `there are ${ALBUMS_MAX} albums already`);
    }
    const album = { id: this.nextAlbumId++, name };
    this.albums.push(album);
    return { ...album, count: 0, cover: null };
  }

  private albumOf(id: number): Pick<Album, "id" | "name"> {
    const album = this.albums.find((a) => a.id === id);
    if (!album) throw commandError("album_gone", "the album is no longer there");
    return album;
  }

  private albumRename(id: number, text: string): null {
    const name = this.albumName(text, id);
    this.albumOf(id).name = name;
    return null;
  }

  private albumDelete(id: number): null {
    this.albums = this.albums.filter((a) => a.id !== id);
    for (const h of this.history) h.albums = h.albums.filter((album) => album !== id);
    this.karaoke.albumsChanged();
    return null;
  }

  private albumItemsChange({ itemIds, add, remove }: AlbumItemsChange): null {
    [itemIds, add, remove].forEach(atMost);
    add.forEach((id) => this.albumOf(id));
    for (const h of this.history.filter((item) => itemIds.includes(item.id))) {
      const stays = h.albums.filter((id) => !remove.includes(id) && !add.includes(id));
      h.albums = [...stays, ...add].sort((a, b) => a - b);
    }
    this.karaoke.albumsChanged();
    return null;
  }

  /** Like `History::albums_of`. */
  private albumsOf(itemIds: number[]): ItemAlbums[] {
    atMost(itemIds);
    return itemIds.flatMap((id) => {
      const item = this.history.find((h) => h.id === id);
      return item ? [{ id, albums: [...item.albums] }] : [];
    });
  }

  /** Like `App::add_files`. */
  private addOwn(files: PickedFile[], albumId: number | null): FilesAdded {
    if (!["installed", "system"].includes(this.deps.get("ffmpeg")!.state)) {
      throw commandError("ffmpeg_missing", "FFmpeg is not installed");
    }
    const album = this.albums.some((a) => a.id === albumId) ? albumId : null;
    const added: FilesAdded = { items: [], already: [], refused: [], album };
    const put = (item: HistoryItem) => {
      if (album !== null && !item.albums.includes(album)) item.albums.push(album);
    };
    const now = this.clock.now();
    files.forEach((file, n) => {
      const code = n >= OWN_FILES_MAX ? "too_many_files" : file.refused;
      if (code) {
        added.refused.push({ name: file.name, error: { code, detail: "it was refused" } });
        return;
      }
      const item = ownEntry(file, 0, now, this.platform);
      const there = this.history.find((h) => h.filepath === item.filepath);
      put(there ?? item);
      if (there) added.already.push(clone(there));
      else added.items.push(item);
    });
    // The first one that was chosen is the newest.
    for (const item of [...added.items].reverse()) {
      item.id = this.nextHistoryId++;
      const file = files.find(({ name }) => item.filepath.endsWith(name));
      if ((file?.seconds ?? 0) > SONG_MAX_SECONDS) this.karaoke.setTooLong(item.id);
      this.history.unshift(item);
    }
    if (album !== null && added.already.length > 0) this.karaoke.albumsChanged();
    return clone(added);
  }

  /** Like `History::owned`; the files of the first catalog carry their id, `… [id].ext`. */
  private owned(videos: MediaRef[]): OwnedItem[] {
    const newest = [...this.history].sort((a, b) => b.id - a.id);
    const kinds: MediaKind[] = ["video", "audio"];
    return videos.flatMap(({ id, site }) =>
      kinds.flatMap((kind) => {
        const item = newest.find(
          (h) =>
            h.exists &&
            h.url !== null &&
            h.kind === kind &&
            (!site || h.extractor?.toLowerCase() === site.toLowerCase()) &&
            // a section is not the whole video
            (this.videoIds.get(h.id) === id || h.filepath.includes(`[${id}].`)),
        );
        return item ? [{ videoId: id, item: clone(item) }] : [];
      }),
    );
  }

  // ───────────── Transcripts ─────────────

  /** Why a tool can't be changed now, if it can't. */
  private inUse(id: DepId): CommandError | null {
    if (id === "ytdlp" && this.activeJobs() > 0) {
      return commandError("unknown", "yt-dlp cannot be changed while downloads are running");
    }
    const listens = ["queued", "captions", "audio", "transcribing"];
    const users: Partial<Record<DepId, () => boolean>> = {
      transcriber: () =>
        this.karaoke.working ||
        this.transcripts.some((r) => !r.onlyVideo && listens.includes(r.stage)),
      translator: () =>
        this.transcripts.some(
          (r) => r.translateTo && !r.onlyVideo && [...listens, "translating"].includes(r.stage),
        ),
      separator: () =>
        this.karaoke.working ||
        this.separations.some((r) => ["queued", "audio", "separating"].includes(r.stage)),
      karaoke: () => this.karaoke.working || this.karaoke.singing,
    };
    if (this.deps.get(id)!.state !== "installed" || !users[id]?.()) return null;
    return commandError("unknown", `the ${id} cannot be changed while it is in use`);
  }

  private installForRun(runId: string): Promise<DepsReport> {
    const missing = this.transcripts.find((r) => r.runId === runId)?.missing;
    if (missing) return this.installDep("translator", { pairs: missing.pairs });
    const why = "that file is not waiting for the translator";
    return Promise.reject(commandError("unknown", why));
  }

  /** YouTube has captions for everything and the other sites for nothing. */
  private transcriptStart(req: TranscribeRequest): TranscriptJob {
    const item = this.history.find((h) => h.id === req.itemId);
    if (!item) throw commandError("file_changed", "it is no longer in the catalog");
    const busy = this.transcripts.find((r) => r.itemId === item.id && r.stage !== "error");
    if (busy) return clone(busy);
    // One that only had the video left goes on from there.
    const left = this.transcripts.find((r) => r.itemId === item.id && r.onlyVideo);
    this.transcripts = this.transcripts.filter((r) => r.itemId !== item.id);
    const video = req.video && item.kind === "video";
    const useCaptions = req.useCaptions && item.url !== null;
    const run: TranscriptJob = {
      runId: `run-${this.nextRun++}`,
      itemId: item.id,
      title: item.title,
      stage: "queued",
      progress: null,
      source: useCaptions ? null : "local",
      skipped: null,
      language: req.language,
      translateTo: req.translateTo,
      video,
      onlyVideo:
        video &&
        (req.translateTo === null ? item.transcript : left?.translateTo === req.translateTo),
      missing: null,
      conflicts: [],
      error: null,
    };
    if (!useCaptions) this.withoutCaptions.add(run.runId);
    this.transcripts.push(run);
    this.setTranscript(run, {});
    this.clock.setTimeout(() => {
      if (this.folderReadOnly && run.stage === "queued") {
        const error = commandError("folder_not_writable", "it takes no files");
        this.setTranscript(run, { stage: "error", error });
      }
      this.nextTranscript();
    }, 0);
    return clone(run);
  }

  /** Whether somebody else has the turn. */
  private isBusy(run?: TranscriptJob): boolean {
    const waits = ["queued", "conflict", "error"];
    const works = [...this.transcripts, ...this.separations];
    return works.some((r) => r !== run && !waits.includes(r.stage)) || this.karaoke.busy;
  }

  /** One at a time, in the order they were asked for, the separations after them, and then the
   * songs of Karaoke. */
  private nextTranscript(): void {
    if (this.isBusy()) return;
    const run = this.transcripts.find((r) => r.stage === "queued");
    const item = run && this.history.find((h) => h.id === run.itemId);
    if (!run || !item) {
      const next = this.separations.find((r) => r.stage === "queued");
      if (next) this.separate(next);
      else this.karaoke.start();
      return;
    }
    if (run.onlyVideo) {
      if (!run.translateTo) run.language ??= this.spoken.get(item.id) ?? "es";
      this.burn(run);
      return;
    }
    if (run.translateTo && item.transcript) {
      const language = this.spoken.has(item.id) ? this.spoken.get(item.id)! : "es";
      this.translate(run, item, { language: run.language ?? language });
      return;
    }
    if (this.withoutCaptions.has(run.runId)) {
      this.transcribeHere(run, item, null);
      return;
    }
    this.setTranscript(run, { stage: "captions" });
    this.clock.setTimeout(() => {
      if (run.stage !== "captions" || !this.transcripts.includes(run)) return;
      if (item.extractor !== "youtube") {
        this.transcribeHere(run, item, "no_captions");
      } else {
        this.finishTranscript(run, item, "auto_captions", run.language ?? "es");
      }
    }, TRANSCRIPT_MS);
  }

  /** The transcriber, or why it can't be. It knows every language but Japanese. */
  private transcribeHere(run: TranscriptJob, item: HistoryItem, skipped: ErrorCode | null): void {
    const fail = (code: ErrorCode, detail: string, source: TranscriptJob["source"] = "local") => {
      this.setTranscript(run, { stage: "error", source, skipped, error: { code, detail } });
      this.nextTranscript();
    };
    const transcriber = this.deps.get("transcriber")!;
    const why = "the site has no captions in the spoken language";
    if (!transcriber.canInstall) return fail(skipped ?? "transcribe_failed", why, run.source);
    if (run.language === "ja") {
      return fail("language_unsupported", "the transcriber does not know this language");
    }
    if (transcriber.state !== "installed") {
      return fail("transcriber_missing", skipped ? why : "it is not installed");
    }
    this.setTranscript(run, { stage: "audio", source: "local", skipped });
    const STEPS = 10;
    const step = (n: number) =>
      this.clock.setTimeout(() => {
        if (run.stage === "error" || !this.transcripts.includes(run)) return;
        if (n > STEPS) return this.finishTranscript(run, item, "local", run.language);
        this.setTranscript(run, { stage: "transcribing", progress: n / STEPS });
        step(n + 1);
      }, TRANSCRIBE_STEP_MS);
    step(0);
  }

  /** The translator, or why it can't be: the original is saved all the same. English is what it
   * finds in a text nobody knows the language of. */
  private translate(run: TranscriptJob, item: HistoryItem, found: Partial<TranscriptJob>): void {
    const to = run.translateTo!;
    const fail = (code: ErrorCode, detail: string, missing: TranscriptJob["missing"] = null) => {
      this.keepText(item, run.language);
      const error = { code, detail };
      this.setTranscript(run, { stage: "error", progress: null, missing, error });
      this.nextTranscript();
    };
    const translator = this.deps.get("translator")!;
    const there = translator.state === "installed";
    const from = found.language ?? (there ? "en" : null);
    Object.assign(run, found, { language: from });
    if (from === to) {
      if (!run.video) return fail("same_language", "it is in that language already");
      // The video only needs the text in that language.
      this.saveTranscript(run, {});
      this.nextTranscript();
      return;
    }
    const pairs = (from ? route(from, to) : []).filter((pair) => !this.languages.has(pair));
    if (!there || pairs.length > 0) {
      const size = (there ? 0 : DEP_CATALOG.translator.size) + pairs.length * LANGUAGE_BYTES;
      return fail("translator_missing", "it is not installed", { pairs, size });
    }
    const STEPS = 10;
    const step = (n: number) => {
      this.setTranscript(run, { stage: "translating", progress: n / STEPS });
      this.clock.setTimeout(() => {
        if (run.stage !== "translating" || !this.transcripts.includes(run)) return;
        if (n < STEPS) return step(n + 1);
        const conflicts = this.translations.has(`${item.id}.${to}`) ? this.names(item, to) : [];
        if (conflicts.length > 0) {
          this.setTranscript(run, { stage: "conflict", progress: null, conflicts });
        } else {
          this.saveTranscript(run, {});
        }
        this.nextTranscript();
      }, TRANSLATE_STEP_MS);
    };
    step(0);
  }

  /** The files of a transcript, next to its video. */
  private names(item: HistoryItem, language: string | null): string[] {
    const file = item.filepath.split(this.paths.sep).pop()!;
    const name = file.replace(/\.[^.]+$/, "") + (language ? `.${language}` : "");
    return (item.kind === "video" ? ["srt", "txt"] : ["txt"]).map((ext) => `${name}.${ext}`);
  }

  /** Saves the text, or asks first when the files are there. */
  private finishTranscript(
    run: TranscriptJob,
    item: HistoryItem,
    source: TranscriptSource,
    language: string | null,
  ): void {
    if (run.translateTo) {
      this.translate(run, item, { source, language });
      return;
    }
    if (item.transcript) {
      const conflicts = this.names(item, language);
      this.setTranscript(run, { stage: "conflict", progress: null, source, language, conflicts });
    } else {
      this.saveTranscript(run, { source, language });
    }
    this.nextTranscript();
  }

  private saveTranscript(run: TranscriptJob, found: Partial<TranscriptJob>): void {
    this.setTranscript(run, { ...found, stage: "saving", progress: null, conflicts: [] });
    const item = this.history.find((h) => h.id === run.itemId);
    if (item) this.keepText(item, run.language);
    if (run.translateTo) this.translations.add(`${run.itemId}.${run.translateTo}`);
    if (run.video) this.burn(run);
    else this.setTranscript(run, { stage: "done" });
  }

  /** Puts the captions in the picture, or asks first when there is such a video. */
  private burn(run: TranscriptJob): void {
    const language = run.translateTo ?? run.language;
    const made = `${run.itemId}.${language}`;
    run.onlyVideo = true;
    if (this.captioned.has(made) && !this.videoAgreed.has(run.runId)) {
      const item = this.history.find((h) => h.id === run.itemId)!;
      const conflicts = [this.captionedName(item, language)];
      this.setTranscript(run, { stage: "conflict", progress: null, conflicts });
      this.clock.setTimeout(() => this.nextTranscript(), 0);
      return;
    }
    // After the answer to a question it goes back to the queue.
    if (this.isBusy(run)) {
      this.setTranscript(run, { stage: "queued" });
      return;
    }
    const STEPS = 10;
    const step = (n: number) => {
      this.setTranscript(run, { stage: "burning", progress: n / STEPS });
      this.clock.setTimeout(() => {
        if (run.stage !== "burning" || !this.transcripts.includes(run)) return;
        if (n < STEPS) return step(n + 1);
        this.captioned.add(made);
        this.setTranscript(run, { stage: "done" });
        this.nextTranscript();
      }, BURN_STEP_MS);
    };
    step(0);
  }

  private captionedName(item: HistoryItem, language: string | null): string {
    const file = item.filepath.split(this.paths.sep).pop()!;
    const word = this.settings.language === "en" ? "captions" : "subtítulos";
    return `${file.replace(/\.[^.]+$/, "")} (${[word, language].filter(Boolean).join(" ")}).mp4`;
  }

  private keepText(item: HistoryItem, language: string | null): void {
    if (!item.transcript) this.spoken.set(item.id, language);
    item.transcript = true;
  }

  private transcriptResolve(runId: string, replace: boolean): null {
    const run = this.transcripts.find((r) => r.runId === runId && r.stage === "conflict");
    if (!replace) this.dropTranscripts((r) => r === run);
    else if (run?.onlyVideo) {
      this.videoAgreed.add(run.runId);
      this.setTranscript(run, { stage: "queued", conflicts: [] });
      this.nextTranscript();
    } else if (run) this.saveTranscript(run, {});
    else throw commandError("unknown", "there is nothing to replace");
    return null;
  }

  /** Changes a run and announces it; a finished one leaves the list, like in the backend. */
  private setTranscript(run: TranscriptJob, change: Partial<TranscriptJob>): void {
    Object.assign(run, change);
    if (run.stage === "done" || run.stage === "canceled") {
      this.transcripts = this.transcripts.filter((r) => r !== run);
    }
    this.emit(EVT_TRANSCRIPT_UPDATE, clone(run));
  }

  private dropTranscripts(which: (run: TranscriptJob) => boolean): void {
    for (const run of this.transcripts.filter(which)) {
      this.setTranscript(run, { stage: "canceled" });
    }
    this.clock.setTimeout(() => this.nextTranscript(), 0);
  }

  /** Like `forget_gone` of the transcripts, of the separations and of Telegram. */
  private forgetRuns(): void {
    const gone = (r: { itemId: number }) => !this.history.some((h) => h.id === r.itemId);
    this.dropTranscripts(gone);
    this.dropSeparations(gone);
    this.dropSends(gone);
    this.karaoke.forget();
  }

  // ───────────── Separations ─────────────

  private installSeparator(runId: string): Promise<DepsReport> {
    const run = this.separations.find((r) => r.runId === runId && r.missing !== null);
    if (run) return this.installDep("separator", { best: run.quality === "best" });
    const why = "that file is not waiting for the separator";
    return Promise.reject(commandError("unknown", why));
  }

  private separationOptions(itemId: number): SeparationOptions {
    const item = this.history.find((h) => h.id === itemId);
    if (!item) throw commandError("file_changed", "it is no longer in the catalog");
    const outputs: SeparationOutput[] = ["instrumental", "vocals", "karaoke"];
    const there = this.deps.get("separator")!.state === "installed" && !this.noGraphics;
    return {
      made: outputs.filter((output) => this.separated.has(`${itemId}.${output}`)),
      best: !there ? "unsupported" : this.bestModel ? "ready" : "missing",
      bestSize: BEST_BYTES,
    };
  }

  private separationStart(req: SeparateRequest): SeparationJob {
    const item = this.history.find((h) => h.id === req.itemId);
    if (!item) throw commandError("file_changed", "it is no longer in the catalog");
    if (req.outputs.length === 0) throw commandError("unknown", "there is nothing to save");
    const busy = this.separations.find((r) => r.itemId === item.id && r.stage !== "error");
    if (busy) return clone(busy);
    this.separations = this.separations.filter((r) => r.itemId !== item.id);
    const run: SeparationJob = {
      runId: `run-${this.nextRun++}`,
      itemId: item.id,
      title: item.title,
      outputs: [...req.outputs],
      quality: req.quality,
      stage: "queued",
      progress: null,
      eta: null,
      missing: null,
      conflicts: [],
      error: null,
    };
    this.separations.push(run);
    this.setSeparation(run, {});
    this.clock.setTimeout(() => this.lookFirst(run), 0);
    return clone(run);
  }

  /** What can stop a run is looked at before its turn: what is missing, and the names. */
  private lookFirst(run: SeparationJob): void {
    if (run.stage !== "queued" || !this.separations.includes(run)) return;
    if (this.folderReadOnly) {
      return this.failRun(run, "folder_not_writable", "it takes no files");
    }
    const wanted = run.outputs.map((output) => this.separationName(run.itemId, output));
    const listed = wanted.filter((name) => this.isListed(run.itemId, name));
    if (listed.length > 0) {
      run.conflicts = listed;
      return this.failRun(run, "in_catalog", "a file of the catalog has the name of the result");
    }
    const there = this.deps.get("separator")!.state === "installed";
    const best = run.quality === "best" && !this.bestModel ? BEST_BYTES : 0;
    if (!there || best > 0) {
      run.missing = (there ? 0 : DEP_CATALOG.separator.size) + best;
      return this.failRun(run, "separator_missing", "it is not installed");
    }
    const conflicts = run.outputs.filter((output) => this.separated.has(`${run.itemId}.${output}`));
    if (conflicts.length > 0 && !this.replacing.has(run.runId)) {
      const names = conflicts.map((output) => this.separationName(run.itemId, output));
      this.setSeparation(run, { stage: "conflict", conflicts: names });
    }
    this.nextTranscript();
  }

  /** Whether the file `name`, next to the one of an entry, is of another entry. */
  private isListed(itemId: number, name: string): boolean {
    const { sep } = this.paths;
    const next = this.history
      .find((h) => h.id === itemId)!
      .filepath.split(sep)
      .slice(0, -1);
    const path = [...next, name].join(sep);
    return this.history.some((h) => h.exists && h.filepath === path);
  }

  private separationName(itemId: number, output: SeparationOutput): string {
    const item = this.history.find((h) => h.id === itemId)!;
    const [, name, own] = /^(.*)\.([^.]+)$/.exec(item.filepath.split(this.paths.sep).pop()!)!;
    const called = { instrumental: "instrumental", vocals: "voz", karaoke: "karaoke" }[output];
    const extension = output === "karaoke" || item.kind === "audio" ? own : "m4a";
    return `${name} (${called}).${extension}`;
  }

  private separate(run: SeparationJob): void {
    this.setSeparation(run, { stage: "audio" });
    const STEPS = 10;
    const ms = SEPARATE_STEP_MS[run.quality];
    const step = (n: number) =>
      this.clock.setTimeout(() => {
        if (run.stage === "error" || !this.separations.includes(run)) return;
        if (n > STEPS) {
          this.setSeparation(run, { stage: "saving", progress: null, eta: null });
          run.outputs.forEach((output) => this.separated.add(`${run.itemId}.${output}`));
          this.setSeparation(run, { stage: "done" });
          return this.nextTranscript();
        }
        // As long as a song of four minutes takes.
        const eta = n > 0 ? (STEPS - n) * (ms / 60) : null;
        this.setSeparation(run, { stage: "separating", progress: n / STEPS, eta });
        step(n + 1);
      }, ms);
    step(0);
  }

  private failRun(run: SeparationJob, code: ErrorCode, detail: string): void {
    const error = { code, detail };
    this.setSeparation(run, { stage: "error", progress: null, eta: null, error });
    this.nextTranscript();
  }

  private separationResolve(runId: string, replace: boolean): null {
    const run = this.separations.find((r) => r.runId === runId && r.stage === "conflict");
    if (!replace) {
      this.dropSeparations((r) => r === run);
      return null;
    }
    if (!run) throw commandError("unknown", "there is nothing to replace");
    this.replacing.add(runId);
    this.setSeparation(run, { stage: "queued", conflicts: [] });
    this.clock.setTimeout(() => this.lookFirst(run), 0);
    return null;
  }

  private setSeparation(run: SeparationJob, change: Partial<SeparationJob>): void {
    Object.assign(run, change);
    if (run.stage === "done" || run.stage === "canceled") {
      this.separations = this.separations.filter((r) => r !== run);
    }
    this.emit(EVT_SEPARATION_UPDATE, clone(run));
  }

  private dropSeparations(which: (run: SeparationJob) => boolean): void {
    for (const run of this.separations.filter(which)) {
      this.setSeparation(run, { stage: "canceled" });
    }
    this.clock.setTimeout(() => this.nextTranscript(), 0);
  }

  // ───────────── Telegram ─────────────

  private setTelegram(change: Partial<TelegramStatus>): void {
    this.telegram = { ...this.telegram, ...change };
    this.emit(EVT_TELEGRAM_STATUS, clone(this.telegram));
  }

  private lookForKey(): TelegramStatus {
    const key = this.clipboard?.trim() ?? "";
    if (this.telegram.stage !== "off" || !BOT_KEY.test(key)) return clone(this.telegram);
    // Without asking Telegram again.
    if (key === this.uselessKey?.key) {
      throw commandError(this.uselessKey.code, "Telegram: it did not work");
    }
    return this.useKey(key);
  }

  private useKey(key: string): TelegramStatus {
    if (this.telegram.stage !== "off") return clone(this.telegram);
    if (!BOT_KEY.test(key)) throw commandError("telegram_key", "it is not the key of a bot");
    if (this.telegramRefuses) {
      if (this.telegramRefuses === "telegram_key" || this.telegramRefuses === "telegram_busy") {
        this.uselessKey = { key, code: this.telegramRefuses };
      }
      throw commandError(this.telegramRefuses, "Telegram: it did not work");
    }
    this.uselessKey = null;
    if (this.clipboard?.trim() === key) this.clipboard = null;
    this.setTelegram({ stage: "unlinked", bot: BOT, trouble: null });
    return clone(this.telegram);
  }

  private async useApi(id: string, hash: string): Promise<TelegramStatus> {
    if (this.telegram.stage === "off") throw commandError("telegram_key", "there is no key");
    const isId = /^[0-9]{1,10}$/.test(id.trim()) && Number(id) > 0 && Number(id) < 2 ** 31;
    if (!isId || !/^[0-9a-f]{32}$/i.test(hash.trim())) {
      throw commandError("telegram_api", "they are not the data of an app");
    }
    await this.wait(API_MS);
    if (this.telegramApiFails) {
      throw commandError(this.telegramApiFails, "Telegram: it did not work");
    }
    this.setTelegram(withApi("on"));
    return clone(this.telegram);
  }

  private telegramLink(): TelegramStatus {
    if (this.telegram.stage === "off") throw commandError("telegram_key", "there is no key");
    this.stopLinking();
    const link = `https://t.me/${BOT}?start=${(this.nextRun++).toString(16).padStart(32, "0")}`;
    this.setTelegram({ link, trouble: null });
    this.linkExpires = this.clock.setTimeout(() => this.setTelegram({ link: null }), LINK_MS);
    return clone(this.telegram);
  }

  private stopLinking(): void {
    if (this.linkExpires !== null) this.clock.clearTimeout(this.linkExpires);
    this.linkExpires = null;
    // Why there is no bot any more is still to be read.
    this.setTelegram(this.telegram.link ? { link: null, trouble: null } : {});
  }

  private telegramOff(): TelegramStatus {
    this.stopLinking();
    this.dropSends(() => true);
    this.setTelegram({
      stage: "off",
      bot: null,
      account: null,
      trouble: null,
      chatTrouble: null,
      ...withApi("off"),
    });
    return clone(this.telegram);
  }

  /** Nothing to do while it listens, or while it tries again by itself. */
  private async telegramListen(): Promise<TelegramStatus> {
    const { chatTrouble } = this.telegram;
    if (chatTrouble && chatTrouble !== "telegram_unreachable") {
      await this.wait(LISTEN_MS);
      if (this.telegramListenFails) {
        throw commandError(this.telegramListenFails, "Telegram: it did not work");
      }
      this.setTelegram({ chatTrouble: null });
    }
    return clone(this.telegram);
  }

  /** What the person does in Telegram once ymd opens it. */
  /** The song of a room gets to the catalog. */
  private downloadSong(title: string): number {
    const id = this.nextHistoryId++;
    const now = this.clock.now();
    const entry = songEntry({ title, kind: "audio" }, id, now, this.platform);
    this.history.unshift({ ...entry, seq: ++this.seq });
    return id;
  }

  private openLink(url: string): null {
    if (!/^https?:\/\//i.test(url)) throw commandError("unknown", "only a web page can be opened");
    this.rooms.server.opened(url);
    if (url.startsWith("https://t.me/botfather")) {
      this.clock.setTimeout(() => (this.clipboard = MOCK_BOT_KEY), BOTFATHER_MS);
    }
    this.clock.setTimeout(() => {
      if (url === this.telegram.link) this.pressStart();
    }, START_MS);
    return null;
  }

  private telegramSend(itemId: number): TelegramSend {
    const item = this.history.find((h) => h.id === itemId);
    if (!item) throw commandError("file_changed", "it is no longer in the catalog");
    if (this.telegram.stage !== "on") {
      throw commandError("telegram_key", "there is no account to send it to");
    }
    const busy = this.sends.find((r) => r.itemId === itemId && r.stage !== "error");
    if (busy) return clone(busy);
    this.sends = this.sends.filter((r) => r.itemId !== itemId);
    const { fileLimit, partSize } = this.telegram;
    const size = item.size ?? 0;
    const run: TelegramSend = {
      runId: `run-${this.nextRun++}`,
      itemId,
      title: item.title,
      stage: "queued",
      progress: null,
      parts: size > fileLimit ? Math.ceil(size / partSize) : 1,
      error: null,
    };
    this.sends.push(run);
    this.setSend(run, {});
    this.clock.setTimeout(() => this.nextSend(), 0);
    return clone(run);
  }

  /** One at a time, whatever else is being done. */
  private nextSend(): void {
    if (this.sends.some((r) => r.stage !== "queued" && r.stage !== "error")) return;
    const run = this.sends.find((r) => r.stage === "queued");
    if (!run) return;
    this.setSend(run, { stage: "preparing" });
    const STEPS = 10;
    const step = (n: number) =>
      this.clock.setTimeout(
        () => {
          if (run.stage === "error" || !this.sends.includes(run)) return;
          if (n > STEPS) {
            this.setSend(run, { stage: "done", progress: null });
            return this.nextSend();
          }
          this.setSend(run, { stage: "sending", progress: n / STEPS });
          step(n + 1);
        },
        n === 0 ? SEND_LOOK_MS : SEND_STEP_MS,
      );
    step(0);
  }

  private setSend(run: TelegramSend, change: Partial<TelegramSend>): void {
    Object.assign(run, change);
    if (run.stage === "done" || run.stage === "canceled") {
      this.sends = this.sends.filter((r) => r !== run);
    }
    this.emit(EVT_TELEGRAM_SEND, clone(run));
  }

  private dropSends(which: (run: TelegramSend) => boolean): void {
    for (const run of this.sends.filter(which)) this.setSend(run, { stage: "canceled" });
    this.clock.setTimeout(() => this.nextSend(), 0);
  }

  // ───────────── Settings ─────────────

  /** Like the backend: opens what it knows about, by id, and rejects anything else. */
  private openItem(target: OpenTarget): null {
    const known =
      target.kind === "job"
        ? this.jobs.get(target.id)?.job.stage === "done"
        : target.kind === "history"
          ? this.history.some((h) => h.id === target.id)
          : target.kind === "transcript"
            ? this.history.some((h) => h.id === target.id && h.transcript)
            : target.kind === "separation"
              ? this.separated.has(`${target.id}.${target.output}`)
              : target.kind === "captionedVideo"
                ? this.captioned.has(`${target.id}.${target.language}`)
                : target.kind === "binDir" || target.kind === "dataDir";
    if (!known) throw commandError("unknown", "there is nothing to open for this item");
    return null;
  }

  private setSettings(next: Settings): Settings {
    if (!next || typeof next !== "object") throw commandError("unknown", "invalid settings");
    const before = this.settings.concurrency;
    const hintShown = this.settings.trayHintShown;
    this.settings = sanitizeSettings(next, this.settingsFallback);
    // like `settings::keep_backend_fields`: a stale UI copy never unsets the tray notice
    this.settings.trayHintShown ||= hintShown;
    if (this.settings.concurrency > before) this.pump();
    return clone(this.settings);
  }

  // ───────────── Auth ─────────────

  private profileName(browser: Browser, profile: string | null): string | null {
    const info = browsersFixture(this.braveRunning, this.firefoxInstalled).find(
      (b) => b.browser === browser,
    );
    if (!info) return null;
    if (profile === null) return info.profiles[0]?.name ?? "Default";
    const p = info.profiles.find((x) => x.id === profile || x.name === profile);
    return p ? p.name : null;
  }

  private lockedError(): CommandError {
    return commandError(
      "cookies_locked",
      "ERROR: Could not copy Chrome cookie database. See https://github.com/yt-dlp/yt-dlp/issues/7271 for more info",
    );
  }

  /** Real behaviour on Windows: Chromium browsers use app-bound encryption yt-dlp cannot undo. */
  private decryptError(browser: Browser): CommandError | null {
    if (this.platform !== "windows" || browser === "firefox") return null;
    return commandError(
      "cookies_decrypt",
      "ERROR: Failed to decrypt with DPAPI. See  https://github.com/yt-dlp/yt-dlp/issues/10927  for more info",
    );
  }

  private async cookiesTest(source: CookieSource): Promise<CookieTestResult> {
    if (this.delays.auth > 0) await this.wait(this.delays.auth);
    if (!source || source.kind === "none") return { ok: true, error: null };
    const verdict = { ok: !this.cookiesRefused, error: clone(this.cookiesRefused) };
    if (source.kind === "extension") {
      return this.cookies
        ? verdict
        : { ok: false, error: { code: "unknown", detail: "The extension has not synced yet" } };
    }
    if (this.profileName(source.browser, source.profile) === null) {
      return {
        ok: false,
        error: { code: "unknown", detail: `browser profile not found: ${source.browser}` },
      };
    }
    if (source.browser === "brave" && this.braveRunning) {
      return { ok: false, error: this.lockedError() };
    }
    const decrypt = this.decryptError(source.browser);
    if (decrypt) return { ok: false, error: decrypt };
    return verdict;
  }

  private credentialList(): SiteCredential[] {
    return [...this.credentials.entries()]
      .map(([extractor, v]) => ({ extractor, username: v.username }))
      .sort((a, b) => a.extractor.localeCompare(b.extractor));
  }

  private credentialSet(extractor: string, username: string, password: string): SiteCredential[] {
    const e = extractor.trim();
    const u = username.trim();
    if (!e || !u || !password) {
      throw commandError("unknown", "extractor, username and password are required");
    }
    this.credentials.set(e, { username: u, password });
    return this.credentialList();
  }

  private extensionOpenPage(browser: Browser | null): null {
    // null = launch the default browser by its own executable (Chromium forks such as Arc).
    if (browser === null) {
      if (!this.extension.defaultBrowserName) {
        throw commandError("binary_missing", "could not find the default browser executable");
      }
      return null;
    }
    const target = this.extension.targets.find((t) => t.browser === browser);
    if (!target || !BRIDGE_BROWSERS.includes(browser)) {
      throw commandError("unknown", `extensions page not supported for ${String(browser)}`);
    }
    if (!target.installed) throw commandError("unknown", `${browser} is not installed`);
    return null;
  }

  // ───────────── Diagnostics ─────────────

  /** Path of the zip the real backend would save (`ymd-diagnostico-YYYYMMDD-HHMM.zip`), or
   * null when the save dialog is cancelled. Nothing is written. */
  private diagnosticsExport(): string | null {
    if (this.saveDialogCancels) return null;
    const d = new Date(this.clock.now());
    const pad = (n: number) => String(n).padStart(2, "0");
    const stamp = `${d.getFullYear()}${pad(d.getMonth() + 1)}${pad(d.getDate())}-${pad(d.getHours())}${pad(d.getMinutes())}`;
    return joinPath(this.paths.sep, this.paths.downloads, `ymd-diagnostico-${stamp}.zip`);
  }

  // ───────────── Removing ymd ─────────────

  /** With made-up sizes: nothing is on any disk. */
  private removalPreview(): RemovalPreview {
    const tools = this.report(false).deps.filter((d) => d.state === "installed").length;
    const songs = this.karaoke.snapshot().songs.length;
    return {
      toolsBytes: tools * 131_000_000,
      songsBytes: songs * 35_400_000,
      dataBytes: 9_200_000,
      downloads: this.history.filter((h) => h.exists).length,
      roomServer: this.rooms.snapshot().server.state.kind === "ready",
      telegramBot: this.telegram.bot !== null,
      uninstaller: this.platform === "windows",
    };
  }

  // ───────────── Tauri plugins used by the app ─────────────

  private plugin(cmd: string, a: Record<string, unknown>): unknown {
    switch (cmd) {
      case "plugin:dialog|open": {
        const opts = (a.options ?? {}) as { directory?: boolean; multiple?: boolean };
        const pick = opts.directory
          ? joinPath(this.paths.sep, this.paths.home, "Downloads", "ymd")
          : joinPath(this.paths.sep, this.paths.downloads, "cookies.txt");
        return opts.multiple ? [pick] : pick;
      }
      case "plugin:dialog|save":
        return joinPath(this.paths.sep, this.paths.downloads, "export.txt");
      case "plugin:dialog|message":
      case "plugin:dialog|ask":
      case "plugin:dialog|confirm":
        return true;
      case "plugin:notification|is_permission_granted":
        return true;
      case "plugin:notification|request_permission":
        return "granted";
      case "plugin:os|locale":
        return "es-HN";
      case "plugin:os|hostname":
        return "ana-desktop";
      case "plugin:app|version":
        return "0.2.0";
      case "plugin:app|name":
        return "ymd";
      case "plugin:app|tauri_version":
        return "2.11.0";
      case "plugin:clipboard-manager|read_text":
        // the real plugin rejects when the clipboard holds no text
        if (this.clipboard === null) throw "The clipboard contents were not available";
        return this.clipboard;
      default:
        // opener, notification|notify, window/webview calls, ...: succeed silently.
        return null;
    }
  }

  // ───────────── Plumbing ─────────────

  private emit(event: string, payload: unknown): void {
    this.events.push({ event, payload });
    if (this.events.length > 500) this.events.splice(0, this.events.length - 500);
    this.emitter(event, payload);
  }

  private wait(ms: number): Promise<void> {
    return new Promise((resolve) => this.clock.setTimeout(resolve, ms));
  }
}
