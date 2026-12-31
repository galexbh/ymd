// Static fixture data for the mock backend. Everything is local (no network): thumbnails are
// generated SVG data URIs so they work offline and under the app's CSP (`img-src data:`).
import type {
  BridgeTarget,
  Browser,
  BrowserInfo,
  DepId,
  DepLevel,
  ErrorCode,
  FormatInfo,
  HistoryItem,
  KaraokeFound,
  KaraokeNote,
  KaraokePulse,
  LyricLine,
  LyricsMarks,
  LyricsSource,
  MediaKind,
  PlaylistEntry,
  Preset,
  ProbeResult,
  Settings,
  SingVerdict,
  SongMark,
  SoundDevices,
} from "../types";

// ───────────── Deterministic helpers ─────────────

/** FNV-1a 32-bit hash; stable across runs so fixtures derived from URLs are deterministic. */
export function hash(s: string): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}

/** Small seeded PRNG (mulberry32). Returns floats in [0, 1). */
export function rng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function escapeXml(s: string): string {
  return s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/**
 * 16:9 SVG thumbnail as a data URI. The hue is derived from `seed`; `kind` picks a play
 * triangle or a music note. Fixture data only — not part of the UI's design tokens.
 */
export function thumbnail(seed: string, kind: MediaKind = "video", label?: string): string {
  const h = hash(seed);
  const hue = h % 360;
  const hue2 = (hue + 40 + ((h >>> 9) % 60)) % 360;
  const glyph =
    kind === "audio"
      ? '<path d="M178 58v52a14 14 0 1 1-8-12.6V70l-32 8v40a14 14 0 1 1-8-12.6V66z" fill="white" fill-opacity=".85"/>'
      : '<circle cx="160" cy="90" r="30" fill="black" fill-opacity=".35"/><path d="M151 74l26 16-26 16z" fill="white" fill-opacity=".9"/>';
  const text = label
    ? `<text x="14" y="168" font-family="system-ui,sans-serif" font-size="13" fill="white" fill-opacity=".9">${escapeXml(label.slice(0, 40))}</text>`
    : "";
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180" viewBox="0 0 320 180">` +
    `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">` +
    `<stop offset="0" stop-color="hsl(${hue} 55% 42%)"/><stop offset="1" stop-color="hsl(${hue2} 60% 22%)"/>` +
    `</linearGradient></defs><rect width="320" height="180" fill="url(#g)"/>${glyph}${text}</svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

// ───────────── Paths ─────────────

export type MockPlatform = "windows" | "macos" | "linux";

export interface PlatformPaths {
  home: string;
  sep: string;
  binDir: string;
  videoDir: string;
  audioDir: string;
  downloads: string;
  /** ymd's data dir: history, logs, cookie copy */
  dataDir: string;
  exe: string;
}

export function platformPaths(platform: MockPlatform): PlatformPaths {
  switch (platform) {
    case "windows":
      return {
        home: "C:\\Users\\ana",
        sep: "\\",
        binDir: "C:\\Users\\ana\\AppData\\Local\\ymd\\bin",
        videoDir: "C:\\Users\\ana\\Videos",
        audioDir: "C:\\Users\\ana\\Music",
        downloads: "C:\\Users\\ana\\Downloads",
        dataDir: "C:\\Users\\ana\\AppData\\Roaming\\com.ymd.app",
        exe: ".exe",
      };
    case "macos":
      return {
        home: "/Users/ana",
        sep: "/",
        binDir: "/Users/ana/Library/Application Support/com.ymd.app/bin",
        videoDir: "/Users/ana/Movies",
        audioDir: "/Users/ana/Music",
        downloads: "/Users/ana/Downloads",
        dataDir: "/Users/ana/Library/Application Support/com.ymd.app",
        exe: "",
      };
    case "linux":
      return {
        home: "/home/ana",
        sep: "/",
        binDir: "/home/ana/.local/share/ymd/bin",
        videoDir: "/home/ana/Videos",
        audioDir: "/home/ana/Music",
        downloads: "/home/ana/Downloads",
        dataDir: "/home/ana/.local/share/com.ymd.app",
        exe: "",
      };
  }
}

export function joinPath(sep: string, ...parts: string[]): string {
  return parts.join(sep);
}

/** Replace characters that are illegal in file names on any OS. */
/** ` [1.30-2.45]`: the file name suffix of a section (`ytdlp::args::clip_suffix`). */
export function clipNameSuffix(clip: { start: number; end: number }): string {
  const clock = (seconds: number) => {
    const t = Math.max(0, Math.floor(seconds));
    const h = Math.floor(t / 3600);
    const m = Math.floor((t % 3600) / 60);
    const sec = String(t % 60).padStart(2, "0");
    return h > 0 ? `${h}.${String(m).padStart(2, "0")}.${sec}` : `${m}.${sec}`;
  };
  return ` [${clock(clip.start)}-${clock(clip.end)}]`;
}

export function safeFileName(s: string): string {
  return s.replace(/[\\/:*?"<>|]/g, "_").trim();
}

// ───────────── Presets & settings ─────────────

const DEFAULT_POSTPROCESS = {
  embedThumbnail: true,
  embedMetadata: true,
  embedSubs: false,
  subLangs: "es,en",
  sponsorblockRemove: [] as string[],
  splitArtistTitle: false,
  squareCover: false,
  normalizeVolume: false,
};

function preset(p: Pick<Preset, "id" | "name" | "kind"> & Partial<Preset>): Preset {
  return {
    video: { maxHeight: null, container: "any" },
    audio: { format: "best", quality: "0" },
    postprocess: { ...DEFAULT_POSTPROCESS, sponsorblockRemove: [] },
    outputDir: null,
    builtin: true,
    ...p,
  };
}

/** Mirrors `settings::builtin_presets()`: best, mp4-1080, mp4-720, mp3-320, m4a, audio-original. */
export function builtinPresets(): Preset[] {
  return [
    preset({ id: "best", name: "Best quality", kind: "video" }),
    preset({
      id: "mp4-1080",
      name: "MP4 1080p",
      kind: "video",
      video: { maxHeight: 1080, container: "mp4" },
    }),
    preset({
      id: "mp4-720",
      name: "MP4 720p",
      kind: "video",
      video: { maxHeight: 720, container: "mp4" },
    }),
    preset({
      id: "mp3-320",
      name: "MP3 320 kbps",
      kind: "audio",
      audio: { format: "mp3", quality: "320K" },
    }),
    preset({
      id: "m4a",
      name: "M4A (AAC)",
      kind: "audio",
      audio: { format: "m4a", quality: "0" },
    }),
    preset({
      id: "audio-original",
      name: "Original audio",
      kind: "audio",
      audio: { format: "best", quality: "0" },
    }),
  ];
}

export const DEFAULT_FILENAME_TEMPLATE = "%(title).180B.%(ext)s";

export function defaultSettings(platform: MockPlatform): Settings {
  const p = platformPaths(platform);
  return {
    language: "system",
    theme: { mode: "system", accent: null, density: "comfortable", radius: "soft", fontScale: 1 },
    videoDir: p.videoDir,
    audioDir: p.audioDir,
    askEachTime: false,
    filenameTemplate: DEFAULT_FILENAME_TEMPLATE,
    concurrency: 3,
    binDir: null,
    ytdlpChannel: "nightly",
    autoUpdate: true,
    useDownloadArchive: false,
    useAria2c: false,
    cookies: { kind: "none" },
    presets: builtinPresets(),
    defaultPresetId: "best",
    onboarded: true,
    clipboardWatch: "known",
    closeToTray: true,
    trayHintShown: false,
    limitRateMbps: null,
    notifyDownloads: true,
    network: { proxy: null, ipVersion: "auto", socketTimeoutS: null, retries: null },
  };
}

// ───────────── Dependencies ─────────────

export interface DepCatalogEntry {
  id: DepId;
  level: DepLevel;
  /** File name stem inside binDir. */
  file: string;
  latest: string;
  /** Simulated download size in bytes. */
  size: number;
  /** Raw executables skip the "extracting" phase. */
  archive: boolean;
  /** Source publishes a checksum. */
  verified: boolean;
}

export const DEP_CATALOG: Record<DepId, DepCatalogEntry> = {
  ytdlp: {
    id: "ytdlp",
    level: "required",
    file: "yt-dlp",
    latest: "2026.10.07.234512",
    size: 18_400_000,
    archive: false,
    verified: true,
  },
  ffmpeg: {
    id: "ffmpeg",
    level: "required",
    file: "ffmpeg",
    latest: "n7.1-37-gfd0e3b1",
    size: 92_000_000,
    archive: true,
    verified: true,
  },
  node: {
    id: "node",
    level: "recommended",
    file: "node",
    latest: "v24.21.0",
    size: 32_000_000,
    archive: true,
    verified: true,
  },
  aria2c: {
    id: "aria2c",
    level: "optional",
    file: "aria2c",
    latest: "1.37.0",
    size: 5_200_000,
    archive: true,
    verified: false,
  },
  atomicparsley: {
    id: "atomicparsley",
    level: "optional",
    file: "AtomicParsley",
    latest: "20240608.083822.1ed9031",
    size: 1_100_000,
    archive: true,
    verified: false,
  },
  transcriber: {
    id: "transcriber",
    level: "optional",
    file: "ymd-transcribe",
    latest: "v0.1.1",
    size: 743_500_000,
    archive: true,
    verified: true,
  },
  translator: {
    id: "translator",
    level: "optional",
    file: "ymd-translate",
    latest: "v0.1.1",
    size: 314_000,
    archive: true,
    verified: true,
  },
  separator: {
    id: "separator",
    level: "optional",
    file: "ymd-separate",
    latest: "v0.1.1",
    size: 53_845_362,
    archive: true,
    verified: true,
  },
  karaoke: {
    id: "karaoke",
    level: "optional",
    file: "ymd-karaoke",
    latest: "v0.1.0",
    size: 1_058_331,
    archive: true,
    verified: true,
  },
};

/** Simulated size of each language of the translator. */
export const LANGUAGE_BYTES = 25_000_000;
/** Size of the large model of the separator. */
export const BEST_BYTES = 251_707_680;

export const DEP_ORDER: DepId[] = [
  "ytdlp",
  "ffmpeg",
  "node",
  "aria2c",
  "atomicparsley",
  "transcriber",
  "translator",
  "separator",
  "karaoke",
];

// ───────────── Browsers ─────────────

export function browsersFixture(braveRunning: boolean, firefoxInstalled = true): BrowserInfo[] {
  return [
    {
      browser: "brave",
      profiles: [
        { id: "Default", name: "Personal" },
        { id: "Profile 1", name: "Trabajo" },
      ],
      installed: true,
      running: braveRunning,
    },
    {
      browser: "firefox",
      profiles: firefoxInstalled
        ? [{ id: "Profiles/x8k2m1qa.default-release", name: "default-release" }]
        : [],
      installed: firefoxInstalled,
      running: false,
    },
  ];
}

// ───────────── Cookie bridge (extension) ─────────────

/** Fixed ID derived from the manifest `key` (published in the bridge contract). */
export const EXTENSION_ID = "gicaphbpepkphmeciigjhdpnbcaflfgd";

/** Version of the bundled extension (its manifest.json) in the mock build. */
export const BUNDLED_EXTENSION_VERSION = "1.4.1";

/** Chromium browsers the native-messaging host is registered for, in display order. */
export const BRIDGE_BROWSERS: Browser[] = ["brave", "chrome", "edge"];

/** Bundled "Load unpacked" folder of an installed build. */
export function extensionDirFor(platform: MockPlatform): string {
  switch (platform) {
    case "windows":
      return "C:\\Program Files\\ymd\\resources\\extension";
    case "macos":
      return "/Applications/ymd.app/Contents/Resources/extension";
    case "linux":
      return "/usr/lib/ymd/resources/extension";
  }
}

/** Host manifest ymd maintains for the browsers. */
export function hostManifestFor(platform: MockPlatform): string {
  const p = platformPaths(platform);
  return platform === "windows"
    ? joinPath(
        p.sep,
        p.home,
        "AppData",
        "Roaming",
        "com.ymd.app",
        "native-host",
        "com.ymd.cookies.json",
      )
    : joinPath(p.sep, p.home, ".config", "ymd", "native-host", "com.ymd.cookies.json");
}

/** Brave and Edge are installed (Edge ships with Windows); Chrome is not. */
export function bridgeTargetsFixture(registered: boolean): BridgeTarget[] {
  return BRIDGE_BROWSERS.map((browser) => ({
    browser,
    installed: browser !== "chrome",
    registered,
  }));
}

export const EXTENSION_SYNC_DOMAINS = [".youtube.com", ".google.com", "accounts.google.com"];

// ───────────── Probe ─────────────

const VIDEO_TITLES: { title: string; uploader: string }[] = [
  { title: "Cómo hacer pan de masa madre en casa", uploader: "Cocina con Lucía" },
  { title: "The Art of Minimal Desk Setups", uploader: "Studio Nord" },
  { title: "Tutorial de Rust: ownership explicado fácil", uploader: "Código Claro" },
  { title: "Rainy Lo-Fi Beats to Study To", uploader: "Night Owl Radio" },
  { title: "Volcanes de Centroamérica desde el aire", uploader: "Geo Andes" },
  { title: "Building a Tiny Cabin in the Woods", uploader: "Timber & Thread" },
];

function formatsFor(maxHeight: number): FormatInfo[] {
  const out: FormatInfo[] = [
    {
      formatId: "251",
      ext: "webm",
      height: null,
      fps: null,
      vcodec: "none",
      acodec: "opus",
      abr: 132,
      filesize: 4_800_000,
      note: "medium",
    },
    {
      formatId: "140",
      ext: "m4a",
      height: null,
      fps: null,
      vcodec: "none",
      acodec: "mp4a.40.2",
      abr: 129,
      filesize: 4_700_000,
      note: "medium",
    },
  ];
  const ladder: [number, string, string, number][] = [
    [360, "134", "mp4", 9_000_000],
    [480, "135", "mp4", 14_000_000],
    [720, "136", "mp4", 28_000_000],
    [1080, "137", "mp4", 55_000_000],
    [1440, "400", "mp4", 110_000_000],
    [2160, "401", "mp4", 240_000_000],
  ];
  for (const [height, id, ext, size] of ladder) {
    if (height > maxHeight) break;
    out.push({
      formatId: id,
      ext,
      height,
      fps: height >= 1080 ? 60 : 30,
      vcodec: "avc1.640028",
      acodec: "none",
      abr: null,
      filesize: size,
      note: `${height}p`,
    });
  }
  return out;
}

export function isPlaylistUrl(url: string): boolean {
  return /[?&]list=|\/playlist|\/sets\/|\/album\//i.test(url);
}

export function extractorFor(url: string): string {
  const u = url.toLowerCase();
  if (u.includes("youtube.com") || u.includes("youtu.be")) return "youtube";
  if (u.includes("vimeo.com")) return "vimeo";
  if (u.includes("soundcloud.com")) return "soundcloud";
  if (u.includes("bandcamp.com")) return "Bandcamp";
  return "generic";
}

/** yt-dlp's `extractor_key` for the site: what the catalog keeps. */
export function siteFor(url: string): string {
  const site = extractorFor(url);
  return site[0].toUpperCase() + site.slice(1);
}

export function videoIdFor(url: string): string {
  const m = /[?&]v=([\w-]{6,})|youtu\.be\/([\w-]{6,})/.exec(url);
  if (m) return m[1] ?? m[2];
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
  const r = rng(hash(url));
  let id = "";
  for (let i = 0; i < 11; i++) id += alphabet[Math.floor(r() * alphabet.length)];
  return id;
}

export function probeVideo(url: string): ProbeResult {
  const h = hash(url);
  const pick = VIDEO_TITLES[h % VIDEO_TITLES.length];
  const maxHeight = [720, 1080, 1080, 1440, 2160][h % 5];
  const id = videoIdFor(url);
  return {
    kind: "video",
    url,
    id,
    site: siteFor(url),
    title: pick.title,
    uploader: pick.uploader,
    duration: 120 + (h % 1500),
    thumbnail: thumbnail(url, "video", pick.title),
    extractor: extractorFor(url),
    formats: formatsFor(maxHeight),
    maxHeight,
    entries: [],
  };
}

const PLAYLIST_TRACKS = [
  "Intro (Amanecer)",
  "Calles de Tegucigalpa",
  "Northern Lights",
  "Café a medianoche",
  "Paper Planes",
  "Lluvia en La Ceiba",
  "Slow Motion",
  "Río Ulúa",
  "City of Glass",
  "Brisa del Caribe",
  "Afterglow",
  "Outro (Volver)",
];

export function probePlaylist(url: string): ProbeResult {
  const h = hash(url);
  const listId = `PL${videoIdFor(url + "#list")}${videoIdFor(url + "#list2").slice(0, 5)}`;
  const entries: PlaylistEntry[] = PLAYLIST_TRACKS.map((title, i) => {
    const id = videoIdFor(`${url}#${i}`);
    return {
      index: i + 1,
      id,
      site: siteFor(url),
      title,
      duration: 150 + ((h >>> i) % 160),
      thumbnail: thumbnail(`${url}#${i}`, "video"),
      url: `https://www.youtube.com/watch?v=${id}`,
    };
  });
  return {
    kind: "playlist",
    url,
    id: listId,
    site: `${siteFor(url)}Tab`,
    title: "Mix de estudio — Study Session Vol. 2",
    uploader: "Night Owl Radio",
    duration: entries.reduce((s, e) => s + (e.duration ?? 0), 0),
    thumbnail: thumbnail(url, "video", "Playlist"),
    extractor: extractorFor(url),
    formats: [],
    maxHeight: 1080,
    entries,
  };
}

// ───────────── History seed ─────────────

const HISTORY_SEED: { title: string; kind: MediaKind; extractor: string; preset: string }[] = [
  {
    title: "Cómo hacer pan de masa madre en casa",
    kind: "video",
    extractor: "youtube",
    preset: "MP4 1080p",
  },
  {
    title: "Rainy Lo-Fi Beats to Study To",
    kind: "audio",
    extractor: "youtube",
    preset: "MP3 320 kbps",
  },
  {
    title: "Conferencia: El futuro de la banca digital",
    kind: "video",
    extractor: "youtube",
    preset: "Best quality",
  },
  {
    title: "The Art of Minimal Desk Setups",
    kind: "video",
    extractor: "youtube",
    preset: "MP4 720p",
  },
  {
    title: "Podcast Ep. 42 — Finanzas personales sin estrés",
    kind: "audio",
    extractor: "soundcloud",
    preset: "Original audio",
  },
  {
    title: "Volcanes de Centroamérica desde el aire",
    kind: "video",
    extractor: "vimeo",
    preset: "Best quality",
  },
  {
    title: "Live at the Blue Room (Full Set)",
    kind: "audio",
    extractor: "Bandcamp",
    preset: "MP3 320 kbps",
  },
  {
    title: "Tutorial de Rust: ownership explicado fácil",
    kind: "video",
    extractor: "youtube",
    preset: "MP4 1080p",
  },
  { title: "Morning Jazz Café", kind: "audio", extractor: "youtube", preset: "MP3 320 kbps" },
  {
    title: "Building a Tiny Cabin in the Woods",
    kind: "video",
    extractor: "youtube",
    preset: "MP4 1080p",
  },
  {
    title: "Clase de guitarra: acordes básicos",
    kind: "video",
    extractor: "youtube",
    preset: "MP4 720p",
  },
  {
    title: "Ambient Rain Sounds — 1 Hour",
    kind: "audio",
    extractor: "youtube",
    preset: "Original audio",
  },
  {
    title: "Receta: baleadas hondureñas auténticas",
    kind: "video",
    extractor: "youtube",
    preset: "MP4 1080p",
  },
  {
    title: "TypeScript 6 in 100 Seconds",
    kind: "video",
    extractor: "youtube",
    preset: "Best quality",
  },
  {
    title: "Entrevista con un arquitecto de software",
    kind: "audio",
    extractor: "soundcloud",
    preset: "MP3 320 kbps",
  },
  {
    title: "Drone Footage: Roatán Reef 4K",
    kind: "video",
    extractor: "vimeo",
    preset: "Best quality",
  },
  {
    title: "Canciones de cuna para dormir",
    kind: "audio",
    extractor: "youtube",
    preset: "MP3 320 kbps",
  },
  { title: "How Batteries Actually Work", kind: "video", extractor: "youtube", preset: "MP4 720p" },
  {
    title: "Documental: la ruta del café",
    kind: "video",
    extractor: "youtube",
    preset: "MP4 1080p",
  },
  {
    title: "Synthwave Night Drive Mix",
    kind: "audio",
    extractor: "youtube",
    preset: "Original audio",
  },
  {
    title: "Charla TEDx: Aprender a desaprender",
    kind: "video",
    extractor: "youtube",
    preset: "MP4 720p",
  },
  {
    title: "Field Recording — Cloud Forest at Dawn",
    kind: "audio",
    extractor: "Bandcamp",
    preset: "Original audio",
  },
  {
    title: "Yoga para principiantes (20 min)",
    kind: "video",
    extractor: "youtube",
    preset: "MP4 1080p",
  },
  {
    title: "Keynote Highlights in 12 Minutes",
    kind: "video",
    extractor: "youtube",
    preset: "Best quality",
  },
  {
    title: "Marimba tradicional — en vivo",
    kind: "audio",
    extractor: "youtube",
    preset: "MP3 320 kbps",
  },
];

/** Preset ids of the builtin names used in the seed. */
const PRESET_IDS: Record<string, string> = {
  "Best quality": "best",
  "MP4 1080p": "mp4-1080",
  "MP4 720p": "mp4-720",
  "MP3 320 kbps": "mp3-320",
  "Original audio": "audio-original",
};

/**
 * ~25 realistic history rows, newest first, some with `exists: false` (file moved/deleted).
 * Accession numbers run 1..N oldest to newest.
 */
export function seedHistory(now: number, platform: MockPlatform): HistoryItem[] {
  const p = platformPaths(platform);
  const r = rng(42);
  let t = now - 2 * 3600_000;
  return HISTORY_SEED.map((s, i) => {
    t -= Math.floor((0.3 + r() * 1.4) * 86_400_000);
    const url =
      s.extractor === "youtube"
        ? `https://www.youtube.com/watch?v=${videoIdFor(s.title)}`
        : s.extractor === "vimeo"
          ? `https://vimeo.com/${100000000 + (hash(s.title) % 899999999)}`
          : s.extractor === "soundcloud"
            ? `https://soundcloud.com/demo/${safeFileName(s.title).toLowerCase().replace(/\s+/g, "-")}`
            : `https://artist.bandcamp.com/track/${hash(s.title).toString(36)}`;
    const ext = s.kind === "audio" ? (s.preset.startsWith("MP3") ? "mp3" : "opus") : "mp4";
    const dir = s.kind === "audio" ? p.audioDir : p.videoDir;
    const size =
      s.kind === "audio"
        ? Math.floor(3_000_000 + r() * 120_000_000)
        : Math.floor(25_000_000 + r() * 900_000_000);
    const n = HISTORY_SEED.length - i;
    return {
      id: n,
      seq: n,
      presetId: PRESET_IDS[s.preset] ?? null,
      url,
      title: s.title,
      filepath: joinPath(p.sep, dir, `${safeFileName(s.title)} [${videoIdFor(s.title)}].${ext}`),
      kind: s.kind,
      presetName: s.preset,
      size,
      thumbnail: thumbnail(s.title, s.kind),
      extractor: s.extractor,
      completedAt: new Date(t).toISOString(),
      exists: ![3, 9, 16, 21].includes(i),
      transcript: i === 2,
      albums: [],
    };
  });
}

// ───────────── Karaoke ─────────────

/** Splits a line in words of the same length for each letter. */
export function lyricLine(text: string, start: number, end: number): LyricLine {
  const words = text.split(/\s+/);
  const letter = (end - start) / words.join("").length;
  let at = start;
  return {
    start,
    end,
    sure: true,
    words: words.map((word) => {
      const begin = at;
      at += word.length * letter;
      return { text: word, start: Math.round(begin), end: Math.round(at) };
    }),
  };
}

/** Lyrics made up for the tests: no song has them. */
export const PAPER_NIGHT: LyricLine[] = [
  "Esta noche el papel se despierta",
  "y la luna nos viene a escuchar",
  "doblo un miedo en un barco pequeño",
  "y lo dejo en el agua marchar",
  "Canta conmigo, no importa el error",
  "que la voz se aprende al andar",
  "si una nota se escapa volando",
  "otra nota la vuelve a encontrar",
  "Se abren las flores, se encienden las luces",
  "todo el papel empieza a bailar",
  "canta más alto, que nadie se duerma",
  "hasta que el sol nos venga a apagar",
].map((text, i) => {
  const start = 4600 + i * 4600;
  return { ...lyricLine(text, start, start + 3900), sure: i !== 6 };
});
export const SONG_MS = 62_000;

/** A tune for any lyrics: a note for each word, and one that is only spoken. */
const TUNE = [60, 62, 64, 67, 69, 67, 64, 62, 65, 64, 60, 57];
export function notesFor(lines: LyricLine[]): KaraokeNote[] {
  return lines.flatMap(({ words }, i) =>
    words.map(({ start, end }, j) => ({
      start,
      end,
      pitch: i === 1 && j === 0 ? null : TUNE[(i * 5 + j) % TUNE.length],
    })),
  );
}

/** Two beats a second. The song that is marked by lines has no clear one. */
export function pulseFor(marks: LyricsMarks): KaraokePulse {
  const beats = Array.from({ length: SONG_MS / 500 }, (_, i) => 500 * i);
  const loudness = Array.from({ length: SONG_MS / 100 }, (_, i) => 0.5 + 0.3 * Math.sin(i / 9));
  return { beats: marks === "words" ? beats : null, loudness };
}

/** How each line is sung by who sings well: far from being perfect. */
export const SUNG: SingVerdict[] = ["good", "perfect", "perfect", "almost", "perfect", "good"];

export const SOUND_DEVICES: SoundDevices = {
  microphones: [
    { id: "mic:headset", name: "Micrófono (Audífonos con cable)", default: true },
    { id: "mic:laptop", name: "Micrófono integrado", default: false },
  ],
  outputs: [
    { id: "out:headset", name: "Audífonos con cable", default: true },
    { id: "out:laptop", name: "Parlantes", default: false },
  ],
};

/** What LRCLIB has for any song. */
export const FOUND: KaraokeFound[] = [
  ["Paraguas", "Martes de Lluvia", 0],
  ["Paraguas (en vivo)", "Martes de Lluvia", 41_000],
  ["Paraguas", "Lado B", -8000],
].map(([title, artist, longer], i) => ({
  id: 4100 + i,
  title: String(title),
  artist: String(artist),
  ms: SONG_MS + Number(longer),
  longer: Number(longer),
  likely: longer === 0,
  preview: PAPER_NIGHT.slice(i, i + 2).map((line) => line.words.map((w) => w.text).join(" ")),
}));

export interface SongSeed {
  title: string;
  kind: MediaKind;
  /** null: it is in the catalog, and was not prepared */
  source: LyricsSource | null;
  marks?: LyricsMarks;
  reviewed?: boolean;
  /** its file left the disk */
  gone?: boolean;
  best?: SongMark[];
  /** nobody sings in it: it was already a karaoke */
  voiceless?: boolean;
}

/** Songs that do not exist, for `karaoke: "songs"`; newest first. */
export const SONG_SEED: SongSeed[] = [
  { title: "Martes de Lluvia - Paraguas", kind: "audio", source: null },
  { title: "Dos Manos - Grulla (video oficial)", kind: "video", source: "draft" },
  {
    title: "Taller Kirie - Noche de papel",
    kind: "audio",
    source: "written",
    best: [
      { difficulty: "easy", points: 6420, name: "Luis" },
      { difficulty: "normal", points: 8169, name: "Ana" },
    ],
  },
  { title: "Los de Abril - Cometa roja", kind: "audio", source: "pasted", reviewed: true },
  {
    title: "Gato en Casa - Ventana al sur",
    kind: "audio",
    source: "written",
    marks: "lines",
    reviewed: true,
    voiceless: true,
  },
  { title: "Lado B - Cinta azul", kind: "audio", source: "written", marks: "lines", gone: true },
  {
    title: "Kilómetro Nueve - Camino a la sierra (en vivo en el Teatro de la Estación)",
    kind: "video",
    source: "draft",
    reviewed: true,
  },
];

/** Their catalog entries, over the `count` that there are. */
export function seedSongs(now: number, platform: MockPlatform, count: number): HistoryItem[] {
  return SONG_SEED.map((seed, i) =>
    songEntry(seed, count + SONG_SEED.length - i, now - (i + 1) * 9 * 60_000, platform),
  );
}

/** A file of the person, for the dialog of «Agregar archivos» to bring. */
export interface PickedFile {
  /** with its extension; an audio without `kind` */
  name: string;
  kind?: MediaKind;
  /** what its tags say, instead of its name */
  title?: string;
  /** how long it is */
  seconds?: number;
  /** why it is not added */
  refused?: ErrorCode;
}

/** The catalog entry `id` of a file of the person: no site has it. */
export function ownEntry(
  { name, kind = "audio", title }: PickedFile,
  id: number,
  when: number,
  platform: MockPlatform,
): HistoryItem {
  const p = platformPaths(platform);
  return {
    id,
    seq: null,
    presetId: null,
    url: null,
    title: title ?? name.replace(/\.[^.]+$/, ""),
    filepath: joinPath(p.sep, kind === "audio" ? p.audioDir : p.videoDir, name),
    kind,
    presetName: "",
    size: kind === "audio" ? 9_400_000 : 38_000_000,
    thumbnail: null,
    extractor: null,
    completedAt: new Date(when).toISOString(),
    exists: true,
    transcript: false,
    albums: [],
  };
}

/** What the dialog brings when nobody says otherwise. */
export const PICKED: PickedFile[] = [
  { name: "Ensayo de la banda.mp3" },
  { name: "Cumpleaños de Ana.mp4", kind: "video" },
];

/** Files of the person. One has the name of the voice of another. */
export function seedOwnFiles(now: number, platform: MockPlatform, count: number): HistoryItem[] {
  const [song, video] = PICKED;
  const files = [video, song, { name: "Ensayo de la banda (voz).mp3" }];
  return files.map((file, i) =>
    ownEntry(file, count + files.length - i, now - (i + 1) * 60_000, platform),
  );
}

/** The albums of `albums: "some"`, and what is in each one: titles of the catalog. One that is not
 * there is left out, as the files of the person without `ownFiles`. */
export const ALBUM_SEED: { name: string; titles: string[] }[] = [
  {
    name: "Para cantar",
    titles: [
      "Rainy Lo-Fi Beats to Study To",
      "Live at the Blue Room (Full Set)",
      "Morning Jazz Café",
      "Canciones de cuna para dormir",
      "Synthwave Night Drive Mix",
      "Marimba tradicional — en vivo",
      // Those of `SONG_SEED`, with `karaoke: "songs"`.
      "Taller Kirie - Noche de papel",
      "Los de Abril - Cometa roja",
      "Lado B - Cinta azul",
      "Kilómetro Nueve - Camino a la sierra (en vivo en el Teatro de la Estación)",
    ],
  },
  {
    name: "Documentales",
    titles: [
      "Conferencia: El futuro de la banca digital",
      "Volcanes de Centroamérica desde el aire",
      "Building a Tiny Cabin in the Woods",
      "Drone Footage: Roatán Reef 4K",
      "Documental: la ruta del café",
    ],
  },
  {
    name: "Curso de cocina",
    titles: ["Cómo hacer pan de masa madre en casa", "Receta: baleadas hondureñas auténticas"],
  },
  { name: "Familia", titles: ["Cumpleaños de Ana", "Gato en Casa - Ventana al sur"] },
];

/** With `albums: "many"` there are these too: more than fit in the strip. */
export const MORE_ALBUMS = [
  "Árboles y jardín",
  "Boda de Ana y Luis",
  "Charlas",
  "Ejercicio",
  "Inglés",
  "Los viajes de la familia por Centroamérica en bicicleta",
  "Música para trabajar",
  "Programación",
  "Recetas",
  "Zumba",
];

/** The catalog entry `n` of a song that was downloaded then. */
export function songEntry(
  { title, kind, gone }: Pick<SongSeed, "title" | "kind" | "gone">,
  n: number,
  when: number,
  platform: MockPlatform,
): HistoryItem {
  const p = platformPaths(platform);
  const [preset, ext] = kind === "audio" ? ["MP3 320 kbps", "mp3"] : ["MP4 1080p", "mp4"];
  const dir = kind === "audio" ? p.audioDir : p.videoDir;
  const id = videoIdFor(title);
  return {
    id: n,
    seq: n,
    presetId: PRESET_IDS[preset],
    url: `https://www.youtube.com/watch?v=${id}`,
    title,
    filepath: joinPath(p.sep, dir, `${safeFileName(title)} [${id}].${ext}`),
    kind,
    presetName: preset,
    size: kind === "audio" ? 9_400_000 : 88_000_000,
    thumbnail: thumbnail(title, kind),
    extractor: "youtube",
    completedAt: new Date(when).toISOString(),
    exists: !gone,
    transcript: false,
    albums: [],
  };
}
