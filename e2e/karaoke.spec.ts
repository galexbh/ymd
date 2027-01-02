// Karaoke in a real browser: from the Catálogo to the song, the keyboard, and every window size.
import type { Page } from "@playwright/test";
import { covered, expect, mock, test } from "./fixtures";

const song = (page: Page, title: string) =>
  page.getByRole("button", { name: new RegExp(`^${title}`) });
const start = (page: Page) => page.getByRole("button", { name: "Empezar", exact: true });

test("a song of the Catálogo is prepared once and sung", async ({ page, app }) => {
  await app.open({ karaoke: "songs" });
  await page.getByTestId("nav-catalog").click();
  const row = page.getByTestId(/^catalog-row-/).filter({ hasText: "Martes de Lluvia" });
  const more = row.getByRole("button", { name: /^Más acciones de / });
  await more.click();
  await page.getByRole("menuitem", { name: "Cantar" }).click();
  const dialog = page.getByRole("dialog", { name: "Preparar la canción" });
  await expect(dialog.getByRole("radio", { name: /^Buscar la letra/ })).toBeChecked();
  await dialog.getByRole("button", { name: "Preparar" }).click();
  await expect(dialog).toBeHidden();
  await expect(row.getByRole("status")).toContainText("Separando la voz");
  await expect(page.getByText("Lista para cantar")).toBeVisible();
  // The second time there is nothing to ask.
  await more.click();
  await page.getByRole("menuitem", { name: "Cantar" }).click();
  await start(page).click();
  await expect(page.getByTestId("sing")).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Secciones" })).toBeHidden();
  await expect(page.getByTestId("sing-line")).toHaveText(/Esta\s*noche/);
});

test("lyrics are found with the keyboard and used", async ({ page, app }) => {
  await app.open({ karaoke: "songs" });
  await page.getByTestId("nav-catalog").click();
  await page.getByRole("button", { name: /^Más acciones de Martes de Lluvia/ }).click();
  await page.getByRole("menuitem", { name: "Cantar" }).click();
  const dialog = page.getByRole("dialog", { name: "Preparar la canción" });
  await dialog.getByRole("button", { name: "Buscar otra" }).press("Enter");
  await expect(dialog.getByRole("button", { name: "Preparar" })).toBeDisabled();
  await dialog.getByRole("textbox", { name: "Título y artista" }).fill("Paraguas");
  await page.keyboard.press("Enter");
  const same = dialog.getByRole("radio", { name: /Dura lo mismo/ });
  await expect(same).toBeChecked();
  await same.focus();
  await page.keyboard.press("ArrowDown");
  await expect(dialog.getByRole("radio", { name: /en vivo/ })).toBeChecked();
  // The choice of where they come from is another one.
  await expect(dialog.getByRole("radio", { name: /^Buscar la letra/ })).toBeChecked();
  await dialog.getByRole("button", { name: "Preparar" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText("Lista para cantar")).toBeVisible();
});

test("singing goes with the keyboard alone", async ({ page, app }) => {
  await app.open({ karaoke: "songs", speed: 1 });
  await page.getByTestId("nav-karaoke").click();
  await song(page, "Taller Kirie").focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Antes de cantar" })).toBeFocused();
  await page.getByRole("textbox", { name: /turno 1$/ }).focus();
  await page.keyboard.type("Ana");
  await page.keyboard.press("Enter");
  const sing = page.getByTestId("sing");
  await expect(sing).toHaveAttribute("data-phase", "playing");
  await page.keyboard.press("Space");
  await expect(sing).toHaveAttribute("data-phase", "paused");
  await expect(page.getByRole("button", { name: "Seguir" })).toBeFocused();
  // Space on «Seguir» is that button, and not another pause.
  await page.keyboard.press("Space");
  await expect(sing).toHaveAttribute("data-phase", "counting");
  await expect(sing).toHaveAttribute("data-phase", "playing");
  const voice = page.getByRole("slider", { name: "Voz original" });
  await voice.focus();
  await page.keyboard.press("ArrowRight");
  await expect(voice).toHaveValue("25");
  await page.keyboard.press("Escape");
  await expect(sing).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Karaoke" })).toBeFocused();
});

test("the noise is chosen with the keyboard, for each microphone", async ({ page, app }) => {
  await app.open({ karaoke: "songs", speed: 1 });
  await page.getByTestId("nav-karaoke").click();
  await song(page, "Taller Kirie").click();
  const noise = page.getByRole("switch", { name: /^Reducir ruido/ });
  const level = page.getByRole("meter", { name: "Qué tan fuerte te oye" });
  const microphone = page.getByRole("combobox", { name: "Micrófono" });
  const clean = () => mock(page, (be) => be.snapshot().karaoke.clean);
  await expect(level).toBeVisible();
  await expect(noise).toBeChecked();
  // The bar is there before the microphone is open.
  await expect.poll(clean).toBe(true);
  await microphone.focus();
  for (let i = 0; i < 5; i++) {
    await page.keyboard.press("Tab");
    if (await noise.evaluate((el) => el === document.activeElement)) break;
  }
  await expect(noise).toBeFocused();
  await page.keyboard.press("Space");
  await expect(noise).not.toBeChecked();
  await expect(noise).toBeFocused();
  // The bar is of what is heard now.
  await expect.poll(clean).toBe(false);
  await expect(level).toBeVisible();

  await microphone.selectOption({ label: "Micrófono integrado" });
  await expect(noise).toBeChecked();
  await microphone.selectOption({ label: "Sin micrófono, sin puntos" });
  await expect(noise).toHaveCount(0);
  await microphone.selectOption({ label: "Micrófono (Audífonos con cable)" });
  await expect(noise).not.toBeChecked();
  // ymd is opened again.
  await app.open({ karaoke: "songs", speed: 1 });
  await page.getByTestId("nav-karaoke").click();
  await song(page, "Taller Kirie").click();
  await expect(noise).not.toBeChecked();
  await start(page).click();
  await expect(page.getByTestId("sing")).toHaveAttribute("data-phase", "playing");
  expect(await clean()).toBe(false);
});

test("two people sing in turns, and it says who won", async ({ page, app }) => {
  // Twelve times faster there is no time to draw a stage that moves; singing.spec.ts looks at it.
  await page.emulateMedia({ reducedMotion: "reduce" });
  await app.open({ karaoke: "songs", speed: 12 });
  await page.getByTestId("nav-karaoke").click();
  await song(page, "Taller Kirie").click();
  await expect(page.getByRole("meter", { name: "Qué tan fuerte te oye" })).toBeVisible();
  const name = (n: number) => page.getByRole("textbox", { name: new RegExp(`turno ${n}$`) });
  await name(1).fill("Ana");
  await page.getByRole("button", { name: "Agregar a alguien" }).click();
  await expect(name(2)).toBeFocused();
  await page.keyboard.type("Luis");
  await start(page).click();
  await expect(page.getByTestId("sing")).toContainText("después, Luis");
  const next = page.getByRole("group", { name: "Le toca a Luis" });
  await expect(next).toBeVisible({ timeout: 15_000 });
  await expect(start(page)).toBeFocused();
  await page.keyboard.press("Enter");
  const results = page.getByRole("group", { name: "Resultados" });
  await expect(results).toBeVisible({ timeout: 15_000 });
  await expect(results.getByRole("listitem")).toHaveCount(2);
  await results.getByRole("button", { name: "Otra canción" }).click();
  await expect(song(page, "Taller Kirie")).toContainText("mejor marca");
});

test("a song without the original voice only has to be started", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await app.open({ karaoke: "songs", speed: 1 });
  await page.getByTestId("nav-karaoke").click();
  await song(page, "Gato en Casa").press("Enter");
  await expect(page.getByText("Esta versión no trae la voz original")).toBeInViewport({ ratio: 1 });
  await expect(page.getByRole("meter")).toHaveCount(0);
  await expect(start(page)).toBeInViewport({ ratio: 1 });
  await start(page).press("Enter");
  await expect(page.getByTestId("sing")).toHaveAttribute("data-phase", "playing");
  await expect(page.getByTestId("sing-line")).toBeInViewport({ ratio: 1 });
  await expect(page.getByTestId("sing").locator("canvas")).toHaveCount(0);
  await expect(page.getByRole("slider", { name: "Voz original" })).toHaveCount(0);
});

test("a draft is corrected and sung", async ({ page, app }) => {
  await app.open({ karaoke: "songs" });
  await page.getByTestId("nav-karaoke").click();
  await song(page, "Dos Manos").click();
  const line = (n: number) => page.getByRole("textbox", { name: `Línea ${n}`, exact: true });
  await expect(line(7)).toBeVisible();
  await expect(page.getByText("1 línea por revisar de 12")).toBeVisible();
  await page.getByRole("button", { name: "Escuchar la línea 7", exact: true }).click();
  await expect(page.getByText(/por revisar/)).toHaveCount(0);
  await line(1).fill("Esta noche el papel se levanta");
  await line(1).press("End");
  await line(1).press("Enter");
  await expect(line(2)).toBeFocused();
  await page.keyboard.type("y nadie se va");
  await page.getByRole("button", { name: "Guardar y cantar" }).click();
  await start(page).click();
  await expect(page.getByTestId("sing-line")).toHaveText(/levanta/);
});

for (const [width, height] of [
  [880, 560],
  [1180, 760],
  [1920, 1080],
]) {
  test(`everything fits at ${width}×${height}`, async ({ page, app }) => {
    await page.setViewportSize({ width, height });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await app.open({ karaoke: "songs", speed: 1 });
    const sideways = () =>
      page.evaluate(() => {
        const main = document.getElementById("main")!;
        return Math.max(
          main.scrollWidth - main.clientWidth,
          document.documentElement.scrollWidth - window.innerWidth,
        );
      });
    await page.getByTestId("nav-karaoke").click();
    await expect(page.getByTestId("karaoke-songs")).toBeVisible();
    expect(await sideways()).toBeLessThanOrEqual(0);

    await song(page, "Dos Manos").click();
    await expect(page.getByRole("list", { name: "Letra" })).toBeVisible();
    expect(await sideways()).toBeLessThanOrEqual(0);
    await expect(page.getByRole("button", { name: "Guardar y cantar" })).toBeInViewport({
      ratio: 1,
    });

    await page.getByRole("button", { name: "Volver a Karaoke" }).click();
    await song(page, "Kilómetro Nueve").click();
    await expect(page.getByRole("meter")).toBeVisible();
    expect(await sideways()).toBeLessThanOrEqual(0);
    // Under the bar, as far in as what is over it.
    const noise = (await page.getByRole("switch", { name: /^Reducir ruido/ }).boundingBox())!;
    const level = (await page.getByTestId("mic-level").boundingBox())!;
    expect(noise.y).toBeGreaterThanOrEqual(level.y + level.height);
    expect(Math.abs(noise.x - level.x)).toBeLessThanOrEqual(1);
    await start(page).scrollIntoViewIfNeeded();
    await start(page).click();
    const line = page.getByTestId("sing-line");
    await expect(line).toBeInViewport({ ratio: 1 });
    await expect(page.getByTestId("sing-next")).toBeInViewport({ ratio: 1 });
    // The notes never cover the lyrics.
    const notes = (await page.getByTestId("notes").boundingBox())!;
    expect(notes.height).toBeGreaterThan(150);
    expect(notes.y + notes.height).toBeLessThanOrEqual((await line.boundingBox())!.y);
    // Some titles are as long as the whole window.
    const title = page.getByTestId("sing").getByText(/^Kilómetro Nueve/);
    await title.evaluate((el) => (el.textContent = `${el.textContent} `.repeat(4)));
    await expect(page.getByRole("slider", { name: "Voz original" })).toBeInViewport({ ratio: 1 });
    expect(await sideways()).toBeLessThanOrEqual(0);
    // Read from the sofa: large, and larger where there is room.
    const size = await line.evaluate((el) => Number.parseFloat(getComputedStyle(el).fontSize));
    expect(size).toBeGreaterThanOrEqual(width < 1180 ? 28 : 32);
    if (width === 1180) expect(size).toBeLessThanOrEqual(36);

    await page.keyboard.press("Escape");
    await page.getByTestId("nav-catalog").click();
    await page.getByRole("button", { name: /^Más acciones de Martes de Lluvia/ }).click();
    await page.getByRole("menuitem", { name: "Cantar" }).click();
    const dialog = page.getByRole("dialog", { name: "Preparar la canción" });
    await dialog.getByRole("radio", { name: /^Pegar la letra/ }).check();
    await dialog.getByRole("textbox").fill("la la");
    await expect(dialog.getByRole("button", { name: "Preparar" })).toBeInViewport({ ratio: 1 });
  });
}

test("the line being corrected is never under the title strip", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await app.open({ karaoke: "songs" });
  await page.getByTestId("nav-karaoke").click();
  await song(page, "Dos Manos").click();
  await expect(page.getByRole("list", { name: "Letra" })).toBeVisible();
  const hidden: string[] = [];
  for (const key of ["Tab", "Shift+Tab"]) {
    for (let i = 0; i < 30; i++) {
      await page.keyboard.press(key);
      const name = await covered(page);
      if (name) hidden.push(`${key} ${i}: ${name}`);
    }
  }
  expect(hidden).toEqual([]);
});
