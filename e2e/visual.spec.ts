// Visual snapshots of the first viewport (Recibir), Add-ons and Ajustes, in both themes.
// The page clock is faked so the mock's simulated downloads stop at the same instant every run.
import type { Page } from "@playwright/test";
import { expect, test, troubleChat } from "./fixtures";

const T0 = new Date("2026-10-08T15:00:00Z");

async function fileLink(page: Page, url: string) {
  const input = page.getByTestId("home-url-input");
  await input.fill(url);
  await input.press("Enter");
  await page.clock.runFor(1100);
}

for (const colorScheme of ["light", "dark"] as const) {
  test(`recibir — busy ledger — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready", speed: 1 });
    await page.clock.runFor(500);

    await page.getByRole("radio", { name: "Audio" }).click();
    await fileLink(page, "https://www.youtube.com/watch?v=lofiAudio01");
    await page.clock.runFor(8000);
    await page.getByRole("radio", { name: "Video" }).click();
    await fileLink(page, "https://www.youtube.com/watch?v=botcheck123");
    await fileLink(page, "https://www.youtube.com/watch?v=volcanes0001");
    await page.clock.runFor(2500);
    // a probed link waiting at the counter
    const input = page.getByTestId("home-url-input");
    await input.fill("https://www.youtube.com/watch?v=rustOwner77");
    await page.getByTestId("home-url-input").evaluate((el) => {
      const dt = new DataTransfer();
      dt.setData("text", (el as HTMLInputElement).value);
      el.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true }));
    });
    await page.clock.runFor(1000);
    await expect(page.getByTestId("accession-card")).toBeVisible();
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`recibir-busy-${colorScheme}.png`);
  });

  // Customizable select: in Chromium (WebView2 on Windows) the open list takes the app tokens.
  test(`recibir — lista de preajustes abierta — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready", speed: 1 });
    await page.clock.runFor(500);
    const select = page.getByRole("combobox", { name: "Preajuste" });
    await select.click();
    await page.keyboard.press("ArrowDown");
    const box = await select.boundingBox();
    if (!box) throw new Error("preset select not visible");
    await expect(page).toHaveScreenshot(`recibir-preajustes-${colorScheme}.png`, {
      clip: { x: box.x - 16, y: box.y - 16, width: box.width + 32, height: box.height + 200 },
    });
  });

  test(`ajustes — apariencia — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready", speed: 1 });
    await page.clock.runFor(500);
    await page.getByTestId("nav-settings").click();
    await page.getByTestId("settings-tab-appearance").click();
    await expect(page.getByTestId("appearance-preview")).toBeVisible();
    await expect(page).toHaveScreenshot(`ajustes-apariencia-${colorScheme}.png`);
  });

  test(`ajustes — preajuste de audio — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready", speed: 1 });
    await page.clock.runFor(500);
    await page.getByTestId("nav-settings").click();
    await page.getByTestId("settings-tab-presets").click();
    await page.getByRole("button", { name: "Editar MP3 320 kbps" }).click();
    const tidy = page.getByTestId("preset-audio-tidy");
    await page.getByRole("checkbox", { name: "Incrustar miniatura" }).uncheck();
    await tidy.getByRole("checkbox", { name: /Igualar volumen/ }).check();
    await expect(tidy.getByRole("checkbox", { name: /Carátula cuadrada/ })).toBeDisabled();
    await expect(tidy).toHaveScreenshot(`ajustes-preajuste-audio-${colorScheme}.png`);
  });

  test(`add-ons — ficha del Transcriptor — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready", speed: 1 });
    await page.clock.runFor(500);
    await page.getByTestId("nav-addons").click();
    await page.getByTestId("addon-transcriber").click();
    await expect(page.getByTestId("addon-install-transcriber")).toBeFocused();
    await expect(page).toHaveScreenshot(`addons-transcriptor-${colorScheme}.png`);
  });

  test(`add-ons — Telegram sin recibir enlaces — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready", speed: 1, telegram: "on" });
    await page.clock.runFor(500);
    await page.getByTestId("nav-addons").click();
    await troubleChat(page, "telegram_busy");
    await page.getByTestId("addon-telegram").click();
    await expect(page.getByRole("button", { name: "Abrir el chat" })).toBeFocused();
    await expect(page.getByRole("button", { name: "Volver a conectar" })).toBeVisible();
    await expect(page).toHaveScreenshot(`addons-telegram-detenido-${colorScheme}.png`);
  });

  test(`ajustes — red — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready", speed: 1 });
    await page.clock.runFor(500);
    await page.getByTestId("nav-settings").click();
    await page.getByTestId("settings-tab-network").click();
    // an address with credentials shows the field's error state
    await page.getByTestId("settings-proxy").fill("http://u:p@host:8080");
    await page.getByRole("radio", { name: "Solo IPv4" }).click();
    await page.clock.runFor(500);
    await expect(page).toHaveScreenshot(`ajustes-red-${colorScheme}.png`);
  });

  test(`ajustes — cuentas — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready", speed: 1 });
    await page.clock.runFor(500);
    await page.getByTestId("nav-settings").click();
    await page.getByTestId("settings-tab-accounts").click();
    await expect(page.getByRole("radio", { name: "Sin sesión" })).toBeVisible();
    await page.clock.runFor(500);
    await expect(page).toHaveScreenshot(`ajustes-cuentas-${colorScheme}.png`);
  });
}

test("switching the theme in Ajustes repaints immediately", async ({ page, app }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await app.open({ scenario: "ready" });
  await page.getByTestId("nav-settings").click();
  await page.getByTestId("settings-tab-appearance").click();
  await page.getByRole("radio", { name: "Oscuro" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await page.getByRole("radio", { name: "Claro" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
});
