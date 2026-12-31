// The albums in Karaoke in a real browser: with the keyboard alone, and the room that the selector
// and the next song take.
import type { Page } from "@playwright/test";
import { expect, mock, test } from "./fixtures";

const album = (page: Page, name: string = LANGUAGES.es.album) =>
  page.getByRole("combobox", { name });
const songs = (page: Page) => page.getByTestId("karaoke-songs").getByRole("listitem");
const results = (page: Page, name: string = LANGUAGES.es.results) =>
  page.getByRole("group", { name });

/** To the last seconds of the song that plays. */
async function toTheEnd(page: Page) {
  await expect(page.getByTestId("sing")).toHaveAttribute("data-phase", "playing");
  await mock(page, (be) => {
    const { runId } = be.snapshot().karaoke.sing;
    be.karaoke.handle("karaoke_order", { runId, order: { do: "seek", ms: 60_000 } });
  });
}

test("an album is sung one song after another with the keyboard", async ({ page, app }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await app.open({ karaoke: "songs", albums: "some", speed: 1 });
  await page.getByTestId("nav-karaoke").click();
  await expect(songs(page)).toHaveCount(6);
  await album(page).focus();
  await page.keyboard.type("Para");
  await expect(songs(page)).toHaveCount(4);
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: /^Taller Kirie/ })).toBeFocused();
  await page.keyboard.press("Enter");
  await page.getByRole("textbox", { name: /turno 1$/ }).focus();
  await page.keyboard.type("Ana");
  await page.keyboard.press("Enter");
  await toTheEnd(page);

  const next = results(page).getByRole("button", { name: "Siguiente: Los de Abril - Cometa roja" });
  await expect(next).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(results(page).getByRole("button", { name: "Otra vez" })).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Antes de cantar" })).toBeFocused();
  await expect(page.getByRole("region", { name: "Los de Abril - Cometa roja" })).toBeVisible();
  await expect(page.getByRole("textbox", { name: /turno 1$/ })).toHaveValue("Ana");
  await expect(page.getByTestId("sing")).toHaveCount(0);

  await page.getByRole("button", { name: "Volver a Karaoke" }).press("Enter");
  await expect(album(page).locator("option:checked")).toHaveText("Para cantar");
  await expect(songs(page)).toHaveCount(4);
});

const LONG = "Los viajes de la familia por Centroamérica en bicicleta";
const LANGUAGES = {
  es: {
    name: "Español",
    album: "Álbum",
    add: "Agregar a alguien",
    start: "Empezar",
    results: "Resultados",
    next: /^Siguiente: Kilómetro Nueve/,
    others: ["Otra vez", "Otra canción"],
  },
  en: {
    name: "English",
    album: "Album",
    add: "Add someone",
    start: "Start",
    results: "Results",
    next: /^Next: Kilómetro Nueve/,
    others: ["Once more", "Another song"],
  },
};

for (const language of ["es", "en"] as const) {
  const text = LANGUAGES[language];
  for (const [width, height] of [
    [880, 560],
    [1180, 760],
  ]) {
    test(`long names fit at ${width}×${height} — ${language}`, async ({ page, app }) => {
      await page.setViewportSize({ width, height });
      await page.emulateMedia({ reducedMotion: "reduce" });
      await app.open({ karaoke: "songs", albums: "some", speed: 4 });
      // A name as long as they can be, or nearly.
      await page.evaluate(async (name) => {
        const be = window.__YMD_MOCK__ as {
          invoke: (command: string, args?: object) => Promise<{ id: number; name: string }[]>;
        };
        const albums = await be.invoke("albums_list");
        const { id } = albums.find((one) => one.name === "Para cantar")!;
        await be.invoke("album_rename", { id, name });
      }, LONG);
      await page.getByTestId("nav-settings").click();
      await page.getByTestId("settings-tab-language").click();
      await page.getByRole("radio", { name: text.name }).check();
      await page.getByTestId("nav-karaoke").click();
      const wide = (letters: string | null) =>
        page.evaluate((font) => {
          const { style } = document.documentElement;
          if (font) style.setProperty("--font-sans", font);
          else style.removeProperty("--font-sans");
        }, letters);
      const sideways = () =>
        page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
      const FONTS = [null, 'Verdana, "DejaVu Sans"'];

      await album(page, text.album).selectOption({ label: LONG });
      for (const font of FONTS) {
        await wide(font);
        await expect(album(page, text.album)).toBeInViewport({ ratio: 1 });
        await expect(songs(page).first()).toBeInViewport({ ratio: 1 });
        expect(await sideways()).toBeLessThanOrEqual(0);
        // The name of the field and its list are in the same line.
        const [label, list] = await Promise.all([
          page.locator("label", { hasText: text.album }).boundingBox(),
          album(page, text.album).boundingBox(),
        ]);
        expect(label!.x + label!.width).toBeLessThan(list!.x);
        expect(Math.abs(label!.y + label!.height / 2 - list!.y - list!.height / 2)).toBeLessThan(3);
      }

      // Four people, so that the results are as tall as they can be. The original file of this song
      // is gone, and it is sung all the same.
      await page.getByRole("button", { name: /^Lado B/ }).click();
      for (let i = 0; i < 3; i++) await page.getByRole("button", { name: text.add }).click();
      await page.getByRole("button", { name: text.start, exact: true }).click();
      for (let i = 0; i < 4; i++) {
        await toTheEnd(page);
        if (i < 3) await page.getByRole("button", { name: text.start, exact: true }).click();
      }
      const over = results(page, text.results);
      const next = over.getByRole("button", { name: text.next });
      await expect(next).toBeFocused();
      for (const font of FONTS) {
        await wide(font);
        const sheet = (await over.boundingBox())!;
        const mine = (await next.boundingBox())!;
        expect(mine.x).toBeGreaterThanOrEqual(sheet.x);
        expect(mine.x + mine.width).toBeLessThanOrEqual(sheet.x + sheet.width);
        await expect(next).toBeInViewport({ ratio: 1 });
        const tops = [];
        for (const name of text.others) {
          const one = over.getByRole("button", { name, exact: true });
          await expect(one).toBeInViewport({ ratio: 1 });
          tops.push((await one.boundingBox())!.y);
        }
        // The other two go together, in the line below.
        expect(tops[0]).toBe(tops[1]);
        expect(tops[0]).toBeGreaterThanOrEqual(mine.y + mine.height);
        expect(await sideways()).toBeLessThanOrEqual(0);
      }
    });
  }
}
