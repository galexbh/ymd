// The albums of the Catálogo in a real browser: how many fit in the line, the focus with real
// dialogs, and what it looks like.
import type { Page } from "@playwright/test";
import { expect, mock, test } from "./fixtures";

const T0 = new Date("2026-12-31T15:00:00Z");

const strip = (page: Page) => page.getByTestId("album-strip");
const tiles = (page: Page) => page.getByRole("group", { name: "Álbumes" }).getByRole("button");
const tile = (page: Page, name: string) => tiles(page).filter({ hasText: name });
const all = (page: Page) => page.getByRole("button", { name: "Ver todos los álbumes" });
const newAlbum = (page: Page) => page.getByRole("button", { name: "Nuevo álbum" });
const rows = (page: Page) => page.getByTestId(/^catalog-row-/);
const heading = (page: Page, name: string) => page.getByRole("heading", { level: 1, name });
const select = (page: Page) => page.getByRole("button", { name: "Seleccionar", exact: true });
const box = (page: Page, title: string) =>
  page.getByRole("checkbox", { name: `Seleccionar ${title}` });
const bar = (page: Page) => page.getByRole("group", { name: "Selección" });
const sideways = (page: Page) =>
  page.locator("#main").evaluate((el) => el.scrollWidth - el.clientWidth);

async function row(page: Page, title: string, action: string) {
  await page.getByRole("button", { name: `Más acciones de ${title}` }).click();
  await page.getByRole("menuitem", { name: action }).click();
}

for (const colorScheme of ["light", "dark"] as const) {
  test(`an album is opened, and a file goes in another — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ albums: "some" });
    await page.getByTestId("nav-catalog").click();
    await tile(page, "Documentales").click();
    await expect(heading(page, "Documentales")).toBeVisible();
    await expect(rows(page)).toHaveCount(5);
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`catalogo-album-${colorScheme}.png`);

    await row(page, "Volcanes de Centroamérica desde el aire", "Agregar a un álbum");
    const dialog = page.getByRole("dialog", { name: "Agregar a un álbum" });
    await dialog.getByRole("checkbox", { name: "Familia" }).check();
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`catalogo-agregar-a-album-${colorScheme}.png`);
    await dialog.getByRole("button", { name: "Guardar" }).click();
    await expect(tile(page, "Familia")).toContainText("1 archivo");
  });

  test(`several files are selected — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ albums: "some" });
    await page.getByTestId("nav-catalog").click();
    await select(page).click();
    for (const title of ["Cómo hacer pan", "Rainy Lo-Fi", "The Art of"]) {
      await box(page, title).check();
    }
    await expect(bar(page)).toContainText("3 seleccionados");
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`catalogo-seleccion-${colorScheme}.png`);

    // Some of them are in two of the albums.
    await bar(page).getByRole("button", { name: "Agregar a un álbum" }).click();
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`catalogo-seleccion-albumes-${colorScheme}.png`);
    await page.keyboard.press("Escape");

    await tile(page, "Documentales").click();
    await expect(rows(page)).toHaveCount(5);
    await box(page, "Volcanes").check();
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`catalogo-seleccion-album-${colorScheme}.png`);
    await bar(page).getByRole("button", { name: "Quitar de este álbum" }).click();
    await expect(rows(page)).toHaveCount(4);
    await expect(bar(page)).toHaveCount(0);
    await expect(select(page)).toBeFocused();
  });

  test(`files are dropped in the open album — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ albums: "some" });
    await page.getByTestId("nav-catalog").click();
    await tile(page, "Documentales").click();
    await expect(rows(page)).toHaveCount(5);
    await mock(page, (be) => be.dragFiles());
    await expect(page.getByText("Suelta para agregar a «Documentales»")).toBeVisible();
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`catalogo-soltar-en-album-${colorScheme}.png`);
    await mock(page, (be) => be.dropFiles([{ name: "Ensayo de la banda.mp3" }]));
    await expect(rows(page)).toHaveCount(6);
    await expect(page.getByText("1 archivo agregado a «Documentales»")).toBeVisible();
    await expect(tile(page, "Documentales")).toContainText("6 archivos");
  });

  test(`the albums that do not fit are in a list — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ albums: "many" });
    await page.getByTestId("nav-catalog").click();
    await all(page).click();
    await expect(page.getByRole("option")).toHaveCount(14);
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`catalogo-ver-todos-${colorScheme}.png`);
  });
}

test("the line is always one line, with «Nuevo álbum» at the end", async ({ page, app }) => {
  await app.open({ albums: "many" });
  await page.getByTestId("nav-catalog").click();
  const counts: number[] = [];
  for (const width of [880, 1000, 1180, 1600]) {
    await page.setViewportSize({ width, height: 600 });
    const end = async (id: string) => {
      const box = await page.getByTestId(id).boundingBox();
      return box!.x + box!.width;
    };
    await expect
      .poll(async () => Math.abs((await end("album-new")) - (await end("catalog-ledger"))))
      .toBeLessThan(2);
    const boxes = await strip(page)
      .getByRole("button")
      .evaluateAll((buttons) => buttons.map((b) => b.getBoundingClientRect().toJSON()));
    const middles = boxes.map(({ top, height }) => Math.round(top + height / 2));
    expect(Math.max(...middles) - Math.min(...middles)).toBeLessThan(2);
    // None is over the next one.
    boxes.slice(1).forEach(({ left }, i) => expect(left).toBeGreaterThanOrEqual(boxes[i].right));
    counts.push(await tiles(page).count());
    const wide = await page.locator("#main").evaluate((el) => el.scrollWidth - el.clientWidth);
    expect(wide).toBe(0);
  }
  expect(counts[0]).toBeGreaterThanOrEqual(1);
  expect(counts).toEqual([...counts].sort((a, b) => a - b));
  expect(counts[3]).toBeGreaterThan(counts[0]);
});

test("with the largest text they fit too", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 600 });
  await app.open({ albums: "many" });
  await page.getByTestId("nav-settings").click();
  await page.evaluate(() => document.documentElement.style.setProperty("--font-scale", "1.25"));
  await page.getByTestId("nav-catalog").click();
  await expect(tiles(page).first()).toBeVisible();
  const [last] = (await all(page)
    .boundingBox()
    .then((box) => [box!])) as { x: number }[];
  const box = await tiles(page).last().boundingBox();
  expect(box!.x + box!.width).toBeLessThanOrEqual(last.x);
});

test("everything can be done with the keyboard", async ({ page, app }) => {
  await app.open({ albums: "many" });
  await page.getByTestId("nav-catalog").click();
  await expect(heading(page, "Catálogo")).toBeFocused();
  await page.getByRole("searchbox").focus();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await expect(select(page)).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(tiles(page).first()).toBeFocused();
  await page.keyboard.press("Space");
  await expect(heading(page, "Árboles y jardín")).toBeVisible();
  await expect(tiles(page).first()).toBeFocused();
  await expect(tiles(page).first()).toHaveAttribute("aria-pressed", "true");

  await all(page).focus();
  await page.keyboard.press("Enter");
  await page.keyboard.type("bici");
  await expect(page.getByRole("option")).toHaveCount(1);
  await page.keyboard.press("Enter");
  const long = "Los viajes de la familia por Centroamérica en bicicleta";
  await expect(heading(page, long)).toBeVisible();
  await expect(tile(page, long)).toBeFocused();

  // Tab leaves the list, and goes on from there.
  await all(page).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("combobox", { name: "Buscar un álbum" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("option")).toHaveCount(0);
  await expect(newAlbum(page)).toBeFocused();
});

test("the first album takes the focus with it, and deleting it leaves it in the title", async ({
  page,
  app,
}) => {
  await app.open();
  await page.getByTestId("nav-catalog").click();
  await expect(strip(page)).toHaveCount(0);
  await newAlbum(page).press("Enter");
  await page.keyboard.type("Familia");
  await page.keyboard.press("Enter");
  await expect(tile(page, "Familia")).toBeVisible();
  await expect(newAlbum(page)).toBeFocused();

  await row(page, "Cómo hacer pan de masa madre en casa", "Agregar a un álbum");
  await page.getByRole("checkbox", { name: "Familia" }).press("Space");
  await page.getByRole("button", { name: "Guardar" }).press("Enter");
  await expect(tile(page, "Familia")).toContainText("1 archivo");
  await tile(page, "Familia").click();
  await expect(rows(page)).toHaveCount(1);

  await page.getByRole("button", { name: "Borrar álbum" }).press("Enter");
  const dialog = page.getByRole("dialog", { name: "¿Borrar «Familia»?" });
  await dialog.getByRole("button", { name: "Borrar álbum" }).press("Enter");
  await expect(heading(page, "Catálogo")).toBeFocused();
  await expect(rows(page)).toHaveCount(20);
  await expect(strip(page)).toHaveCount(0);
});

test("the last file that leaves an album leaves the focus in the title", async ({ page, app }) => {
  await app.open({ albums: "some" });
  await page.getByTestId("nav-catalog").click();
  await tile(page, "Curso de cocina").click();
  await expect(rows(page)).toHaveCount(2);
  const baleadas = "Receta: baleadas hondureñas auténticas";
  await row(page, "Cómo hacer pan de masa madre en casa", "Quitar de este álbum");
  await expect(page.getByRole("button", { name: `Más acciones de ${baleadas}` })).toBeFocused();
  await row(page, baleadas, "Agregar a un álbum");
  await page.getByRole("checkbox", { name: "Curso de cocina" }).press("Space");
  await page.getByRole("button", { name: "Guardar" }).press("Enter");
  await expect(page.getByText("Este álbum está vacío")).toBeVisible();
  await expect(heading(page, "Curso de cocina")).toBeFocused();
});

test("an album made in the dialog of a file is ticked and in sight", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 600 });
  await app.open({ albums: "many" });
  await page.getByTestId("nav-catalog").click();
  await row(page, "Cómo hacer pan de masa madre en casa", "Agregar a un álbum");
  const dialog = page.getByRole("dialog", { name: "Agregar a un álbum" });
  await expect(dialog.getByRole("checkbox", { name: "Zumba" })).not.toBeInViewport();
  await dialog.getByRole("textbox", { name: "Nuevo álbum" }).fill("Zapatos");
  await page.keyboard.press("Enter");
  const made = dialog.getByRole("checkbox", { name: "Zapatos" });
  await expect(made).toBeChecked();
  await expect(made).toBeInViewport({ ratio: 1 });
});

test("the bar fits in the narrowest window, also with the largest text", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 600 });
  await app.open({ albums: "some" });
  await page.getByTestId("nav-catalog").click();
  await select(page).click();
  await box(page, "Cómo hacer pan").check();
  await tile(page, "Curso de cocina").click();
  await expect(rows(page)).toHaveCount(2);
  for (const scale of ["1", "1.25"]) {
    await page.evaluate(
      (to) => document.documentElement.style.setProperty("--font-scale", to),
      scale,
    );
    const main = (await page.locator("#main").boundingBox())!;
    const parts = [bar(page), ...(await bar(page).getByRole("button").all())];
    expect(parts).toHaveLength(4);
    for (const part of parts) {
      const at = (await part.boundingBox())!;
      expect(at.x).toBeGreaterThanOrEqual(main.x);
      expect(at.x + at.width).toBeLessThanOrEqual(main.x + main.width);
      expect(at.y + at.height).toBeLessThanOrEqual(main.y + main.height);
    }
    expect(await sideways(page)).toBe(0);
  }
});

test("files are selected with the keyboard, and the bar covers none", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 600 });
  await app.open({ albums: "some" });
  await page.getByTestId("nav-catalog").click();
  await expect(rows(page)).toHaveCount(20);
  await select(page).press("Enter");
  const boxes = page.getByRole("checkbox", { name: /^Seleccionar / });
  await expect(boxes).toHaveCount(20);
  await boxes.first().focus();
  for (let n = 0; n < 20; n++) {
    await expect(boxes.nth(n)).toBeFocused();
    await page.keyboard.press("Space");
    const at = (await boxes.nth(n).boundingBox())!;
    const over = (await bar(page).boundingBox())!;
    expect(at.y + at.height).toBeLessThanOrEqual(over.y);
    // The next box: what is between them is of this row.
    while (n < 19 && !(await boxes.nth(n + 1).evaluate((el) => el === document.activeElement))) {
      await page.keyboard.press("Tab");
    }
  }
  await expect(bar(page)).toContainText("20 seleccionados");

  // Going to the bar does not move the list: it is always in sight.
  const top = () => page.locator("#main").evaluate((el) => el.scrollTop);
  const before = await top();
  await bar(page).getByRole("button", { name: "Agregar a un álbum" }).focus();
  expect(await top()).toBe(before);
  await page.keyboard.press("Enter");
  const dialog = page.getByRole("dialog", { name: "Agregar a un álbum" });
  await dialog.getByRole("checkbox", { name: "Familia" }).press("Space");
  await dialog.getByRole("button", { name: "Guardar" }).press("Enter");
  await expect(page.getByText("Álbumes de 20 archivos guardados")).toBeVisible();
  await expect(select(page)).toBeFocused();
});

test("the box of a row is easy to press", async ({ page, app }) => {
  await app.open({ albums: "some" });
  await page.getByTestId("nav-catalog").click();
  await select(page).click();
  const label = page.locator("label", { has: box(page, "Rainy Lo-Fi") });
  const at = (await label.boundingBox())!;
  expect(Math.min(at.width, at.height)).toBeGreaterThanOrEqual(24);
  await page.mouse.click(at.x + at.width - 1, at.y + 1);
  await expect(box(page, "Rainy Lo-Fi")).toBeChecked();
});

test("Escape in the search clears it first, and then the selection", async ({ page, app }) => {
  await app.open({ albums: "some" });
  await page.getByTestId("nav-catalog").click();
  await select(page).click();
  await box(page, "Rainy Lo-Fi").check();
  await page.getByRole("searchbox").fill("pan");
  await expect(rows(page)).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("searchbox")).toHaveValue("");
  await expect(bar(page)).toContainText("1 seleccionado");
  await page.keyboard.press("Escape");
  await expect(bar(page)).toHaveCount(0);
});

test("Escape in the dialog closes it, and not the selection", async ({ page, app }) => {
  await app.open({ albums: "some" });
  await page.getByTestId("nav-catalog").click();
  await select(page).click();
  await box(page, "Rainy Lo-Fi").check();
  const dialog = page.getByRole("dialog", { name: "Agregar a un álbum" });
  // With the focus in it, and then with the focus nowhere.
  for (const press of [async () => {}, () => dialog.getByText("1 archivo").click()]) {
    await bar(page).getByRole("button", { name: "Agregar a un álbum" }).click();
    await press();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(bar(page)).toContainText("1 seleccionado");
  }
});

test("the signal cuts the long name of an album", async ({ page, app }) => {
  await app.open({ albums: "many" });
  await page.getByTestId("nav-catalog").click();
  await all(page).click();
  await page.getByRole("option", { name: /Los viajes/ }).click();
  await expect(page.getByText("Este álbum está vacío")).toBeVisible();
  const longest = "W".repeat(60);
  await page.getByRole("button", { name: "Cambiar nombre" }).click();
  await page.keyboard.press("Control+A");
  await page.keyboard.type(longest);
  await page.keyboard.press("Enter");
  await expect(heading(page, longest)).toBeVisible();
  await mock(page, (be) => be.dragFiles());
  const text = page.getByText(`Suelta para agregar a «${longest}»`);
  for (const width of [880, 1180]) {
    await page.setViewportSize({ width, height: 600 });
    await expect(text).toBeVisible();
    // In the widest one it fits whole.
    const isCut = await text.evaluate((el) => el.scrollWidth > el.clientWidth);
    expect(isCut).toBe(width === 880);
    const at = (await text.boundingBox())!;
    expect(at.x).toBeGreaterThanOrEqual(0);
    expect(at.x + at.width).toBeLessThanOrEqual(width);
    const wide = () => document.documentElement.scrollWidth - document.documentElement.clientWidth;
    expect(await page.evaluate(wide)).toBe(0);
    expect(await sideways(page)).toBe(0);
  }
});

// ───────────── In Recibir ─────────────

const LIST = "https://www.youtube.com/playlist?list=PLe2eList01";
const NAME = "Mix de estudio — Study Session Vol. 2";
const album = (page: Page) => page.getByRole("combobox", { name: "Álbum" });
const card = (page: Page) => page.getByTestId("accession-card");

async function probe(page: Page) {
  await page.getByTestId("home-url-input").fill(LIST);
  await page.getByTestId("home-url-input").press("Enter");
  await expect(card(page)).toBeVisible();
}

for (const colorScheme of ["light", "dark"] as const) {
  test(`a list makes an album with its name — ${colorScheme}`, async ({ page, app }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.clock.install({ time: T0 });
    await app.open({ albums: "some" });
    await page.getByTestId("home-url-input").fill(LIST);
    await page.getByTestId("home-url-input").press("Enter");
    await page.clock.runFor(1000);
    await expect(album(page)).toHaveValue("none");
    await album(page).click();
    const box = (await album(page).boundingBox())!;
    await expect(page).toHaveScreenshot(`recibir-albumes-${colorScheme}.png`, {
      clip: { x: box.x - 72, y: box.y - 16, width: box.width + 88, height: box.height + 320 },
    });
    await page.getByRole("option", { name: `Nuevo: ${NAME}` }).click();
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`recibir-album-${colorScheme}.png`);

    await page.getByTestId("home-ingest").click();
    await page.clock.runFor(120_000);
    await page.getByTestId("nav-catalog").click();
    await all(page).click();
    await expect(page.getByRole("option", { name: NAME })).toContainText("12 archivos");
  });
}

test("a new album for a download, with the keyboard and the longest name", async ({
  page,
  app,
}) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await app.open({ albums: "some" });
  await probe(page);
  // As wide as the letters of other systems.
  await page.evaluate(() => document.documentElement.style.setProperty("--font-sans", "Verdana"));
  await album(page).focus();
  for (const key of ["ArrowDown", "End", "Enter"]) await page.keyboard.press(key);
  const dialog = page.getByRole("dialog", { name: "Nuevo álbum" });
  await expect(dialog.getByRole("textbox", { name: "Nombre" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(album(page)).toBeFocused();
  await expect(album(page)).toHaveValue("none");

  await album(page).selectOption({ label: "Nuevo álbum…" });
  await page.keyboard.type("W".repeat(60));
  await page.keyboard.press("Enter");
  await expect(album(page)).toBeFocused();
  await expect(album(page)).toHaveValue(`new:${"W".repeat(60)}`);
  expect(await sideways(page)).toBe(0);
  // Also with the list open.
  await album(page).click();
  const option = (await page.getByRole("option", { name: /WWW/ }).boundingBox())!;
  expect(option.x).toBeGreaterThanOrEqual(0);
  expect(option.x + option.width).toBeLessThanOrEqual(880);
});

test("the long name of an album is cut", async ({ page, app }) => {
  await page.emulateMedia({ colorScheme: "light", reducedMotion: "reduce" });
  await app.open({ albums: "some" });
  await probe(page);
  await album(page).selectOption({ label: "Nuevo álbum…" });
  await page.keyboard.type("Los viajes de la familia por la costa norte, de Tela a Trujil");
  await page.keyboard.press("Enter");
  await page.getByTestId("home-url-input").focus();
  const box = (await album(page).boundingBox())!;
  await expect(page).toHaveScreenshot("recibir-album-largo.png", {
    clip: { x: box.x - 72, y: box.y - 8, width: box.width + 88, height: box.height + 16 },
  });
});
