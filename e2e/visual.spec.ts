// Visual snapshots of the first viewport (Recibir), Add-ons and Ajustes, in both themes.
// The page clock is faked so the mock's simulated downloads stop at the same instant every run.
import type { Page } from "@playwright/test";
import { expect, mock, test, troubleChat } from "./fixtures";

const T0 = new Date("2026-10-08T15:00:00Z");

/** From here on only `runFor` moves it: what a download has done does not depend on the computer. */
async function stopTheClock(page: Page) {
  await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1000);
}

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
    await stopTheClock(page);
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

  test(`karaoke — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready", speed: 1, karaoke: "songs" });
    await stopTheClock(page);
    await page.clock.runFor(500);
    const shot = async (name: string, options = {}) => {
      await page.mouse.move(0, 0);
      await expect(page).toHaveScreenshot(`karaoke-${name}-${colorScheme}.png`, options);
    };

    /** Its last lines and its end. All of the song is a minute of frames, and a computer without a
     * graphics card takes too long to show them. */
    const end = async () => {
      await mock(page, (be) => {
        const { runId } = be.snapshot().karaoke.sing;
        be.karaoke.handle("karaoke_order", { runId, order: { do: "seek", ms: 50_000 } });
      });
      await page.clock.runFor(14_000);
    };

    await page.getByTestId("nav-karaoke").click();
    await page.clock.runFor(500);
    await expect(page.getByTestId("karaoke-songs")).toBeVisible();
    await shot("canciones");

    await page.getByRole("button", { name: /^Dos Manos/ }).click();
    await page.clock.runFor(500);
    await expect(page.getByRole("textbox", { name: "Línea 1", exact: true })).toBeVisible();
    await shot("revisar");

    await page.getByRole("button", { name: "Volver a Karaoke" }).click();
    await page.getByRole("button", { name: /^Taller Kirie/ }).click();
    await page.getByRole("textbox", { name: /turno 1$/ }).fill("Ana");
    await page.getByRole("button", { name: "Agregar a alguien" }).click();
    await page.getByRole("textbox", { name: /turno 2$/ }).fill("Luis");
    await page.clock.runFor(2500);
    await expect(page.getByText("Te oye bien.")).toBeVisible();
    await shot("antes");

    await page.getByRole("button", { name: "Empezar" }).click();
    await expect(page.getByText("Abriendo la canción")).toBeVisible();
    // It opens, «3, 2, 1», and seven seconds of the song.
    await page.clock.runFor(300);
    await page.clock.runFor(1800);
    await page.clock.runFor(7000);
    await expect(page.getByTestId("sing")).toHaveAttribute("data-phase", "playing");
    await shot("cantar");
    await page.keyboard.press("Space");
    await page.clock.runFor(100);
    await expect(page.getByRole("button", { name: "Seguir" })).toBeFocused();
    await shot("pausa");
    await page.getByRole("button", { name: "Seguir" }).click();
    await page.clock.runFor(1900);
    await end();
    await shot("turno");
    await page.getByRole("button", { name: "Empezar" }).click();
    await expect(page.getByText("Abriendo la canción")).toBeVisible();
    await page.clock.runFor(300);
    await page.clock.runFor(1800);
    await end();
    await shot("resultados");
    await page.keyboard.press("Escape");
    await page.clock.runFor(500);

    await page.getByTestId("nav-catalog").click();
    await page.clock.runFor(500);
    await page.getByRole("button", { name: /^Más acciones de Martes de Lluvia/ }).click();
    await page.getByRole("menuitem", { name: "Cantar" }).click();
    await page.clock.runFor(1000);
    await expect(page.getByRole("radio", { name: /^Buscar la letra/ })).toBeChecked();
    // It is centered on half a pixel, and its first lines fall on one or on the next.
    await shot("preparar", { maxDiffPixelRatio: 0.0025 });
    await page.getByRole("button", { name: "Buscar otra" }).click();
    await page.getByRole("button", { name: "Buscar", exact: true }).click();
    await page.clock.runFor(600);
    await expect(page.getByRole("radio", { name: /Dura lo mismo/ })).toBeChecked();
    await shot("buscar");
  });

  test(`karaoke — un álbum — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready", speed: 1, karaoke: "songs", albums: "some" });
    await page.clock.runFor(500);
    await page.getByTestId("nav-karaoke").click();
    await page.getByRole("combobox", { name: "Álbum" }).selectOption({ label: "Para cantar" });
    await expect(page.getByTestId("karaoke-songs").getByRole("listitem")).toHaveCount(4);
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`karaoke-album-${colorScheme}.png`);

    await page.getByRole("button", { name: /^Taller Kirie/ }).click();
    await page.getByRole("textbox", { name: /turno 1$/ }).fill("Ana");
    await stopTheClock(page);
    await page.getByRole("button", { name: "Empezar" }).click();
    await expect(page.getByText("Abriendo la canción")).toBeVisible();
    await page.clock.runFor(300);
    await page.clock.runFor(1800);
    await mock(page, (be) => {
      const { runId } = be.snapshot().karaoke.sing;
      be.karaoke.handle("karaoke_order", { runId, order: { do: "seek", ms: 50_000 } });
    });
    await page.clock.runFor(14_000);
    await expect(page.getByRole("button", { name: /^Siguiente: Los de Abril/ })).toBeFocused();
    await expect(page).toHaveScreenshot(`karaoke-siguiente-${colorScheme}.png`);
  });

  test(`escenarios — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready", speed: 1, karaoke: "songs" });
    await page.clock.runFor(500);
    await page.getByTestId("nav-karaoke").click();
    await page.getByRole("button", { name: /^Taller Kirie/ }).click();
    await page.getByRole("textbox", { name: /turno 1$/ }).fill("Ana");
    await page.getByRole("button", { name: /^Escenario: / }).click();
    const window = page.getByRole("dialog", { name: "Escenarios" });
    const drawn = (name: string) =>
      page.getByRole("dialog", { name }).locator("canvas[data-drawn]");
    await expect(drawn("Escenarios")).toHaveCount(6);
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`escenarios-${colorScheme}.png`);

    await window.getByRole("button", { name: "Ver más" }).click();
    await page.clock.runFor(700);
    await expect(drawn("Más escenarios")).toHaveCount(4);
    await expect(page).toHaveScreenshot(`escenarios-galeria-${colorScheme}.png`);
    await page.getByRole("button", { name: "Volver", exact: true }).click();

    // The stage is the same in both themes: one of the other two in each is enough.
    const [name, id] = {
      dark: ["Patio nocturno", "patio"],
      light: ["Terraza de piedra", "terrace"],
    }[colorScheme];
    await window.getByRole("radio", { name }).check({ force: true });
    await window.getByRole("button", { name: "Listo" }).click();
    await stopTheClock(page);
    await page.getByRole("button", { name: "Empezar" }).click();
    await expect(page.getByText("Abriendo la canción")).toBeVisible();
    for (const ms of [300, 1800, 7000]) await page.clock.runFor(ms);
    await expect(page.getByTestId("stage")).toHaveAttribute("data-venue", id);
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`escenarios-${id}.png`);
  });

  test(`personajes — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready", speed: 1, karaoke: "songs" });
    await page.clock.runFor(500);
    const shot = async (name: string, drawings: number) => {
      await page.mouse.move(0, 0);
      await expect(page.locator("dialog canvas[data-drawn]")).toHaveCount(drawings);
      await expect(page).toHaveScreenshot(`personajes-${name}-${colorScheme}.png`);
    };
    const press = (name: string) =>
      page.getByRole("dialog").getByRole("button", { name, exact: true }).click();

    await page.getByTestId("nav-karaoke").click();
    await page.getByRole("button", { name: /^Taller Kirie/ }).click();
    await page.getByRole("textbox", { name: /turno 1$/ }).fill("Ana");
    await page.getByRole("button", { name: /^Personaje de Ana/ }).click();
    await page.getByRole("radio", { name: "Amate" }).check();
    await shot("tuyos", 5);
    await press("Ver más");
    await page.clock.runFor(800);
    await expect(page.getByRole("button", { name: "Descargar a Sol" })).toBeVisible();
    await shot("galeria", 4);
    await press("Ficha de Sol");
    await shot("ficha", 1);
    await press("Volver");
    await press("Volver");
    await press("Crear el mío");
    await mock(page, (be) => be.karaoke.characters.setFault("edge", "armR"));
    await press("Probar mi carpeta");
    await page.clock.runFor(600);
    await expect(page.getByText("Déjale un poco de aire.")).toBeVisible();
    await shot("crear", 0);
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
