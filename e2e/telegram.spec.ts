// The Telegram add-on in a real browser: from nothing to a file on the phone, and what the
// smallest window shows. The simulated person does what each step asks.
import { expect, test, troubleChat } from "./fixtures";

test("from creating the bot to sending a file", async ({ page, app }) => {
  await app.open();
  await page.getByTestId("nav-addons").click();
  await page.getByTestId("addon-telegram").click();
  const dialog = page.getByRole("dialog", { name: "Telegram" });
  await dialog.getByRole("button", { name: "Activar" }).click();
  await expect(dialog.getByRole("heading", { name: "Crea tu bot" })).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Abrir BotFather" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(dialog.getByRole("heading", { name: "Vincula tu cuenta" })).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Abrir mi bot" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(dialog.getByText("Ana (@ana_demo)")).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Abrir el chat" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("addon-telegram")).toBeFocused();

  await page.getByTestId("nav-catalog").click();
  const song = page.getByTestId(/^catalog-row-/).filter({ hasText: "Live at the Blue Room" });
  await song.getByRole("button", { name: /^Más acciones de / }).click();
  await page.getByRole("menuitem", { name: "Enviar a Telegram" }).click();
  await expect(song.getByRole("status")).toContainText("Enviando a Telegram");
  await expect(page.getByText("Enviado a Telegram")).toBeVisible();
});

test("every step fits in the smallest window", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await app.open();
  await page.getByTestId("nav-addons").click();
  await page.getByTestId("addon-telegram").click();
  const dialog = page.getByRole("dialog", { name: "Telegram" });
  const main = async (name: string) => {
    const button = dialog.getByRole("button", { name });
    await button.scrollIntoViewIfNeeded();
    await expect(button).toBeInViewport({ ratio: 1 });
    const wide = await dialog.evaluate((el) => el.scrollWidth > el.clientWidth);
    expect(wide).toBe(false);
    return button;
  };
  await (await main("Activar")).click();
  await dialog.getByRole("button", { name: "Pegar la clave a mano" }).click();
  await expect(dialog.getByLabel("Clave del bot")).toBeFocused();
  await main("Abrir BotFather");
});

test("once on, it says how to ask from the phone without scrolling", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await app.open({ telegram: "on" });
  await page.getByTestId("nav-addons").click();
  await page.getByTestId("addon-telegram").click();
  const dialog = page.getByRole("dialog", { name: "Telegram" });
  for (const text of [/^Comparte con tu bot el enlace/, /hasta 24 h/, /\/formato en el chat/]) {
    await expect(dialog.getByText(text)).toBeInViewport({ ratio: 1 });
  }
  await expect(dialog.getByRole("button", { name: "Abrir el chat" })).toBeFocused();
});

test("a chat that stopped is told on the shelf and connected again", async ({ page, app }) => {
  await page.setViewportSize({ width: 880, height: 560 });
  await app.open({ telegram: "on" });
  await page.getByTestId("nav-addons").click();
  const card = page.getByTestId("addon-telegram");
  await expect(card).toContainText("Activado");
  await troubleChat(page, "telegram_busy");
  await expect(card).toContainText("No recibe enlaces");

  await card.click();
  const dialog = page.getByRole("dialog", { name: "Telegram" });
  await expect(dialog.getByRole("alert")).toContainText("Otro programa está usando tu bot");
  const again = dialog.getByRole("button", { name: "Volver a conectar" });
  await expect(again).toBeInViewport({ ratio: 1 });
  await again.press("Enter");
  await expect(dialog.getByRole("alert")).toBeHidden();
  await expect(dialog.getByRole("button", { name: "Abrir el chat" })).toBeFocused();
  await expect(card).toContainText("Activado");
});

test("a large video keeps its action, with the reason", async ({ page, app }) => {
  await app.open({ telegram: "on" });
  await page.getByTestId("nav-catalog").click();
  const video = page.getByTestId(/^catalog-row-/).first();
  await video.getByRole("button", { name: /^Más acciones de / }).click();
  const send = page.getByRole("menuitem", { name: /Enviar a Telegram/ });
  await expect(send).toHaveAttribute("aria-disabled", "true");
  await expect(send).toContainText("Pesa más de 50 MB");
  await expect(page.getByRole("menu")).toBeInViewport({ ratio: 1 });
});
