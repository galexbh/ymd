// Transcribing from the Catálogo in a real browser: the whole path, the keyboard, and the notices
// under a row in the narrowest window.
import type { Locator, Page } from "@playwright/test";
import { expect, test } from "./fixtures";

const row = (page: Page, title: string) =>
  page.getByTestId(/^catalog-row-/).filter({ hasText: title });

/** Opens the «⋯» of a row, or chooses one of its actions. */
const more = (row: Locator) => row.getByRole("button", { name: /^Más acciones de / });
async function choose(page: Page, row: Locator, action: string) {
  await more(row).click();
  await page.getByRole("menuitem", { name: action }).click();
}

/** A picture that is there, not only its place. It may take a moment to arrive. */
const loaded = (image: Locator) =>
  expect.poll(() => image.evaluate((i: HTMLImageElement) => i.naturalWidth)).toBeGreaterThan(0);

test("a video gets its text, one click away from the row", async ({ page, app }) => {
  await app.open({ scenario: "ready" });
  await page.getByTestId("nav-catalog").click();
  const video = row(page, "Cómo hacer pan de masa madre");
  await choose(page, video, "Transcribir");
  const dialog = page.getByRole("dialog", { name: "Transcribir" });
  await dialog.getByLabel("Idioma hablado").selectOption({ label: "Español" });
  await dialog.getByRole("button", { name: "Transcribir" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText("Texto guardado")).toBeVisible();
  await more(video).click();
  await expect(page.getByRole("menuitem", { name: "Abrir texto" })).toBeInViewport({ ratio: 1 });
});

test("with the keyboard, the focus stays on the row", async ({ page, app }) => {
  await app.open({ scenario: "ready", speed: 1 });
  await page.getByTestId("nav-catalog").click();
  const video = row(page, "Cómo hacer pan de masa madre");
  await more(video).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menuitem", { name: "Transcribir" })).toBeFocused();
  await page.keyboard.press("Enter");
  const dialog = page.getByRole("dialog", { name: "Transcribir" });
  await expect(dialog.getByLabel("Idioma hablado")).toBeFocused();
  await dialog.getByRole("button", { name: "Transcribir" }).press("Enter");
  await expect(more(video)).toBeFocused();
  await expect(video.getByRole("status")).toContainText("Buscando subtítulos");
  await video.getByRole("button", { name: /^Cancelar la transcripción de / }).press("Enter");
  await expect(video.getByRole("status")).toBeHidden();
  await expect(more(video)).toBeFocused();
});

test("a site without captions: installs the transcriber and goes on", async ({ page, app }) => {
  await app.open({ scenario: "ready" });
  await page.getByTestId("nav-catalog").click();
  const podcast = row(page, "Podcast Ep. 42");
  await choose(page, podcast, "Transcribir");
  await page.getByRole("dialog").getByRole("button", { name: "Transcribir" }).click();
  const notice = page.getByTestId(/^catalog-transcript-/);
  await notice.getByRole("button", { name: "Instalar y seguir" }).click();
  await expect(notice.getByRole("progressbar")).toBeVisible();
  await expect(page.getByText("Texto guardado")).toBeVisible();
  await expect(notice).toHaveCount(0);

  await page.getByTestId("nav-addons").click();
  const card = page.getByTestId("addon-transcriber");
  await expect(card).toContainText("Instalado");
  await card.click();
  await page.getByTestId("addon-remove-transcriber").click();
  const dialog = page.getByRole("dialog", { name: "Quitar Transcriptor" });
  await expect(dialog).toContainText("se liberan 709,1 MiB");
  await dialog.getByRole("button", { name: "Quitar" }).click();
  await expect(card).toContainText("Sin instalar");
});

test("a video in another language: installs the translator and goes on", async ({ page, app }) => {
  await app.open({ scenario: "ready" });
  await page.getByTestId("nav-catalog").click();
  const video = row(page, "Cómo hacer pan de masa madre");
  await choose(page, video, "Transcribir");
  const dialog = page.getByRole("dialog", { name: "Transcribir" });
  await dialog.getByLabel("Traducir a").selectOption({ label: "Francés" });
  await dialog.getByRole("button", { name: "Transcribir" }).click();
  const notice = page.getByTestId(/^catalog-transcript-/);
  await expect(notice).toContainText("Falta el Traductor");
  await expect(notice).toContainText("El texto original ya está guardado");
  await notice.getByRole("button", { name: "Instalar y seguir" }).click();
  await expect(page.getByText("Traducción guardada")).toBeVisible();
  await expect(notice).toHaveCount(0);

  await page.getByTestId("nav-addons").click();
  await page.getByTestId("addon-translator").click();
  const sheet = page.getByRole("dialog", { name: "Traductor" });
  await expect(sheet).toContainText("Inglés → Francés");
  for (const image of await sheet.getByRole("presentation").all()) {
    await loaded(image);
  }
});

test("a video with its text gets the captions in the picture", async ({ page, app }) => {
  await app.open({ scenario: "ready" });
  await page.getByTestId("nav-catalog").click();
  const video = row(page, "Conferencia: El futuro");
  const ask = async () => {
    await choose(page, video, "Transcribir");
    const dialog = page.getByRole("dialog", { name: "Transcribir" });
    await dialog.getByRole("checkbox", { name: /^Guardar también el video/ }).check();
    await expect(dialog).toContainText("Este archivo ya tiene su texto.");
    await expect(dialog.getByLabel("Idioma hablado")).toBeHidden();
    await dialog.getByRole("button", { name: "Hacer el video" }).click();
    await expect(dialog).toBeHidden();
  };
  await ask();
  const status = video.getByRole("status");
  await expect(status).toContainText("Poniendo los subtítulos");
  await video.getByRole("button", { name: /^Cancelar el video de / }).click();
  await expect(status).toBeHidden();

  await ask();
  await expect(page.getByText("Video con subtítulos guardado")).toBeVisible();
  await expect(page.getByRole("button", { name: "Abrir video" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Abrir carpeta" })).toBeVisible();
  // There is one now, and it is not replaced without asking.
  await ask();
  const notice = page.getByTestId(/^catalog-transcript-/);
  await expect(notice).toContainText("(subtítulos es).mp4");
  await notice.getByRole("button", { name: "Descartar" }).click();
  await expect(notice).toHaveCount(0);
  await more(video).click();
  await expect(page.getByRole("menuitem", { name: "Abrir texto" })).toBeVisible();
});

test("the dialog fits the smallest window with every field", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await app.open({ scenario: "ready" });
  await page.getByTestId("nav-catalog").click();
  await choose(page, row(page, "Cómo hacer pan de masa madre"), "Transcribir");
  const dialog = page.getByRole("dialog", { name: "Transcribir" });
  await dialog.getByLabel("Traducir a").selectOption({ label: "Francés" });
  await expect(dialog.getByRole("button", { name: "Transcribir" })).toBeInViewport({ ratio: 1 });
});

test("the add-on's sheet fits the smallest window, and gives the focus back", async ({
  page,
  app,
}) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await app.open({ scenario: "ready" });
  await page.keyboard.press("Control+5");
  const card = page.getByTestId("addon-transcriber");
  await card.press("Enter");
  const sheet = page.getByRole("dialog", { name: "Transcriptor" });
  await expect(page.getByTestId("addon-install-transcriber")).toBeInViewport({ ratio: 1 });
  const spill = await sheet.evaluate((el) =>
    [el, ...el.querySelectorAll("*")].some(
      (x) => x.scrollWidth > x.clientWidth + 1 && getComputedStyle(x).overflowX === "auto",
    ),
  );
  expect(spill).toBe(false);
  for (const image of await sheet.getByRole("presentation").all()) {
    await loaded(image);
  }
  await page.keyboard.press("Escape");
  await expect(card).toBeFocused();
});

for (const width of [880, 1174]) {
  test(`the notices take the whole row at ${width}px`, async ({ page, app }) => {
    await page.setViewportSize({ width, height: 760 });
    await app.open({ scenario: "ready" });
    await page.getByTestId("nav-catalog").click();
    for (const title of ["Conferencia: El futuro", "Podcast Ep. 42"]) {
      await choose(page, row(page, title), "Transcribir");
      await page.getByRole("dialog").getByRole("button", { name: "Transcribir" }).click();
    }
    const notices = page.getByTestId(/^catalog-transcript-/);
    await expect(notices).toHaveCount(2);
    await expect(notices.first()).toContainText("Ya hay archivos con esos nombres");
    await expect(notices.last()).toContainText("Falta el Transcriptor");
    await expect(notices.last()).toContainText("El sitio no tiene subtítulos que sirvan");
    const spill = await page.getByTestId("catalog-ledger").evaluate((el) => {
      const wrap = el.parentElement!;
      return wrap.scrollWidth - wrap.clientWidth;
    });
    expect(spill).toBeLessThanOrEqual(0);
    const right = (at: Locator) => at.evaluate((el) => el.getBoundingClientRect().right);
    const edge = await right(page.getByTestId("catalog-ledger"));
    for (const notice of await notices.all()) {
      expect(Math.abs((await right(notice.locator("td"))) - edge)).toBeLessThan(2);
    }

    await notices.first().getByRole("button", { name: "Reemplazar" }).click();
    await notices.last().getByRole("button", { name: "Descartar aviso" }).click();
    await expect(notices).toHaveCount(0);
  });
}
