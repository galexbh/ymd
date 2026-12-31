// The key of a song in a real browser: with the keyboard alone, and the room that it takes in the bar
// while singing.
import type { Locator, Page } from "@playwright/test";
import { expect, mock, test } from "./fixtures";

const LANGUAGES = {
  es: {
    name: "Español",
    start: "Empezar",
    lower: "Bajar el tono",
    higher: "Subir el tono",
    later: "Atrasar la letra",
    lag: "0,25 s después",
    whole: "Pantalla completa",
  },
  en: {
    name: "English",
    start: "Start",
    lower: "Lower the key",
    higher: "Raise the key",
    later: "Show the lyrics later",
    lag: "0.25 s later",
    whole: "Full screen",
  },
} as const;
type Language = keyof typeof LANGUAGES;

const tone = (page: Page) => page.getByTestId("song-key");
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const choose = async (page: Page, title: RegExp) => {
  await page.getByTestId("nav-karaoke").click();
  await page.getByRole("button", { name: title }).click();
};
const saved = (page: Page): Promise<number> =>
  page.evaluate(() => {
    const be = window.__YMD_MOCK__ as {
      snapshot: () => { karaoke: { songs: { title: string; key: number }[] } };
    };
    const { songs } = be.snapshot().karaoke;
    return songs.find((song) => song.title.startsWith("Taller Kirie"))!.key;
  });

test("the key is chosen with the keyboard, and the space bar still stops the song", async ({
  page,
  app,
}) => {
  await app.open({ karaoke: "songs", speed: 1 });
  await choose(page, /^Taller Kirie/);
  const higher = button(page, "Subir el tono");
  await higher.focus();
  for (let i = 0; i < 8; i++) await page.keyboard.press("Enter");
  // At the end of the range it is still there, for whoever comes back a semitone.
  await expect(higher).toBeFocused();
  await expect(higher).toHaveAttribute("aria-disabled", "true");
  await expect(tone(page)).toHaveText(/6 semitonos más alto/);
  await page.keyboard.press("Shift+Tab");
  await expect(button(page, "Bajar el tono")).toBeFocused();
  for (let i = 0; i < 7; i++) await page.keyboard.press("Space");
  await expect(tone(page)).toHaveText(/^−1/);
  await expect.poll(() => saved(page)).toBe(-1);

  await button(page, "Empezar").click();
  const sing = page.getByTestId("sing");
  await expect(sing).toHaveAttribute("data-phase", "playing");
  await expect(tone(page)).toHaveText(/^−1/);
  await button(page, "Bajar el tono").click();
  await expect(tone(page)).toHaveText(/^−2/);
  await expect(sing).toHaveAttribute("data-phase", "playing");
  await page.keyboard.press("Space");
  await expect(sing).toHaveAttribute("data-phase", "paused");
  await expect(tone(page)).toHaveText(/^−2/);
  // Also in pause, and with the keyboard.
  await button(page, "Subir el tono").press("Enter");
  await expect(tone(page)).toHaveText(/^−1/);
  await expect(sing).toHaveAttribute("data-phase", "paused");
  await expect.poll(() => saved(page)).toBe(-1);
});

/** In how many lines what is in the bar is. */
const linesOf = (bar: Locator) =>
  bar.evaluate((foot) => {
    const inside = (one: Element): Element[] =>
      getComputedStyle(one).display === "contents" || one.querySelector(":scope > [role=group]")
        ? [...one.children].flatMap(inside)
        : [one];
    const parts = [...foot.children].flatMap(inside);
    const boxes = parts.map((one) => one.getBoundingClientRect()).filter((box) => box.width > 0);
    const lines: { top: number; bottom: number }[] = [];
    for (const { top, bottom } of boxes.sort((a, b) => a.top - b.top)) {
      const last = lines[lines.length - 1];
      if (last && top < last.bottom) last.bottom = Math.max(last.bottom, bottom);
      else lines.push({ top, bottom });
    }
    return lines.length;
  });

for (const language of ["es", "en"] as Language[]) {
  const text = LANGUAGES[language];
  for (const [width, height, lines] of [
    [880, 560, 2],
    [1180, 760, 1],
    [1920, 1080, 1],
  ]) {
    test(`the bar while singing fits at ${width}×${height} — ${language}`, async ({
      page,
      app,
    }) => {
      await page.setViewportSize({ width, height });
      await page.emulateMedia({ reducedMotion: "reduce" });
      await app.open({ karaoke: "songs", speed: 1 });
      await page.getByTestId("nav-settings").click();
      await page.getByTestId("settings-tab-language").click();
      await page.getByRole("radio", { name: text.name }).check();
      await choose(page, /^Taller Kirie/);
      await expect(page.getByRole("meter")).toBeVisible();
      await button(page, text.start).click();
      const sing = page.getByTestId("sing");
      await expect(sing).toHaveAttribute("data-phase", "playing");
      const bar = sing.locator("footer");
      const fits = async () => {
        expect(await linesOf(bar)).toBe(lines);
        const sideways = await bar.evaluate((foot) =>
          Math.max(
            foot.scrollWidth - foot.clientWidth,
            document.documentElement.scrollWidth - window.innerWidth,
          ),
        );
        expect(sideways).toBeLessThanOrEqual(0);
        for (const name of [text.lower, text.higher, text.later, text.whole]) {
          await expect(button(page, name)).toBeInViewport({ ratio: 1 });
        }
      };
      // The longest of both.
      for (let i = 0; i < 5; i++) await button(page, text.later).click();
      await expect(page.getByTestId("sing-lag")).toHaveText(text.lag);
      await expect(tone(page)).toHaveText("Original");
      await fits();
      // Nothing moves when it is another one.
      const before = await bar.boundingBox();
      const at = await button(page, text.higher).boundingBox();
      await button(page, text.lower).click();
      await expect(tone(page)).toHaveText(/^−1/);
      expect(await button(page, text.higher).boundingBox()).toEqual(at);
      expect(await bar.boundingBox()).toEqual(before);
      await fits();
      await expect(page.getByTestId("sing-line")).toBeInViewport({ ratio: 1 });
      // As wide as the letters of some Linux are.
      await page.evaluate(() =>
        document.documentElement.style.setProperty("--font-sans", 'Verdana, "DejaVu Sans"'),
      );
      await fits();
    });
  }

  test(`with the largest letters the bar is in two lines — ${language}`, async ({ page, app }) => {
    await page.setViewportSize({ width: 1180, height: 760 });
    await app.open({ karaoke: "songs", speed: 1 });
    await page.getByTestId("nav-settings").click();
    await page.getByTestId("settings-tab-language").click();
    await page.getByRole("radio", { name: text.name }).check();
    await choose(page, /^Taller Kirie/);
    await button(page, text.start).click();
    await expect(page.getByTestId("sing")).toHaveAttribute("data-phase", "playing");
    await page.evaluate(() => {
      const { style } = document.documentElement;
      style.setProperty("--font-sans", 'Verdana, "DejaVu Sans"');
      style.setProperty("--font-scale", "1.25");
    });
    const bar = page.getByTestId("sing").locator("footer");
    expect(await linesOf(bar)).toBe(2);
    // The last button is not left alone below.
    const [last, higher] = [button(page, text.whole), button(page, text.higher)];
    const boxes = await Promise.all([last, higher].map((one) => one.boundingBox()));
    expect(Math.abs(boxes[0]!.y - boxes[1]!.y)).toBeLessThan(10);
    await expect(last).toBeInViewport({ ratio: 1 });
  });
}

test("a key that can't be saved is said over the song, and not over the bar", async ({
  page,
  app,
}) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await app.open({ karaoke: "songs", speed: 1 });
  await choose(page, /^Taller Kirie/);
  await button(page, "Empezar").click();
  await expect(page.getByTestId("sing")).toHaveAttribute("data-phase", "playing");
  await mock(page, (be) => be.karaoke.setKeyFails("unknown"));
  await button(page, "Bajar el tono").click();
  await expect(tone(page)).toHaveText("Original");
  const told = page.getByText("No se guardó el tono");
  await expect(told).toBeInViewport({ ratio: 1 });
  const bar = (await page.getByTestId("sing").locator("footer").boundingBox())!;
  const box = (await told.boundingBox())!;
  expect(box.y + box.height).toBeLessThan(bar.y);
  await expect(page.getByTestId("sing")).toHaveAttribute("data-phase", "playing");
});
