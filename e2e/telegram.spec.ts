// The Telegram add-on in a real browser: from nothing to a file on the phone, and what the
// smallest window shows. The simulated person does what each step asks.
import { expect, test } from "./fixtures";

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
