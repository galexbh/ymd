// Browser-only dev mode (`pnpm dev:mock` = `vite --mode mock`). Imported first thing from
// `src/main.tsx`; in any other mode `vite.config.ts` says that nothing of this folder does anything
// by being loaded, and all of it stays out of the window. `scripts/check-dist.mjs` checks it.
//
// Pick a scenario with `?scenario=first-run|ready|outdated|complete` (remembered in
// localStorage), speed with `?speed=4`, Brave state with `?brave=closed`, and the cookie bridge
// with `?ext=synced|outdated|none|nobridge` (default `none`: bridge registered, nothing synced
// yet; `outdated`: synced by an extension older than the bundled one).
// `?platform=windows|macos|linux` picks the system it pretends to run on (default `windows`).
// `?clipboard=<text>` seeds the simulated clipboard; it is read from the URL only and never
// remembered, like real clipboard contents.
// `?theme=light|dark` and `?lang=es|en` start with those settings instead of the system's; the demo
// of the website uses them. Read from the URL only.
// `?karaoke=songs` starts with the add-on installed and some songs that are ready.
// `?own=files` puts in the catalog some files of the person, without a link.
// `?albums=some|many` starts with some albums, or with more than fit in a line.
// `?rooms=ready|outdated` starts with a server for the online rooms (default `none`), and
// `?cloudflare=button` with a ymd that Cloudflare knows, so nobody has to copy a permission. In a
// room the others do things by themselves; with `?people=quiet`, only what they are told.
// `?telegram=off|unlinked|on` picks where Telegram is (default `off`), and `?api=on|refused`
// whether its bot has the API.
// The live backend is available in devtools as `window.__YMD_MOCK__`.
import {
  installMockBackend,
  type DepsScenario,
  type MockBackend,
  type MockExtensionOptions,
  type MockPlatform,
} from "./index";
import { DEFAULT_THEME } from "../../theme/applyTheme";
import type { Language, TelegramApi, TelegramStage, ThemeMode } from "../types";
import { BUNDLED_EXTENSION_VERSION, EXTENSION_SYNC_DOMAINS } from "./fixtures";

declare global {
  interface Window {
    __YMD_MOCK__?: MockBackend;
  }
}

const PLATFORMS: MockPlatform[] = ["windows", "macos", "linux"];
const SCENARIOS: DepsScenario[] = ["first-run", "ready", "outdated", "complete", "system-outdated"];

const THEMES: ThemeMode[] = ["light", "dark"];
const LANGUAGES: Language[] = ["es", "en"];
const TELEGRAM: TelegramStage[] = ["off", "unlinked", "on"];
const SERVERS = ["none", "ready", "outdated"] as const;
const ALBUMS = ["none", "some", "many"] as const;
const API: TelegramApi[] = ["off", "on", "refused"];

function readParam(name: string): string | null {
  const fromUrl = new URLSearchParams(window.location.search).get(name);
  try {
    if (fromUrl !== null) window.localStorage.setItem(`ymd-mock:${name}`, fromUrl);
    return fromUrl ?? window.localStorage.getItem(`ymd-mock:${name}`);
  } catch {
    return fromUrl;
  }
}

/** `?ext=` → cookie bridge state for dev. */
export function extensionFromParam(value: string | null, now: number): MockExtensionOptions {
  if (value === "nobridge") return { registered: false, lastSync: null };
  if (value === "synced" || value === "outdated") {
    return {
      registered: true,
      lastSync: {
        at: new Date(now - 4 * 60_000).toISOString(),
        browser: "brave",
        cookieCount: 42,
        domains: EXTENSION_SYNC_DOMAINS,
        signedIn: ["youtube.com"],
        extensionVersion: value === "outdated" ? "1.4.0" : BUNDLED_EXTENSION_VERSION,
        fromStore: false,
      },
    };
  }
  return { registered: true, lastSync: null };
}

export function bootMock(): MockBackend {
  const s = readParam("scenario");
  const scenario = SCENARIOS.includes(s as DepsScenario) ? (s as DepsScenario) : "ready";
  const platform = PLATFORMS.find((p) => p === readParam("platform"));
  const speed = Number(readParam("speed") ?? "1");
  const url = new URLSearchParams(window.location.search);
  const mode = THEMES.find((m) => m === url.get("theme")) ?? "system";
  const language = LANGUAGES.find((l) => l === url.get("lang")) ?? "system";
  const backend = installMockBackend({
    scenario,
    platform,
    speed: Number.isFinite(speed) && speed > 0 ? speed : 1,
    braveRunning: readParam("brave") !== "closed",
    firefoxInstalled: readParam("firefox") !== "missing",
    delays: { command: 40, probe: 900, auth: 700 },
    clipboard: url.get("clipboard"),
    karaoke: readParam("karaoke") === "songs" ? "songs" : "empty",
    ownFiles: readParam("own") === "files",
    albums: ALBUMS.find((albums) => albums === readParam("albums")),
    rooms: {
      server: SERVERS.find((server) => server === readParam("rooms")),
      signsIn: readParam("cloudflare") === "button",
      lively: readParam("people") !== "quiet",
    },
    telegram: TELEGRAM.find((stage) => stage === readParam("telegram")),
    telegramApi: API.find((api) => api === readParam("api")),
    settings: { language, theme: { ...DEFAULT_THEME, mode } },
    extension: extensionFromParam(readParam("ext"), Date.now()),
  });
  window.__YMD_MOCK__ = backend;
  console.info(
    `[ymd] mock backend active — scenario "${scenario}". Switch with ?scenario=${SCENARIOS.join("|")}`,
  );
  return backend;
}

if (import.meta.env.MODE === "mock") bootMock();
