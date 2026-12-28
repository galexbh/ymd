// Turning Telegram on: the two steps, how ymd finds the key, and what can go wrong.
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { calls, renderApp, type Harness } from "../../../app/__tests__/harness";
import { MOCK_BOT_KEY, type MockBackendOptions } from "../../../ipc/mock";

const card = () => screen.getByTestId("addon-telegram");
const dialog = () => screen.getByRole("dialog", { name: "Telegram" });
const button = (name: string | RegExp) => within(dialog()).getByRole("button", { name });
const press = ({ user }: Harness, name: string) => user.click(button(name));

async function open(options: MockBackendOptions = {}) {
  const app = await renderApp({ route: "addons", ...options });
  await app.user.click(card());
  return app;
}

/** Up to the first step. */
async function start(options?: MockBackendOptions) {
  const app = await open(options);
  await press(app, "Activar");
  await screen.findByRole("heading", { name: "Crea tu bot" });
  return app;
}

/** The person copies something and comes back to the window. */
async function copy({ be, tick }: Harness, text: string) {
  be.setClipboard(text);
  fireEvent.focus(window);
  await tick(0);
}

const opened = ({ be }: Harness) => calls(be, "plugin:opener|open_url").map((c) => c.args!.url);
const looks = ({ be }: Harness) => calls(be, "telegram_look_for_key").length;

describe("Telegram", () => {
  it("says what it does, and that it uses the internet, before turning it on", async () => {
    const app = await open();
    expect(within(card()).getByText("Desactivado")).toBeInTheDocument();
    expect(dialog()).toHaveAccessibleDescription(/un bot de Telegram que es solo tuyo/);
    expect(within(dialog()).getByText("Este add-on usa internet")).toBeInTheDocument();
    expect(within(dialog()).getByText("50 MB")).toBeInTheDocument();
    expect(button("Activar")).toHaveFocus();
    expect(looks(app)).toBe(0);
  });

  it("goes from the bot to the account by itself", async () => {
    const app = await start();
    const { be, tick } = app;
    expect(button("Abrir BotFather")).toHaveFocus();
    await press(app, "Abrir BotFather");
    expect(opened(app)).toEqual(["https://t.me/botfather?startapp"]);

    await copy(app, MOCK_BOT_KEY);
    expect(await screen.findByRole("heading", { name: "Vincula tu cuenta" })).toBeInTheDocument();
    expect(within(dialog()).getByText("Clave guardada")).toBeInTheDocument();
    expect(within(card()).getByText("Falta vincular tu cuenta")).toBeInTheDocument();
    await waitFor(() => expect(button("Abrir mi bot")).toBeEnabled());
    // It stops looking at the clipboard.
    const before = looks(app);
    await copy(app, "otra cosa");
    expect(looks(app)).toBe(before);

    await press(app, "Abrir mi bot");
    expect(opened(app)[1]).toBe(be.snapshot().telegram.link);
    await tick(2000);
    expect(within(dialog()).getByText("Ana (@ana_demo)")).toBeInTheDocument();
    expect(within(dialog()).getByText("@ymd_k7p3x_bot")).toBeInTheDocument();
    expect(within(card()).getByText("Activado")).toBeInTheDocument();
    await press(app, "Abrir el chat");
    expect(opened(app)[2]).toBe("https://t.me/ymd_k7p3x_bot");
  });

  it("the key never reaches the window", async () => {
    const app = await start();
    await copy(app, MOCK_BOT_KEY);
    await screen.findByRole("heading", { name: "Vincula tu cuenta" });
    expect(document.body.innerHTML).not.toContain(MOCK_BOT_KEY);
    expect(JSON.stringify(app.be.events)).not.toContain(MOCK_BOT_KEY);
    expect(calls(app.be, "plugin:clipboard-manager|read_text")).toHaveLength(0);
  });

  it("gives a name for the bot that is probably free, to copy", async () => {
    const app = await start();
    const name = within(dialog()).getByText(/^ymd_[a-z0-9]{6}_bot$/).textContent!;
    await app.user.click(button(`Copiar ${name}`));
    expect(await navigator.clipboard.readText()).toBe(name);
    await app.user.click(button("Copiar ymd"));
    expect(await navigator.clipboard.readText()).toBe("ymd");
  });

  it("a key that is wrong is told, and another one goes on", async () => {
    const app = await start();
    app.be.setTelegramRefuses("telegram_key");
    await copy(app, MOCK_BOT_KEY);
    expect(await screen.findByText("Esa clave no funciona")).toBeInTheDocument();
    // It stays while there is no other.
    await copy(app, "hola");
    expect(screen.getByText("Esa clave no funciona")).toBeInTheDocument();
    app.be.setTelegramRefuses(null);
    await copy(app, MOCK_BOT_KEY.replace("AAE", "BBE"));
    expect(await screen.findByRole("heading", { name: "Vincula tu cuenta" })).toBeInTheDocument();
  });

  it("without a connection it says so and tries again", async () => {
    const app = await start();
    app.be.setTelegramRefuses("telegram_unreachable");
    await copy(app, MOCK_BOT_KEY);
    expect(await screen.findByText("No se pudo conectar con Telegram")).toBeInTheDocument();
    expect(screen.getByText(/ymd vuelve a intentarlo solo/)).toBeInTheDocument();
    app.be.setTelegramRefuses(null);
    fireEvent.focus(window);
    expect(await screen.findByRole("heading", { name: "Vincula tu cuenta" })).toBeInTheDocument();
  });

  it("asks less and less while Telegram does not answer well", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"], shouldAdvanceTime: true });
    try {
      const app = await start();
      app.be.setTelegramRefuses("telegram_failed");
      app.be.setClipboard(MOCK_BOT_KEY);
      const before = looks(app);
      await act(() => vi.advanceTimersByTimeAsync(60_000));
      // At 1, 3, 7, 15 and 31 s, more or less, and then each 30 s.
      expect(looks(app) - before).toBeLessThanOrEqual(7);
      app.be.setTelegramRefuses(null);
      await act(() => vi.advanceTimersByTimeAsync(30_000));
      expect(screen.getByRole("heading", { name: "Vincula tu cuenta" })).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });

  it("by hand, it does not promise to try by itself", async () => {
    const app = await start();
    await press(app, "Pegar la clave a mano");
    app.be.setTelegramRefuses("telegram_unreachable");
    await app.user.type(within(dialog()).getByLabelText("Clave del bot"), `${MOCK_BOT_KEY}{Enter}`);
    expect(await screen.findByText("No se pudo conectar con Telegram")).toBeInTheDocument();
    expect(screen.queryByText(/ymd vuelve a intentarlo solo/)).toBeNull();
  });

  it("a bot of another program is refused", async () => {
    const app = await start();
    app.be.setTelegramRefuses("telegram_busy");
    await copy(app, MOCK_BOT_KEY);
    expect(await screen.findByText("Este bot ya lo usa otro programa")).toBeInTheDocument();
    expect(within(card()).getByText("Desactivado")).toBeInTheDocument();
  });

  it("the key can be written by hand, and then nobody looks at the clipboard", async () => {
    const app = await start();
    await press(app, "Pegar la clave a mano");
    const field = within(dialog()).getByLabelText("Clave del bot");
    expect(field).toHaveAttribute("type", "password");
    expect(field).toHaveFocus();
    expect(button("Guardar")).toBeDisabled();
    const before = looks(app);
    await copy(app, MOCK_BOT_KEY);
    expect(looks(app)).toBe(before);

    await app.user.type(field, "nada{Enter}");
    expect(await screen.findByText("Esa clave no funciona")).toBeInTheDocument();
    await app.user.clear(field);
    await app.user.type(field, `${MOCK_BOT_KEY}{Enter}`);
    expect(await screen.findByRole("heading", { name: "Vincula tu cuenta" })).toBeInTheDocument();
  });

  it("in macOS it only looks when the person comes back", async () => {
    const app = await start({ platform: "macos" });
    expect(screen.getByText(/cópiala y vuelve a esta ventana/)).toBeInTheDocument();
    expect(looks(app)).toBe(0);
    await copy(app, MOCK_BOT_KEY);
    expect(await screen.findByRole("heading", { name: "Vincula tu cuenta" })).toBeInTheDocument();
  });

  it("closing it stops everything, and it goes on from where it was", async () => {
    const app = await start();
    await press(app, "Cancelar");
    const before = looks(app);
    await copy(app, MOCK_BOT_KEY);
    expect(looks(app)).toBe(before);
    expect(card()).toHaveFocus();

    await app.user.click(card());
    await press(app, "Activar");
    await screen.findByRole("heading", { name: "Vincula tu cuenta" });
    await waitFor(() => expect(app.be.snapshot().telegram.link).not.toBeNull());
    await app.user.keyboard("{Escape}");
    await waitFor(() => expect(app.be.snapshot().telegram.link).toBeNull());
    await app.user.click(card());
    expect(dialog()).toHaveAccessibleDescription(/@ymd_k7p3x_bot. Falta que pulses Iniciar/);
    await press(app, "Vincular");
    await waitFor(() => expect(app.be.snapshot().telegram.link).not.toBeNull());
  });

  it("an address that expired can be asked for again", async () => {
    const app = await open({ telegram: "unlinked" });
    await press(app, "Vincular");
    await waitFor(() => expect(button("Abrir mi bot")).toBeEnabled());
    const old = app.be.snapshot().telegram.link;
    await app.tick(10 * 60_000);
    expect(screen.getByText("El enlace ya no sirve")).toBeInTheDocument();
    expect(button("Nuevo enlace")).toHaveFocus();
    await press(app, "Nuevo enlace");
    await waitFor(() => expect(button("Abrir mi bot")).toBeEnabled());
    expect(app.be.snapshot().telegram.link).not.toBe(old);
  });

  it("says when the connection goes while it waits", async () => {
    const app = await open({ telegram: "unlinked" });
    await press(app, "Vincular");
    await waitFor(() => expect(button("Abrir mi bot")).toBeEnabled());
    act(() => app.be.troubleLinking("telegram_unreachable"));
    expect(await screen.findByText(/ymd lo sigue intentando/)).toBeInTheDocument();
  });

  it("a bot that another program takes sends back to the first step", async () => {
    const app = await open({ telegram: "unlinked" });
    await press(app, "Vincular");
    await waitFor(() => expect(button("Abrir mi bot")).toBeEnabled());
    act(() => app.be.troubleLinking("telegram_busy"));
    expect(await screen.findByRole("heading", { name: "Crea tu bot" })).toBeInTheDocument();
    await app.tick(0);
    expect(screen.getByText("Este bot ya lo usa otro programa")).toBeInTheDocument();
  });

  it("without a keychain it says how long the key lasts", async () => {
    const app = await start({ noKeychain: true });
    await copy(app, MOCK_BOT_KEY);
    expect(await screen.findByText("La clave dura hasta que cierres ymd")).toBeInTheDocument();
    expect(screen.queryByText("Clave guardada")).toBeNull();
  });

  it("says when the account has to be linked again the next time", async () => {
    const app = await open({ telegram: "on" });
    expect(screen.queryByText("ymd no pudo guardar tu cuenta")).toBeNull();
    act(() => app.be.loseAccount());
    expect(await screen.findByText("ymd no pudo guardar tu cuenta")).toBeInTheDocument();
  });

  it("turning it off asks first, and starts again from the beginning", async () => {
    const app = await open({ telegram: "on" });
    await press(app, "Desactivar");
    let ask = screen.getByRole("dialog", { name: "¿Desactivar Telegram?" });
    expect(ask).toHaveAccessibleDescription(/borra la clave de este equipo/);
    await app.user.click(within(ask).getByRole("button", { name: "Cancelar" }));
    expect(calls(app.be, "telegram_off")).toHaveLength(0);

    await press(app, "Desactivar");
    ask = screen.getByRole("dialog", { name: "¿Desactivar Telegram?" });
    await app.user.click(within(ask).getByRole("button", { name: "Desactivar" }));
    await waitFor(() => expect(within(card()).getByText("Desactivado")).toBeInTheDocument());
    expect(screen.queryByRole("dialog", { name: "¿Desactivar Telegram?" })).toBeNull();
    expect(button("Activar")).toBeInTheDocument();
    expect(app.be.snapshot().telegram.bot).toBeNull();
  });

  it("a keychain that does not let go of the key is told", async () => {
    const app = await open({ telegram: "on" });
    app.be.setTelegramOffFails(true);
    await press(app, "Desactivar");
    const ask = screen.getByRole("dialog", { name: "¿Desactivar Telegram?" });
    await app.user.click(within(ask).getByRole("button", { name: "Desactivar" }));
    expect(await within(ask).findByText("No se pudo borrar la clave")).toBeInTheDocument();
    app.be.setTelegramOffFails(false);
    await app.user.click(within(ask).getByRole("button", { name: "Desactivar" }));
    await waitFor(() => expect(within(card()).getByText("Desactivado")).toBeInTheDocument());
  });
});
