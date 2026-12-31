// «Agregar archivos» in a real browser: where the button is, what the notices say and the focus.
import type { Page } from "@playwright/test";
import { expect, mock, test } from "./fixtures";

const T0 = new Date("2026-12-31T15:00:00Z");

const add = (page: Page) => page.getByRole("button", { name: "Agregar archivos" });
const rows = (page: Page) => page.getByTestId(/^catalog-row-/);

async function clear(page: Page) {
  await page.getByRole("button", { name: "Vaciar catálogo" }).click();
  const dialog = page.getByRole("dialog", { name: "¿Vaciar el catálogo?" });
  await expect(dialog).toContainText("Los archivos se quedan en tus carpetas.");
  await dialog.getByRole("button", { name: "Vaciar catálogo" }).click();
  await expect(page.getByText("El catálogo está vacío")).toBeVisible();
}

for (const colorScheme of ["light", "dark"] as const) {
  test(`some files are added and others are not — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready" });
    await page.getByTestId("nav-catalog").click();
    await mock(page, (be) =>
      be.setPicked([
        { name: "Ensayo de la banda.mp3" },
        { name: "vacaciones.jpg", refused: "not_media" },
        { name: "clase.mp4", refused: "file_damaged" },
        { name: "Cumpleaños de Ana.mp4", kind: "video" },
      ]),
    );
    await add(page).click();
    await expect(rows(page).nth(0)).toContainText("Ensayo de la banda");
    await expect(rows(page).nth(1)).toContainText("Cumpleaños de Ana");
    await expect(page.getByText("2 archivos agregados")).toBeVisible();
    const refused =
      "vacaciones.jpg no es un audio ni un video. clase.mp4 está dañado o incompleto.";
    await expect(page.getByText(refused)).toBeVisible();
    await expect(add(page)).toBeFocused();
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`catalogo-agregados-${colorScheme}.png`);
    // What was refused waits until it is read.
    await page.clock.runFor(10_000);
    await expect(page.getByText("2 archivos agregados")).toBeHidden();
    await expect(page.getByText(refused)).toBeVisible();
  });

  test(`an empty catalog offers to add files — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await app.open({ scenario: "ready" });
    await page.getByTestId("nav-catalog").click();
    await clear(page);
    await expect(add(page)).toHaveCount(1);
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`catalogo-vacio-${colorScheme}.png`);
    // It goes from the card to the header, and the focus with it.
    await add(page).press("Enter");
    await expect(rows(page)).toHaveCount(2);
    await expect(add(page)).toHaveCount(1);
    await expect(add(page)).toBeFocused();
  });
}

for (const colorScheme of ["light", "dark"] as const) {
  test(`files that are dropped on the window are added — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ scenario: "ready" });
    await page.getByTestId("nav-settings").click();
    const signal = page.getByText("Suelta para agregar al Catálogo");
    await mock(page, (be) => be.dragFiles());
    await expect(signal).toBeInViewport({ ratio: 1 });
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`soltar-archivos-${colorScheme}.png`);
    await mock(page, (be) =>
      be.dropFiles([{ name: "Ensayo de la banda.mp3" }, { name: "fotos", refused: "not_media" }]),
    );
    await expect(signal).toBeHidden();
    await expect(page.getByRole("heading", { name: "Catálogo" })).toBeFocused();
    await expect(rows(page).first()).toContainText("Ensayo de la banda");
    await expect(page.getByText("1 archivo agregado")).toBeVisible();
    await expect(page.getByText("fotos no es un audio ni un video.")).toBeVisible();
  });
}

test("with a question open nothing can be dropped", async ({ page, app }) => {
  await app.open({ scenario: "ready" });
  await page.getByTestId("nav-catalog").click();
  const first = await rows(page).first().textContent();
  await page.getByRole("button", { name: "Vaciar catálogo" }).click();
  await mock(page, (be) => be.dragFiles());
  await expect(page.getByTestId("drop-files")).toHaveCount(0);
  await mock(page, (be) => be.dropFiles([{ name: "Ensayo de la banda.mp3" }]));
  await page.getByRole("dialog").getByRole("button", { name: "Cancelar" }).click();
  await expect(rows(page).first()).toHaveText(first!);
  await expect(page.getByText("1 archivo agregado")).toHaveCount(0);
});

test("closing the dialog leaves everything as it was", async ({ page, app }) => {
  await app.open({ scenario: "ready" });
  await page.getByTestId("nav-catalog").click();
  const first = await rows(page).first().textContent();
  await mock(page, (be) => be.setPicked(null));
  await add(page).press("Enter");
  await expect(add(page)).toBeFocused();
  await expect(rows(page).first()).toHaveText(first!);
});

test("an added video gets its text without a word about a site", async ({ page, app }) => {
  await app.open({ scenario: "complete" });
  await page.getByTestId("nav-catalog").click();
  await add(page).click();
  const video = rows(page).filter({ hasText: "Cumpleaños de Ana" });
  await video.getByRole("button", { name: /^Más acciones de / }).click();
  await expect(page.getByRole("menuitem", { name: "Volver a descargar" })).toHaveCount(0);
  await page.getByRole("menuitem", { name: "Transcribir" }).click();
  const dialog = page.getByRole("dialog", { name: "Transcribir" });
  await expect(dialog).toContainText("los subtítulos (.srt) y el texto (.txt)");
  await expect(dialog).not.toContainText("sitio");
  await dialog.getByRole("button", { name: "Transcribir" }).click();
  await expect(page.getByText("Texto guardado")).toBeVisible();
});

test("in the narrowest window the button stays at the end, and long names fit", async ({
  page,
  app,
}) => {
  await page.setViewportSize({ width: 880, height: 600 });
  await app.open({ scenario: "ready" });
  await page.getByTestId("nav-catalog").click();
  const end = async (id: string) => {
    const box = await page.getByTestId(id).boundingBox();
    return box!.x + box!.width;
  };
  const apart = (await end("catalog-add")) - (await end("catalog-ledger"));
  expect(Math.abs(apart)).toBeLessThan(2);
  await mock(page, (be) =>
    be.setPicked([{ name: `${"nombre_sin_espacios".repeat(12)}.jpg`, refused: "not_media" }]),
  );
  await add(page).click();
  const text = page.getByText(/no es un audio ni un video/);
  await expect(text).toBeInViewport({ ratio: 1 });
  expect(await text.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
});
