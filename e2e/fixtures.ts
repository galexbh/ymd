// Shared Playwright helpers. Import `test`/`expect` from here instead of @playwright/test.
import { test as base, expect, type Page } from "@playwright/test";

export type Scenario = "first-run" | "ready" | "outdated" | "complete" | "system-outdated";
export type ColorScheme = "light" | "dark";

export interface OpenOptions {
  scenario?: Scenario;
  /** Mock download speed factor (higher = faster jobs). */
  speed?: number;
  /** Brave closed → cookie snapshot/test succeed. */
  braveClosed?: boolean;
  /** Cookie bridge: `none` = registered, nothing synced (default); `synced`; `nobridge`. */
  ext?: "none" | "synced" | "outdated" | "nobridge";
  /** The albums that there are: four, or more than fit in a line. */
  albums?: "none" | "some" | "many";
  /** Karaoke with some songs that are ready. */
  karaoke?: "songs";
  /** The server of the online rooms. */
  rooms?: "none" | "ready" | "outdated";
  /** Cloudflare gives the permission with a button; without it, somebody has to copy one. */
  cloudflare?: "button";
  /** In a room, the others do things by themselves. Without it, only what `mock` tells them. */
  lively?: boolean;
  /** Where the Telegram add-on is. */
  telegram?: "off" | "unlinked" | "on";
  /** Whether its bot has the API of Telegram. */
  api?: "off" | "on" | "refused";
}

/** Open the app in mock mode with a given backend scenario. */
export async function openApp(page: Page, opts: OpenOptions = {}): Promise<void> {
  const params = new URLSearchParams({
    scenario: opts.scenario ?? "ready",
    speed: String(opts.speed ?? 8),
    brave: opts.braveClosed ? "closed" : "open",
    ext: opts.ext ?? "none",
    telegram: opts.telegram ?? "off",
    api: opts.api ?? "off",
    rooms: opts.rooms ?? "none",
    cloudflare: opts.cloudflare ?? "copy",
    people: opts.lively ? "lively" : "quiet",
    albums: opts.albums ?? "none",
    ...(opts.karaoke && { karaoke: opts.karaoke }),
  });
  await page.goto(`/?${params.toString()}`);
  await page.waitForFunction(() => Boolean(window.__YMD_MOCK__));
}

interface OwnFile {
  name: string;
  kind?: string;
  refused?: string;
}
interface Mock {
  simulateWindowClose: () => boolean;
  setPicked: (files: OwnFile[] | null) => void;
  dragFiles: (over?: boolean) => void;
  dropFiles: (files: OwnFile[]) => void;
  snapshot: () => {
    karaoke: { sing: { runId: string }; clean: boolean };
    rooms: { room: { people: { id: number; name: string }[] } };
  };
  karaoke: {
    handle: (command: string, args: object) => unknown;
    setPerson: (person: { sings: string[] }) => void;
    setKeyFails: (code: string | null) => void;
    characters: {
      setGalleryFails: (code: string | null) => void;
      setFault: (fault: string | null, piece?: string) => void;
    };
  };
  rooms: MockRooms;
}
/** What the others do in a room, and what Cloudflare answers: `src/ipc/mock/rooms.ts` says what each
 * one is. */
interface MockRooms {
  server: {
    setFails: (step: string, code: string | null) => void;
    hold: (step: string | null) => void;
    setAccounts: (accounts: { id: string; name: string }[]) => void;
    setKeepsPermission: (keeps: boolean) => void;
  };
  setLively: (lively: boolean) => void;
  setEntryFails: (why: string | null) => void;
  setGetFails: (code: string | null) => void;
  setOrdersFail: (code: string | null) => void;
  knock: (guest?: object) => number;
  unknock: (call: number) => void;
  enter: (guest?: object, copy?: object) => number;
  copy: (id: number, copy: object) => void;
  listens: (id: number, listens: boolean) => void;
  loses: (id: number) => void;
  returns: (id: number) => void;
  leave: (id: number) => void;
  begin: () => void;
  setStuck: (stuck: boolean) => void;
  mutes: (id: number, muted: boolean) => void;
  finish: () => void;
  passes: () => void;
  setLeft: (ms: number) => void;
  setUnheard: (unheard: boolean) => void;
  lose: () => void;
  recover: () => void;
  forgets: () => void;
  finds: (change: object) => void;
  out: (why: string, until?: number | null) => void;
  letIn: () => void;
  hostSong: (title?: string | null, gettable?: boolean) => void;
  hostTurns: (who: number[], difficulty?: string) => void;
  hostStart: () => void;
  hostStop: () => void;
  hostSkip: (turn: number) => void;
}
/** Does something in the backend of the page. */
export const mock = async (page: Page, does: (be: Mock) => void) =>
  page.evaluate(`(${does.toString()})(window.__YMD_MOCK__)`);

/** The name of the focused control if something floats over it; null if it is in sight. */
export const covered = (page: Page): Promise<string | null> =>
  page.evaluate(() => {
    const el = document.activeElement!;
    const main = document.getElementById("main")!;
    if (!main.contains(el) || el === main) return null;
    const { left, top, bottom, width } = el.getBoundingClientRect();
    const over = [top + 2, bottom - 2]
      .map((y) => document.elementFromPoint(left + width / 2, y))
      .some((hit) => !hit || !(el.contains(hit) || hit.contains(el)));
    return over ? (el.getAttribute("aria-label") ?? el.textContent) : null;
  });

/** The chat with the Telegram bot stops for a reason, with the add-on already on. */
export async function troubleChat(page: Page, code: string): Promise<void> {
  await page.evaluate(
    (reason) =>
      (window.__YMD_MOCK__ as { troubleChat: (code: string) => void }).troubleChat(reason),
    code,
  );
}

export const test = base.extend<{ app: { open: (o?: OpenOptions) => Promise<void> } }>({
  app: async ({ page }, use) => {
    await use({ open: (o) => openApp(page, o) });
  },
});

export { expect };

declare global {
  interface Window {
    __YMD_MOCK__?: unknown;
  }
}
