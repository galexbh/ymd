// The stage in a real browser: nobody covers what is read, the turns, and with less motion. Time only
// goes when it is told to, so the stage is never too slow for the computer that runs this.
import type { Page } from "@playwright/test";
import { expect, mock, test } from "./fixtures";

const T0 = new Date("2026-07-14T12:00:00");
const start = (page: Page) => page.getByRole("button", { name: "Empezar", exact: true });
const scene = (page: Page, at: string) =>
  expect(page.getByTestId("stage")).toHaveAttribute("data-scene", at);

/** It opens, and «3, 2, 1». */
async function opens(page: Page) {
  for (const ms of [300, 1800, 200]) await page.clock.runFor(ms);
  await scene(page, "song");
  await expect(page.getByTestId("sing")).toHaveAttribute("data-phase", "playing");
}

/** With the song on, and everything stopped. */
async function sing(
  page: Page,
  app: { open: (o: { karaoke: "songs"; speed: number }) => Promise<void> },
  cast: string[],
  before: () => Promise<void> = async () => {},
) {
  await page.clock.install({ time: T0 });
  await page.addInitScript(
    (names) => localStorage.setItem("ymd.karaokeSinging", JSON.stringify({ cast: names })),
    cast,
  );
  await app.open({ karaoke: "songs", speed: 1 });
  await before();
  await page.clock.runFor(500);
  await page.getByTestId("nav-karaoke").click();
  await page.getByRole("button", { name: /^Taller Kirie/ }).click();
  await expect(page.getByRole("meter")).toBeVisible();
  await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1000);
  await start(page).click();
  await expect(page.getByText("Abriendo la canción")).toBeVisible();
  await opens(page);
}

/** What is seen of a part of the stage, in parts of it. */
async function look(page: Page, [x, y, w, h]: number[]): Promise<string> {
  const box = (await page.getByTestId("stage").boundingBox())!;
  const clip = {
    x: Math.round(box.x + x * box.width),
    y: Math.round(box.y + y * box.height),
    width: Math.round(w * box.width),
    height: Math.round(h * box.height),
  };
  return (await page.screenshot({ clip })).toString("base64");
}
/** Who sings, and those who wait under the notes. */
const LEAD = [0.08, 0.2, 0.22, 0.75];
const WAITING = [0.45, 0.68, 0.45, 0.28];

for (const [width, height, letters] of [
  [880, 560, 1],
  [1180, 760, 1],
  [1920, 1080, 1],
  [1180, 760, 1.5],
]) {
  test(`nobody covers the lyrics or the notes at ${width}×${height}, letters × ${letters}`, async ({
    page,
    app,
  }) => {
    await page.setViewportSize({ width, height });
    await page.addInitScript((size) => {
      document.addEventListener("DOMContentLoaded", () => {
        document.documentElement.style.fontSize = `${size * 100}%`;
      });
    }, letters);
    await sing(page, app, ["Ana", "Luis", "Eva", "Sol"]);
    await page.clock.runFor(4000);
    const stage = (await page.getByTestId("stage").boundingBox())!;
    const notes = (await page.getByTestId("notes").boundingBox())!;
    const line = page.getByTestId("sing-line");
    await expect(line).toBeInViewport({ ratio: 1 });
    await expect(page.getByTestId("sing-next")).toBeInViewport({ ratio: 1 });
    expect(stage.y + stage.height).toBeLessThanOrEqual((await line.boundingBox())!.y);
    // Who sings has their own 30 % at the left, and the notes are whole and in front.
    expect(notes.x).toBeGreaterThanOrEqual(stage.x + 0.3 * stage.width);
    expect(notes.x + notes.width).toBeLessThan(stage.x + stage.width);
    expect(notes.y + notes.height).toBeLessThanOrEqual(stage.y + stage.height);
    expect(notes.height).toBeGreaterThan(100);
    const over = await page.getByTestId("notes").evaluate((el) => {
      const { left, right, top, bottom } = el.getBoundingClientRect();
      return [left + 3, (left + right) / 2, right - 3]
        .flatMap((x) => [top + 3, (top + bottom) / 2, bottom - 3].map((y) => [x, y]))
        .filter(([x, y]) => !el.parentElement!.contains(document.elementFromPoint(x, y))).length;
    });
    expect(over).toBe(0);
    const sideways = () => document.documentElement.scrollWidth - innerWidth;
    expect(await page.evaluate(sideways)).toBeLessThanOrEqual(0);
  });
}

test("those who wait are behind, and in a turn one leaves and another one comes", async ({
  page,
  app,
}) => {
  await sing(page, app, ["Ana", "Luis", "Eva"]);
  await page.clock.runFor(4000);
  // They sway with the music.
  const waiting = await look(page, WAITING);
  await page.clock.runFor(250);
  expect(await look(page, WAITING)).not.toBe(waiting);
  await mock(page, (be) => {
    const { runId } = be.snapshot().karaoke.sing;
    be.karaoke.handle("karaoke_order", { runId, order: { do: "seek", ms: 60_000 } });
  });
  await page.clock.runFor(2300);
  await scene(page, "turn");
  await page.clock.runFor(800);
  const goodbye = await look(page, LEAD);
  // The curtain closes, and Luis comes in front of it.
  await page.clock.runFor(4000);
  expect(await look(page, LEAD)).not.toBe(goodbye);
  await expect(page.getByRole("group", { name: "Le toca a Luis" })).toBeVisible();
  await start(page).click();
  await opens(page);
});

test("with less motion the stage is a picture", async ({ page, app }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await sing(page, app, ["Ana", "Luis"]);
  await mock(page, (be) => be.karaoke.setPerson({ sings: ["perfect"] }));
  await page.clock.runFor(4000);
  const [lead, waiting] = [await look(page, LEAD), await look(page, WAITING)];
  for (const later of [250, 1130, 3000]) {
    await page.clock.runFor(later);
    expect(await look(page, LEAD)).toBe(lead);
    expect(await look(page, WAITING)).toBe(waiting);
  }
  // With eight lines in a row it blooms at once, and it is another picture, as still as the first.
  await page.clock.runFor(36_000);
  const bloomed = await look(page, WAITING);
  expect(bloomed).not.toBe(waiting);
  await page.clock.runFor(1130);
  expect(await look(page, WAITING)).toBe(bloomed);
});

/** As long as a line can be: two of the song in one. */
const LONG = "que la voz se aprende al andar y lo dejo en el agua marchar";

/** What is read is whole and with nothing over it: where each part is. */
const read = (page: Page) =>
  page.getByTestId("sing").evaluate((stage) => {
    const place = (el: Element) => {
      const text = document.createRange();
      text.selectNodeContents(el);
      const { left, top, right, bottom } = text.getBoundingClientRect();
      return { left, top, right, bottom };
    };
    const part = (id: string) => stage.querySelector(`[data-testid=${id}]`)!;
    const band = part("sing-line").closest("[aria-hidden]")!.parentElement!.getBoundingClientRect();
    const words = ["sing-line", "sing-next"].map((id) => part(id));
    const waits = [...part("sing-line").parentElement!.children].filter((el) =>
      el.textContent.startsWith("Entra"),
    );
    const out = [...words, ...waits]
      .map((el) => ({ ...place(el), el }))
      .filter(
        ({ left, top, right, bottom, el }) =>
          left < 0 ||
          right > innerWidth ||
          top < band.top - 1 ||
          bottom > band.bottom + 1 ||
          [left + 2, (left + right) / 2, right - 2].some((x) =>
            [top + 2, bottom - 2].some((y) => {
              const hit = document.elementFromPoint(x, y);
              return !hit || !(el.parentElement!.contains(hit) || hit.contains(el));
            }),
          ),
      )
      .map(({ el }) => el.textContent);
    const [line, next, wait] = [...words, ...waits].map(place);
    const over = wait && wait.bottom > line.top && wait.right > line.left ? ["the wait"] : [];
    const { height, top } = stage.querySelector("footer")!.getBoundingClientRect();
    const notes = part("notes").getBoundingClientRect().toJSON() as DOMRect;
    return { out: [...out, ...over], line, next, notes, foot: { height, top } };
  });

for (const [width, height] of [
  [1280, 720],
  [1920, 1080],
  [3840, 2160],
]) {
  for (const long of [false, true]) {
    test(`in the whole screen nothing covers ${long ? "a long line" : "the lyrics"} at ${width}×${height}`, async ({
      page,
      app,
    }) => {
      await page.setViewportSize({ width, height });
      const lengthen = () =>
        page.evaluate(async (text) => {
          const be = window.__YMD_MOCK__ as {
            snapshot: () => { karaoke: { songs: { itemId: number; title: string }[] } };
            karaoke: { handle: (command: string, args: object) => Promise<unknown> };
          };
          const { songs } = be.snapshot().karaoke;
          const { itemId } = songs.find((one) => one.title.startsWith("Taller Kirie"))!;
          const lines = [4600, 9200].map((begins) => ({ text, start: begins }));
          await be.karaoke.handle("karaoke_save_lyrics", { itemId, lines });
        }, LONG);
      await sing(page, app, ["Ana", "Luis", "Eva", "Sol"], long ? lengthen : undefined);
      const size = () =>
        page.getByTestId("sing-line").evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
      const before = await size();
      await page.keyboard.press("f");
      await page.clock.runFor(100);
      const stage = page.getByTestId("sing");
      const foot = stage.locator("footer");
      await expect(stage).toHaveAttribute("data-whole", "true");
      await expect(page.getByTestId("window-controls")).toBeHidden();
      expect(await size()).toBeGreaterThan(before);
      if (!long) expect((await size()) / width).toBeCloseTo(0.041, 3);
      // «Entra en 4 s» is there too.
      await expect(stage.getByText(/^Entra en/)).toBeVisible();
      await expect(foot).toHaveCSS("opacity", "1");
      const shown = await read(page);
      expect(shown.out).toEqual([]);
      expect(shown.foot.top).toBeGreaterThanOrEqual(shown.next.bottom);
      // The notes are in the stage, over the lyrics, as in the window.
      const scene = (await page.getByTestId("stage").boundingBox())!;
      expect(shown.notes.height).toBeGreaterThan(100);
      expect(shown.notes.bottom).toBeLessThanOrEqual(scene.y + scene.height);
      expect(scene.y + scene.height).toBeLessThanOrEqual(shown.line.top + 1);

      await page.clock.runFor(3100);
      await expect(stage).toHaveAttribute("data-rests", "true");
      await expect(foot).toHaveCSS("opacity", "0");
      await expect(stage).toHaveCSS("cursor", "none");
      const hidden = await read(page);
      expect(hidden).toEqual(shown);

      await page.mouse.move(width / 2, height / 2);
      await page.mouse.move(width / 2 + 5, height / 2);
      await expect(foot).toHaveCSS("opacity", "1");
      await expect(stage).not.toHaveCSS("cursor", "none");
      expect(await read(page)).toEqual(shown);
    });
  }
}

test("the bar of the whole screen comes back for the keyboard, and at once with less motion", async ({
  page,
  app,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await sing(page, app, ["Ana"]);
  const stage = page.getByTestId("sing");
  const foot = stage.locator("footer");
  await page.keyboard.press("F11");
  await page.clock.runFor(3200);
  await expect(foot).toHaveCSS("transition-duration", "0s");
  expect(await foot.evaluate((el) => getComputedStyle(el).opacity)).toBe("0");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: /^Salir$/ })).toBeFocused();
  await page.clock.runFor(10_000);
  expect(await foot.evaluate((el) => getComputedStyle(el).opacity)).toBe("1");
  // To the end of the bar, and what it does.
  const whole = page.getByRole("button", { name: "Salir de pantalla completa" });
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Shift+Tab");
  for (let i = 0; i < 12 && !(await whole.evaluate((el) => el === document.activeElement)); i++) {
    await page.keyboard.press("Tab");
  }
  await expect(whole).toBeFocused();
  await expect(page.getByRole("tooltip").filter({ hasText: "Salir de pantalla" })).toBeVisible();
  await page.keyboard.press("Enter");
  await page.clock.runFor(100);
  await expect(stage).not.toHaveAttribute("data-whole");
  await expect(page.getByTestId("window-controls")).toBeVisible();
  await expect(page.getByRole("button", { name: "Pantalla completa" })).toBeInViewport({
    ratio: 1,
  });
});
