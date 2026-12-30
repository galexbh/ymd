// The window of characters in a real browser: at each size and with larger letters, with only the
// keyboard, and what is drawn on its canvases.
import type { Locator, Page } from "@playwright/test";
import { expect, mock, test, type OpenOptions } from "./fixtures";

type App = { open: (o: OpenOptions) => Promise<void> };
const win = (page: Page) => page.getByRole("dialog");
const press = (page: Page, name: string) =>
  win(page).getByRole("button", { name, exact: true }).click();

/** In «Antes de cantar», with the window of Ana open. */
async function open(page: Page, app: App) {
  await app.open({ karaoke: "songs", speed: 1 });
  await page.getByTestId("nav-karaoke").click();
  await page.getByRole("button", { name: /^Taller Kirie/ }).click();
  await page.getByRole("textbox", { name: /turno 1$/ }).fill("Ana");
  await page.getByRole("button", { name: /^Personaje de Ana/ }).click();
  await expect(win(page).getByRole("radio", { name: "Brasa" })).toBeVisible();
}

/** Every character that is in sight is drawn. */
async function drawn(page: Page) {
  const all = () =>
    [...document.querySelectorAll("dialog canvas:not([data-testid])")]
      .filter((el) => {
        const { top, bottom } = el.getBoundingClientRect();
        const body = el.closest(".dialog-body")!.getBoundingClientRect();
        return bottom > body.top + 2 && top < body.bottom - 2;
      })
      .every((el) => (el as HTMLElement).dataset.drawn !== undefined);
  await page.waitForFunction(all);
}
const look = async (place: Locator) => (await place.screenshot()).toString("base64");

/** Nothing goes out of the window, and what is done next is in sight. */
async function fits(page: Page) {
  const { width, height } = page.viewportSize()!;
  const box = (await win(page).boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.y).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(width);
  expect(box.y + box.height).toBeLessThanOrEqual(height);
  await expect(win(page).getByRole("button", { name: "Listo" })).toBeInViewport({ ratio: 1 });
  const out = await win(page).evaluate((dialog) => {
    const { left, right } = dialog.getBoundingClientRect();
    return [...dialog.querySelectorAll("button, p, h2, h3, dd, canvas")]
      .filter((el) => !el.classList.contains("visually-hidden"))
      .filter((el) => {
        const at = el.getBoundingClientRect();
        return at.width > 0 && (at.left < left || at.right > right + 0.5);
      })
      .map((el) => el.textContent);
  });
  expect(out).toEqual([]);
  const sideways = await win(page).evaluate((dialog) =>
    [dialog, ...dialog.children].some((el) => el.scrollWidth > el.clientWidth + 1),
  );
  expect(sideways).toBe(false);
}

for (const [width, height, letters] of [
  [880, 560, 1],
  [1180, 760, 1],
  [1920, 1080, 1],
  [880, 560, 1.5],
  [1180, 760, 2],
]) {
  test(`everything fits at ${width}×${height}, letters × ${letters}`, async ({ page, app }) => {
    await page.setViewportSize({ width, height });
    await page.addInitScript((size) => {
      document.addEventListener("DOMContentLoaded", () => {
        document.documentElement.style.fontSize = `${size * 100}%`;
      });
    }, letters);
    await open(page, app);
    await fits(page);
    if (letters === 1) {
      // The first ones are seen whole.
      const card = win(page).getByRole("radio", { name: "Kiri" });
      await expect(card).toBeInViewport({ ratio: 1 });
    }
    await press(page, "Ver más");
    await expect(win(page).getByRole("button", { name: "Descargar a Sol" })).toBeVisible();
    await fits(page);
    await press(page, "Ficha de Sol");
    await win(page).getByRole("button", { name: "Reportar" }).scrollIntoViewIfNeeded();
    await fits(page);
    await press(page, "Volver");
    await press(page, "Volver");
    await press(page, "Crear el mío");
    await mock(page, (be) => be.karaoke.characters.setFault("edge", "armR"));
    await press(page, "Probar mi carpeta");
    // What to fix is brought to where it is read.
    await expect(
      win(page).getByText("El brazo del micrófono toca el borde de su casilla"),
    ).toBeInViewport({ ratio: 1 });
    await expect(win(page).getByText("Déjale un poco de aire.")).toBeInViewport({ ratio: 1 });
    await fits(page);
    await win(page).getByRole("button", { name: "Enviar a la galería" }).scrollIntoViewIfNeeded();
    await fits(page);
  });
}

test("with only the keyboard: choose, download, and go back to where one was", async ({
  page,
  app,
}) => {
  await open(page, app);
  await page.keyboard.press("Escape");
  await expect(win(page)).toHaveCount(0);
  const pick = page.getByRole("button", { name: /^Personaje de Ana/ });
  await expect(pick).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(win(page).getByRole("radio", { name: "Kiri" })).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(win(page).getByRole("radio", { name: "Amate" })).toBeChecked();
  await page.keyboard.press("ArrowRight");
  await expect(win(page).getByRole("radio", { name: "Luna" })).toBeChecked();

  /** Goes on until it gets there. */
  const reach = async (name: string) => {
    const there = win(page).getByRole("button", { name, exact: true });
    for (let i = 0; i < 20; i++) {
      if (await there.evaluate((el) => el === document.activeElement)) return;
      await page.keyboard.press("Tab");
    }
    await expect(there).toBeFocused();
  };
  await reach("Ver más");
  await page.keyboard.press("Enter");
  await expect(win(page).getByText("Galería", { exact: true })).toBeFocused();
  await expect(win(page).getByRole("button", { name: "Descargar a Sol" })).toBeVisible();
  await reach("Ficha de Sol");
  await page.keyboard.press("Enter");
  await expect(win(page).getByRole("heading", { name: "Sol" })).toBeVisible();
  await reach("Volver");
  await page.keyboard.press("Enter");
  await expect(win(page).getByRole("button", { name: "Ficha de Sol" })).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(win(page).getByRole("button", { name: "Descargar a Sol" })).toBeFocused();
  await page.keyboard.press("Enter");
  // The same button chooses it once it is here, and it still has the focus.
  await expect(win(page).getByRole("button", { name: "Elegir a Sol" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(win(page).getByRole("button", { name: "Sol: elegido" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(pick).toBeFocused();
  await expect(pick).toHaveAccessibleName("Personaje de Ana: Sol");
});

test("a character moves while somebody looks at it, and then it is still", async ({
  page,
  app,
}) => {
  await open(page, app);
  await drawn(page);
  const amate = win(page).getByRole("radio", { name: "Amate" });
  const still = await look(amate);
  await amate.hover();
  await expect.poll(() => look(amate)).not.toBe(still);
  // It says hello, sways and stops, with the pointer still there.
  await expect
    .poll(async () => (await look(amate)) === (await look(amate)), {
      timeout: 15_000,
      intervals: [1000],
    })
    .toBe(true);
});

test("with less motion nobody moves, neither in the cards nor when it is tried", async ({
  page,
  app,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await open(page, app);
  await drawn(page);
  const amate = win(page).getByRole("radio", { name: "Amate" });
  await amate.hover();
  const before = await look(amate);
  await page.waitForTimeout(600);
  expect(await look(amate)).toBe(before);
  await press(page, "Crear el mío");
  await press(page, "Probar mi carpeta");
  const stage = win(page).getByTestId("stage");
  await expect(stage).toBeVisible();
  await expect(win(page).getByText("Mi personaje, de Ana")).toBeVisible();
  // Its pictures come little by little.
  await expect
    .poll(async () => (await look(stage)) === (await look(stage)), { intervals: [800] })
    .toBe(true);
  const quiet = await look(stage);
  await page.waitForTimeout(1200);
  expect(await look(stage)).toBe(quiet);
});

test("the one of the folder sings and says goodbye, and is another one after painting", async ({
  page,
  app,
}) => {
  test.slow();
  await open(page, app);
  await press(page, "Crear el mío");
  await press(page, "Probar mi carpeta");
  const stage = win(page).getByTestId("stage");
  await expect(stage).toHaveAttribute("data-scene", "song");
  const first = await look(stage);
  await expect.poll(() => look(stage)).not.toBe(first);
  await expect(stage).toHaveAttribute("data-scene", "results", { timeout: 40_000 });
  await press(page, "Que cante otra vez");
  await expect(win(page).getByRole("button", { name: "Que cante otra vez" })).toBeFocused();
  await expect(stage).toHaveAttribute("data-scene", "song");
  await press(page, "Volver a leer");
  await expect(win(page).getByRole("button", { name: "Volver a leer" })).toBeFocused();
  await press(page, "Volver");
  await win(page).getByRole("radio", { name: "Mi personaje" }).check();
  await press(page, "Listo");
  await expect(page.getByRole("button", { name: "Personaje de Ana: Mi personaje" })).toBeFocused();
});

test("without internet it says so, and what there is can still be chosen", async ({
  page,
  app,
}) => {
  await open(page, app);
  await mock(page, (be) => be.karaoke.characters.setGalleryFails("gallery_unreachable"));
  await press(page, "Ver más");
  await expect(win(page).getByText("No se pudo abrir la galería")).toBeVisible();
  await press(page, "Volver");
  await win(page).getByRole("radio", { name: "Bruno" }).check();
  await expect(win(page)).toBeVisible();
  await press(page, "Listo");
  await expect(page.getByRole("button", { name: "Personaje de Ana: Bruno" })).toBeVisible();
});
