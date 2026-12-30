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
  /** Karaoke with some songs that are ready. */
  karaoke?: "songs";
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
    ...(opts.karaoke && { karaoke: opts.karaoke }),
  });
  await page.goto(`/?${params.toString()}`);
  await page.waitForFunction(() => Boolean(window.__YMD_MOCK__));
}

interface Mock {
  snapshot: () => { karaoke: { sing: { runId: string } } };
  karaoke: {
    handle: (command: string, args: object) => unknown;
    setPerson: (person: { sings: string[] }) => void;
    characters: {
      setGalleryFails: (code: string | null) => void;
      setFault: (fault: string | null, piece?: string) => void;
    };
  };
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
