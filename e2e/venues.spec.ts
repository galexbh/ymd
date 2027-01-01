// The stages in a real browser: that each one is drawn, in the window and in the song, and that none
// of them gets in the way of what is read.
import type { Locator, Page } from "@playwright/test";
import { expect, test } from "./fixtures";

const IDS = ["theater", "patio", "terrace"];
const NAMES = ["Teatro de papel", "Patio nocturno", "Terraza de piedra"];
const win = (page: Page) => page.getByRole("dialog", { name: "Escenarios" });
const look = async (what: Locator) => (await what.screenshot()).toString("base64");

async function before(page: Page, choices: object = {}) {
  await page.addInitScript(
    (kept) => localStorage.setItem("ymd.karaokeSinging", JSON.stringify(kept)),
    { cast: ["Ana"], ...choices },
  );
}
async function openSong(page: Page) {
  await page.getByTestId("nav-karaoke").click();
  await page.getByRole("button", { name: /^Taller Kirie/ }).click();
  await expect(page.getByRole("meter")).toBeVisible();
}

test("each stage is another picture, and blooms while it is looked at", async ({ page, app }) => {
  await before(page);
  await app.open({ karaoke: "songs", speed: 1 });
  await openSong(page);
  await page.getByRole("button", { name: /^Escenario: / }).click();
  // The three of ymd, and the ones that were downloaded.
  const pictures = win(page).locator("canvas[data-drawn]");
  await expect(pictures).toHaveCount(6);
  // Away from all of them.
  await win(page).getByRole("button", { name: "Listo" }).focus();
  const seen = async () => Promise.all([0, 1, 2].map((i) => look(pictures.nth(i))));
  await expect.poll(async () => new Set(await seen()).size).toBe(3);
  const still = await look(pictures.nth(1));
  await win(page).getByRole("radio", { name: "Patio nocturno" }).hover();
  await expect.poll(() => look(pictures.nth(1))).not.toBe(still);
});

test("is chosen with the keys, and the card says which one it is", async ({ page, app }) => {
  await before(page);
  await app.open({ karaoke: "songs", speed: 1 });
  await openSong(page);
  await page.getByRole("button", { name: /^Escenario: / }).focus();
  await page.keyboard.press("Enter");
  for (const name of NAMES.slice(1)) {
    await page.keyboard.press("ArrowRight");
    await expect(win(page).getByRole("radio", { name })).toBeChecked();
  }
  await page.keyboard.press("Escape");
  await expect(win(page)).toBeHidden();
  const card = page.getByRole("button", { name: "Escenario: Terraza de piedra. Cambiarlo" });
  await expect(card).toBeFocused();
});

for (const [width, height] of [
  [880, 560],
  [1180, 760],
  [1920, 1080],
]) {
  test(`the window fits at ${width}×${height}, with the cards at the same level`, async ({
    page,
    app,
  }) => {
    await page.setViewportSize({ width, height });
    await before(page);
    await app.open({ karaoke: "songs", speed: 1 });
    await openSong(page);
    await page.getByRole("button", { name: /^Escenario: / }).click();
    const cards = await win(page)
      .locator(".card")
      .evaluateAll((all) => all.map((one) => one.getBoundingClientRect().toJSON() as DOMRect));
    expect(new Set(cards.map((one) => Math.round(one.height))).size).toBe(1);
    const box = (await win(page).boundingBox())!;
    for (const one of cards) expect(one.right).toBeLessThanOrEqual(box.x + box.width);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width);
  });
}

for (const venue of IDS) {
  test(`the notes and the lyrics have their place in ${venue}`, async ({ page, app }) => {
    await page.clock.install({ time: new Date("2026-07-14T12:00:00") });
    await before(page, { venue });
    await app.open({ karaoke: "songs", speed: 1 });
    await page.clock.runFor(500);
    await openSong(page);
    await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1000);
    await page.getByRole("button", { name: "Empezar", exact: true }).click();
    await expect(page.getByText("Abriendo la canción")).toBeVisible();
    for (const ms of [300, 1800, 3000]) await page.clock.runFor(ms);
    const stage = page.getByTestId("stage");
    await expect(stage).toHaveAttribute("data-venue", venue);
    const at = async (id: string) => (await page.getByTestId(id).boundingBox())!;
    const [scene, notes, line] = [await at("stage"), await at("notes"), await at("sing-line")];
    expect(line.y).toBeGreaterThanOrEqual(scene.y + scene.height - 1);
    expect(notes.y + notes.height).toBeLessThanOrEqual(scene.y + scene.height);
    // The notes have a ground of their own, so the stage is never seen through them.
    const ground = await page
      .getByTestId("notes")
      .evaluate((el) => getComputedStyle(el.parentElement!).backgroundColor);
    expect(ground).toMatch(/^rgb\(/);
  });
}

test("one of the gallery is seen, downloaded and sung on", async ({ page, app }) => {
  await before(page);
  await app.open({ karaoke: "songs", speed: 1 });
  await openSong(page);
  await page.getByRole("button", { name: /^Escenario: / }).click();
  await page.getByRole("button", { name: "Ver más" }).click();
  const gallery = page.getByRole("dialog", { name: "Más escenarios" });
  const pictures = gallery.locator("canvas[data-drawn]");
  await expect(pictures).toHaveCount(4);
  expect(new Set(await Promise.all([0, 1, 2, 3].map((i) => look(pictures.nth(i))))).size).toBe(4);
  await gallery.getByRole("button", { name: "Descargar Faro" }).click();
  await gallery.getByRole("button", { name: "Elegir Faro" }).click();
  await gallery.getByRole("button", { name: "Ficha de Faro" }).click();
  await expect(
    page.getByRole("dialog", { name: "Faro" }).locator("canvas[data-drawn]"),
  ).toBeVisible();
  await page.getByRole("button", { name: "Listo" }).click();
  await page.getByRole("button", { name: "Empezar", exact: true }).click();
  await expect(page.getByTestId("stage")).toHaveAttribute("data-venue", "faro-35");
});

test("the one of a folder is tried with somebody who sings", async ({ page, app }) => {
  await before(page);
  await app.open({ karaoke: "songs", speed: 1 });
  await openSong(page);
  await page.getByRole("button", { name: /^Escenario: / }).click();
  await page.getByRole("button", { name: "Crear el mío" }).click();
  const view = page.getByRole("dialog", { name: "Crear el mío" });
  await view.getByRole("button", { name: "Probar mi carpeta" }).click();
  const stage = view.getByTestId("stage");
  await expect(stage).toHaveAttribute("data-venue", "mine");
  const first = await look(stage);
  await expect.poll(() => look(stage)).not.toBe(first);
  await expect(view.getByText("Mi escenario, de Ana")).toBeVisible();
});
