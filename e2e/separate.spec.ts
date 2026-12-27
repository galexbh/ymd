// Separating the voice from the Catálogo in a real browser: the menu, the whole path, and the
// smallest window.
import type { Locator, Page } from "@playwright/test";
import { expect, test } from "./fixtures";

const row = (page: Page, title: string) =>
  page.getByTestId(/^catalog-row-/).filter({ hasText: title });
const more = (row: Locator) => row.getByRole("button", { name: /^Más acciones de / });

async function ask(page: Page, title: string) {
  await more(row(page, title)).click();
  await page.getByRole("menuitem", { name: "Separar voz" }).click();
  return page.getByRole("dialog", { name: "Separar voz" });
}

test("a video ends as karaoke, with its notice", async ({ page, app }) => {
  await app.open({ scenario: "complete" });
  await page.getByTestId("nav-catalog").click();
  const title = "Cómo hacer pan de masa madre";
  const dialog = await ask(page, title);
  await dialog.getByRole("checkbox", { name: /^Video de karaoke/ }).check();
  await dialog.getByRole("button", { name: "Separar" }).click();
  await expect(dialog).toBeHidden();
  await expect(row(page, title).getByRole("status")).toContainText("Separando");
  await expect(page.getByText("Separación guardada")).toBeVisible();
  const again = await ask(page, title);
  await expect(again.getByRole("button", { name: "Abrir Video de karaoke" })).toBeVisible();
});

test("Mejor downloads its model once and goes on by itself", async ({ page, app }) => {
  await app.open({ scenario: "complete" });
  await page.getByTestId("nav-catalog").click();
  const dialog = await ask(page, "Podcast Ep. 42");
  await dialog.getByRole("radio", { name: "Mejor" }).click();
  await dialog.getByRole("button", { name: "Descargar y separar" }).click();
  const notice = page.getByTestId(/^catalog-separation-/);
  await expect(notice).toContainText("La separación seguirá sola");
  await expect(row(page, "Podcast Ep. 42").getByRole("status")).toContainText("Separando");
  await expect(notice).toHaveCount(0);
});

test("the menu of the last row opens upwards, whole", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await app.open({ scenario: "complete" });
  await page.getByTestId("nav-catalog").click();
  const last = page.getByTestId(/^catalog-row-/).last();
  await last.scrollIntoViewIfNeeded();
  await more(last).click();
  await expect(page.getByRole("menu")).toBeInViewport({ ratio: 1 });
  await page.keyboard.press("End");
  await expect(page.getByRole("menuitem", { name: "Borrar del catálogo" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(more(last)).toBeFocused();
});

test("the hint of the menu doesn't stay behind after using the mouse", async ({ page, app }) => {
  await app.open({ scenario: "complete" });
  await page.getByTestId("nav-catalog").click();
  const video = row(page, "Podcast Ep. 42");
  const hint = video.getByRole("tooltip", { name: "Más acciones" });
  const dialog = await ask(page, "Podcast Ep. 42");
  await dialog.getByRole("button", { name: "Cancelar" }).click();
  await expect(more(video)).toBeFocused();
  await expect(hint).toBeHidden();
  // With the keyboard, it is what tells what the button is.
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Tab");
  await expect(more(video)).toBeFocused();
  await expect(hint).toBeVisible();
});

for (const width of [880, 1174]) {
  test(`the row and the dialog fit at ${width}px`, async ({ page, app }) => {
    await page.setViewportSize({ width, height: 560 });
    await app.open({ scenario: "complete", speed: 1 });
    await page.getByTestId("nav-catalog").click();
    const title = "Cómo hacer pan de masa madre";
    const dialog = await ask(page, title);
    await dialog.getByRole("radio", { name: "Mejor" }).click();
    const start = dialog.getByRole("button", { name: "Descargar y separar" });
    await expect(start).toBeInViewport({ ratio: 1 });
    await dialog.getByRole("radio", { name: "Rápida" }).click();
    await dialog.getByRole("button", { name: "Separar" }).click();
    const video = row(page, title);
    await expect(video.getByRole("progressbar")).toBeVisible();
    // Four buttons, inside their column.
    const cell = video.getByRole("cell").last();
    await expect(cell.getByRole("button")).toHaveCount(4);
    const spill = await cell.evaluate((el) => {
      const buttons = [...el.querySelectorAll("button")].map((b) => b.getBoundingClientRect());
      return el.getBoundingClientRect().left - Math.min(...buttons.map((b) => b.left));
    });
    expect(spill).toBeLessThanOrEqual(0);
  });
}
