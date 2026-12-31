// The way into the online rooms in a real browser: at each size and with larger letters, with only
// the keyboard, and that a secret stays out of what is seen.
import type { Page } from "@playwright/test";
import { covered, expect, mock, test, type OpenOptions } from "./fixtures";

type App = { open: (o: OpenOptions) => Promise<void> };
const INVITATION = `https://ymd-rooms.ana-cantos.workers.dev/#${"sala".repeat(5)}01.${"puerta".repeat(3)}0001.${"clave".repeat(8)}012`;
const LONG = "Asociación de Padres y Madres del Colegio San Marcos de Occidente, sede central";
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const title = (page: Page, name: string) => page.getByRole("heading", { level: 2, name });

/** In Karaoke, with a name for whoever sings first. */
async function start(page: Page, app: App, options: OpenOptions = {}) {
  await page.addInitScript(() => {
    const singing = { cast: ["Ana"], known: [], characters: ["kiri"] };
    localStorage.setItem("ymd.karaokeSinging", JSON.stringify(singing));
  });
  await app.open({ karaoke: "songs", cloudflare: "button", ...options });
  await page.getByTestId("nav-karaoke").click();
}
async function choose(page: Page, item: string) {
  await button(page, "Cantar en línea").click();
  await page.getByRole("menuitem", { name: new RegExp(`^${item}`) }).click();
  await expect(page.getByTestId("wings")).toBeVisible();
}

/** Nothing goes out at the sides, nor under what is at the side. */
async function fits(page: Page) {
  const out = await page.evaluate(() => {
    const main = document.getElementById("main")!;
    const { left, right } = main.getBoundingClientRect();
    const wide = [...main.querySelectorAll("button, p, h1, h2, h3, li, input, aside")]
      .filter((el) => !el.closest(".visually-hidden"))
      .filter((el) => {
        const at = el.getBoundingClientRect();
        return at.width > 0 && (at.left < left - 0.5 || at.right > right + 0.5);
      })
      .map((el) => el.textContent);
    const aside = main.querySelector("aside")?.getBoundingClientRect();
    const under = [...main.querySelectorAll("button, p, h2, li, input")]
      .filter((el) => !el.closest(".visually-hidden, aside"))
      .filter((el) => {
        const at = el.getBoundingClientRect();
        return (
          !!aside && at.right > aside.left + 0.5 && at.bottom > aside.top && at.top < aside.bottom
        );
      })
      .map((el) => `under: ${el.textContent}`);
    return [...wide, ...under, ...(main.scrollWidth > main.clientWidth + 1 ? ["main"] : [])];
  });
  expect(out).toEqual([]);
}
/** With the keyboard, until it gets to a control; each one that it goes through is in sight. */
async function reach(page: Page, name: string) {
  const there = button(page, name).last();
  for (let i = 0; i < 25; i++) {
    expect(await covered(page)).toBeNull();
    if (await there.evaluate((el) => el === document.activeElement)) return;
    await page.keyboard.press("Tab");
  }
  await expect(there).toBeFocused();
}

for (const [width, height, letters] of [
  [880, 560, 1],
  [1180, 760, 1],
  [1920, 1080, 1],
  [880, 560, 1.5],
  [1180, 760, 2],
]) {
  test(`every moment fits at ${width}×${height}, letters × ${letters}`, async ({ page, app }) => {
    test.slow();
    await page.setViewportSize({ width, height });
    await page.addInitScript((size) => {
      document.addEventListener("DOMContentLoaded", () => {
        document.documentElement.style.fontSize = `${size * 100}%`;
      });
    }, letters);
    await start(page, app);
    await choose(page, "Crear sala");
    await fits(page);
    if (letters === 1) await expect(button(page, "Conectar con Cloudflare")).toBeInViewport();

    // Several accounts, one of them with a long name, and then it fails.
    await mock(page, (be) => {
      be.rooms.server.setAccounts([
        { id: "a1", name: "Ana Cantos" },
        {
          id: "a2",
          name: "Asociación de Padres y Madres del Colegio San Marcos de Occidente, sede central",
        },
      ]);
      be.rooms.server.setFails("upload", "cloudflare_name_taken");
    });
    await button(page, "Conectar con Cloudflare").click();
    await expect(title(page, "¿En cuál cuenta va tu sala?")).toBeVisible();
    await fits(page);
    await page.getByRole("radio", { name: LONG }).check();
    await button(page, "Usar esta cuenta").click();
    await expect(title(page, "La sala no quedó lista")).toBeVisible();
    await fits(page);
    if (letters === 1) {
      await expect(page.getByRole("alert").getByRole("button").first()).toBeInViewport();
    }
    await button(page, "Volver a Karaoke").click();

    // The door of another room, which does not open.
    await choose(page, "Entrar a una sala");
    await page.getByLabel("Invitación", { exact: true }).fill(INVITATION);
    await expect(page.getByText(/^Lleva a/)).toBeVisible();
    await fits(page);
    if (letters === 1) await expect(button(page, "Entrar")).toBeInViewport({ ratio: 1 });
    await mock(page, (be) => be.rooms.setEntryFails("refused"));
    await button(page, "Entrar").click();
    await expect(title(page, "No te dejaron entrar")).toBeVisible();
    await fits(page);
    if (letters === 1) await expect(button(page, "Tocar otra vez")).toBeInViewport({ ratio: 1 });
    await button(page, "Volver a Karaoke").last().click();

    // The strip, with long news.
    await mock(page, (be) => be.rooms.setEntryFails(null));
    await choose(page, "Entrar a una sala");
    await page.getByLabel("Invitación", { exact: true }).fill(INVITATION);
    await button(page, "Entrar").click();
    await expect(title(page, "Tocando la puerta")).toBeVisible();
    // The door is on the screen before the room has an answer.
    await expect(() => mock(page, (be) => be.rooms.letIn())).toPass();
    await mock(page, (be) => be.rooms.hostSong());
    await page.getByTestId("nav-karaoke").click();
    await expect(page.getByRole("region", { name: "La sala" })).toBeVisible();
    await fits(page);
    await expect(button(page, "Volver a la sala")).toBeInViewport({ ratio: 1 });
  });
}

test("with only the keyboard: from the menu to the room", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await start(page, app);
  await reach(page, "Cantar en línea");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menuitem", { name: /^Crear sala/ })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(button(page, "Cantar en línea")).toBeFocused();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1, name: "Crear sala" })).toBeFocused();
  await reach(page, "Conectar con Cloudflare");
  await mock(page, (be) => be.rooms.server.setFails("upload", "cloudflare_failed"));
  await page.keyboard.press("Enter");
  // What was pressed goes away with each moment, and the keyboard never starts again from the top.
  await expect(title(page, "Acepta en el navegador")).toBeFocused();
  await expect(title(page, "La sala no quedó lista")).toBeFocused();
  await reach(page, "Reintentar");
  await mock(page, (be) => be.rooms.server.setFails("upload", null));
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("room")).toBeAttached();
});

test("with only the keyboard: to the door, and back", async ({ page, app }) => {
  await start(page, app);
  await reach(page, "Cantar en línea");
  await page.keyboard.press("Enter");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  const field = page.getByLabel("Invitación", { exact: true });
  await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(field).toBeFocused();
  await page.keyboard.type(INVITATION);
  await expect(page.getByText(/^Lleva a/)).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(title(page, "Tocando la puerta")).toBeFocused();
  await reach(page, "Cancelar");
  await page.keyboard.press("Enter");
  await expect(field).toBeFocused();
  await expect(field).toHaveValue(INVITATION);
});

test("going back opens the songs at their top", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await start(page, app, { rooms: "outdated" });
  // As with larger letters.
  await page.evaluate(() => (document.documentElement.style.fontSize = "200%"));
  await choose(page, "Crear sala");
  const top = () => page.locator("#main").evaluate((el) => el.scrollTop);
  await button(page, "Crear sala").scrollIntoViewIfNeeded();
  expect(await top()).toBeGreaterThan(50);
  await button(page, "Volver a Karaoke").click();
  await expect(button(page, "Agregar canción")).toBeInViewport({ ratio: 1 });
  expect(await top()).toBe(0);
});

test("whoever knocks is told in another section, and the keyboard gets to it", async ({
  page,
  app,
}) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await start(page, app, { rooms: "ready" });
  await choose(page, "Crear sala");
  await button(page, "Crear sala").click();
  await expect(page.getByTestId("room")).toBeAttached();
  await page.getByTestId("nav-catalog").click();
  await mock(page, (be) => void be.rooms.knock());
  await expect(page.getByText(/ quiere entrar a tu sala$/)).toBeVisible();
  await button(page, "Ver").focus();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("room")).toBeAttached();
  await expect(page.getByText(/ quiere entrar a tu sala$/)).toHaveCount(0);
});

test("the server is updated and removed from its window", async ({ page, app }) => {
  await start(page, app, { rooms: "outdated" });
  await choose(page, "Crear sala");
  await expect(page.getByText("Hay una versión más nueva de tu servidor")).toBeVisible();
  await button(page, "Volver a Karaoke").click();
  await button(page, "Cantar en línea").click();
  await page.getByRole("menuitem", { name: /^Mi servidor/ }).click();
  const dialog = page.getByRole("dialog", { name: "Mi servidor de salas" });
  await expect(dialog.getByRole("button", { name: "Actualizarlo" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(title(page, "Tu servidor quedó al día")).toBeVisible();
  await button(page, "Volver a Karaoke").last().click();
  await button(page, "Cantar en línea").click();
  await page.getByRole("menuitem", { name: /^Mi servidor/ }).click();
  await dialog.getByRole("button", { name: "Quitar mi servidor" }).click();
  await expect(title(page, "Tu servidor ya no está")).toBeVisible();
});

test("an invitation is not seen by whoever looks at the screen", async ({ page, app }) => {
  await start(page, app);
  await choose(page, "Entrar a una sala");
  const field = page.getByLabel("Invitación", { exact: true });
  await field.fill(INVITATION);
  await expect(page.getByText(/^Lleva a/)).toBeVisible();
  await expect(field).toHaveAttribute("type", "password");
  const seen = () => page.locator("body").innerText();
  expect(await seen()).toContain("ymd-rooms.ana-cantos.workers.dev");
  expect(await seen()).not.toContain("clave");
  await button(page, "Entrar").click();
  await expect(title(page, "Tocando la puerta")).toBeVisible();
  expect(await seen()).not.toContain("clave");
});

test("nothing turns with reduced motion", async ({ page, app }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await start(page, app);
  await choose(page, "Entrar a una sala");
  await page.getByLabel("Invitación", { exact: true }).fill(INVITATION);
  await button(page, "Entrar").click();
  await expect(title(page, "Tocando la puerta")).toBeVisible();
  const moving = () =>
    document.getAnimations().filter((one) => Number(one.effect?.getComputedTiming().duration) > 1)
      .length;
  await expect.poll(() => page.evaluate(moving)).toBe(0);
});
