// Layout across window sizes: data screens use the whole width and no list scrolls sideways
// (hidden tooltips once pushed a phantom horizontal scrollbar onto the ledger).
import type { Page } from "@playwright/test";
import { covered, expect, test } from "./fixtures";

const T0 = new Date("2026-10-08T15:00:00Z");
const WIDTHS = [880, 1280, 1600, 1920, 2560];

async function busyLedger(page: Page) {
  await page.getByRole("radio", { name: "Audio" }).click();
  for (const id of ["lofiAudio01", "lofiAudio02", "lofiAudio03"]) {
    const input = page.getByTestId("home-url-input");
    await input.fill(`https://www.youtube.com/watch?v=${id}`);
    await input.press("Enter");
    await page.clock.runFor(1100);
  }
  await page.clock.runFor(8000);
}

for (const width of WIDTHS) {
  test(`lists never scroll sideways and fill the window at ${width}px`, async ({ page, app }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready", speed: 1 });
    await page.clock.runFor(500);
    await busyLedger(page);

    // the downloads are cards; the catalog is the widest table
    for (const list of ["jobs-ledger", "catalog-ledger"]) {
      if (list === "catalog-ledger") {
        await page.getByTestId("nav-catalog").click();
        await page.clock.runFor(500);
      }
      const box = await page.getByTestId(list).evaluate((el) => {
        const main = document.getElementById("main")!;
        const wrap = el instanceof HTMLTableElement ? el.parentElement! : el;
        return {
          list: wrap.scrollWidth - wrap.clientWidth,
          main: main.scrollWidth - main.clientWidth,
          // the list reaches the right edge of the content area (no fixed max width)
          gap: window.innerWidth - wrap.getBoundingClientRect().right,
        };
      });
      expect(box.list, list).toBeLessThanOrEqual(0);
      expect(box.main, list).toBeLessThanOrEqual(0);
      expect(box.gap, list).toBeLessThan(64);
    }
  });
}

for (const width of [1920, 2560]) {
  test(`recibir — wide window ${width}px`, async ({ page, app }) => {
    await page.setViewportSize({ width, height: 1000 });
    await page.emulateMedia({ colorScheme: "dark", reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready", speed: 1 });
    await page.clock.runFor(500);
    await busyLedger(page);
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`recibir-wide-${width}.png`);
  });
}

test("a ticked checkbox draws its mark, not only the accent fill", async ({ page, app }) => {
  await app.open({ scenario: "ready" });
  await page.getByTestId("nav-settings").click();
  await page.getByTestId("settings-tab-presets").click();
  await page.getByRole("button", { name: "Nuevo preajuste" }).click();
  const box = page.getByRole("checkbox", { name: "Incrustar miniatura" });
  await expect(box).toBeChecked();
  const mark = await box.evaluate((el) => {
    const { width, height } = getComputedStyle(el, "::before");
    return [Number.parseFloat(width), Number.parseFloat(height)];
  });
  for (const side of mark) expect(side).toBeGreaterThanOrEqual(10);
});

// The title strip and the bar in Registro float over the content: moving with the keyboard must
// never leave the focused control under them.
test("the focused control is never under the title strip or the floating bar", async ({
  page,
  app,
}) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.clock.install({ time: T0 });
  await app.open({ scenario: "ready", speed: 8 });
  await page.clock.runFor(500);
  const input = page.getByTestId("home-url-input");
  for (let i = 0; i < 9; i++) {
    await input.fill(`https://www.youtube.com/watch?v=lofiAudio0${i}`);
    await input.press("Enter");
    await page.clock.runFor(1100);
  }
  await page.clock.runFor(20_000);

  for (const screen of ["queue", "catalog"]) {
    await page.getByTestId(`nav-${screen}`).click();
    await page.clock.runFor(500);
    await page.locator("#main").focus();
    const hidden: string[] = [];
    for (const key of ["Tab", "Shift+Tab"]) {
      for (let i = 0; i < 40; i++) {
        await page.keyboard.press(key);
        const name = await covered(page);
        if (name) hidden.push(`${key} ${i}: ${name}`);
      }
    }
    expect(hidden, screen).toEqual([]);
  }
});

// The primary button of Dependencias once showed through the strip as a violet smudge.
for (const colorScheme of ["light", "dark"] as const) {
  test(`content scrolled under the title strip leaves no trace — ${colorScheme}`, async ({
    page,
    app,
  }) => {
    await page.setViewportSize({ width: 1180, height: 600 });
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await app.open({ scenario: "outdated" });
    await page.getByTestId("nav-deps").click();
    const action = page.getByRole("button", { name: "Instalar todo lo recomendado" });
    await expect(action).toBeVisible();
    await page.mouse.move(0, 0);
    // the strip beside the title, from the rail to the window's edge
    const strip = () => page.screenshot({ clip: { x: 440, y: 0, width: 740, height: 50 } });
    const atRest = await strip();

    await page.locator("#main").evaluate((main) => {
      const button = [...main.querySelectorAll("button")].find((b) =>
        b.textContent?.includes("Instalar todo lo recomendado"),
      )!;
      main.scrollTop = button.getBoundingClientRect().top - 10;
    });
    await expect(page.locator("#main")).toHaveAttribute("data-scrolled");
    expect((await action.boundingBox())!.y).toBeLessThan(40);
    expect((await strip()).equals(atRest)).toBe(true);
  });
}

test("the add-ons of a row say how they are at the same height", async ({ page, app }) => {
  await app.open({ karaoke: "songs" });
  await page.getByTestId("nav-addons").click();
  const cards = page.getByRole("button", { name: /Instalado|Sin instalar|Desactivado/ });
  await expect(cards).toHaveCount(5);
  const rows = await cards.evaluateAll((all) => {
    const heights: Record<number, number[]> = {};
    for (const card of all) {
      const top = Math.round(card.getBoundingClientRect().top);
      const state = card.querySelector("[data-stage]")!.getBoundingClientRect();
      (heights[top] ??= []).push(Math.round(state.bottom));
    }
    return Object.values(heights);
  });
  expect(rows[0].length).toBeGreaterThan(1);
  // Some say what they do in one line, and others in two.
  for (const row of rows) expect(new Set(row).size, String(row)).toBe(1);
});

for (const [language, name] of [
  ["es", "Español"],
  ["en", "English"],
]) {
  test(`each section says what it is in one line — ${language}`, async ({ page, app }) => {
    await page.setViewportSize({ width: 880, height: 560 });
    await app.open({ karaoke: "songs" });
    await page.getByTestId("nav-settings").click();
    await page.getByTestId("settings-tab-language").click();
    await page.getByRole("radio", { name }).click();
    for (const section of ["queue", "catalog", "karaoke", "deps", "addons"]) {
      await page.getByTestId(`nav-${section}`).click();
      const about = page.locator("#main h1").locator("xpath=following::p[1]");
      await expect(about, section).toHaveText(/^[^.]+\.$/);
      const lines = await about.evaluate((el) => {
        const text = document.createRange();
        text.selectNodeContents(el);
        return text.getClientRects().length;
      });
      expect(lines, section).toBe(1);
    }
  });
}
