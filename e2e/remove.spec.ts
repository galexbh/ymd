// «Quitar ymd», at the end of Ajustes → Avanzado: what it says before anything is deleted.
import type { Page } from "@playwright/test";
import { expect, openApp, test, type OpenOptions } from "./fixtures";

async function openDialog(page: Page, options: OpenOptions = {}) {
  await openApp(page, options);
  await page.getByTestId("nav-settings").click();
  await page.getByTestId("settings-tab-advanced").click();
  await page.getByTestId("remove-ymd").click();
  const dialog = page.getByRole("dialog", { name: "Quitar ymd" });
  await expect(dialog).toBeVisible();
  return dialog;
}

test("the keyboard opens it, and leaves without deleting anything", async ({ page }) => {
  await openApp(page, { karaoke: "songs" });
  await page.getByTestId("nav-settings").click();
  await page.getByTestId("settings-tab-advanced").click();
  const button = page.getByTestId("remove-ymd");
  await button.focus();
  await page.keyboard.press("Enter");
  const dialog = page.getByRole("dialog", { name: "Quitar ymd" });
  await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(button).toBeFocused();
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`quitar ymd — ${colorScheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    const dialog = await openDialog(page, { karaoke: "songs" });
    await expect(dialog).toHaveScreenshot(`quitar-ymd-${colorScheme}.png`);
  });

  test(`quitar ymd — con servidor y bot — ${colorScheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    const dialog = await openDialog(page, { karaoke: "songs", rooms: "ready", telegram: "on" });
    await expect(dialog).toHaveScreenshot(`quitar-ymd-avisos-${colorScheme}.png`);
  });
}

test("it fits in the smallest window", async ({ page }) => {
  await page.setViewportSize({ width: 880, height: 560 });
  const dialog = await openDialog(page, { karaoke: "songs", rooms: "ready", telegram: "on" });
  await expect(dialog.getByTestId("remove-confirm")).toBeInViewport();
  await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeInViewport();
});
