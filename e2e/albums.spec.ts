// The albums of the Catálogo in a real browser: how many fit in the line, the focus with real
// dialogs, and what it looks like.
import type { Page } from "@playwright/test";
import { expect, test } from "./fixtures";

const T0 = new Date("2026-12-31T15:00:00Z");

const strip = (page: Page) => page.getByTestId("album-strip");
const tiles = (page: Page) => page.getByRole("group", { name: "Álbumes" }).getByRole("button");
const tile = (page: Page, name: string) => tiles(page).filter({ hasText: name });
const all = (page: Page) => page.getByRole("button", { name: "Ver todos los álbumes" });
const newAlbum = (page: Page) => page.getByRole("button", { name: "Nuevo álbum" });
const rows = (page: Page) => page.getByTestId(/^catalog-row-/);
const heading = (page: Page, name: string) => page.getByRole("heading", { level: 1, name });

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
