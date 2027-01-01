// Turning Telegram on: how to use it, its steps, how ymd finds the key, and what can go wrong, also
// with the chat once it is on.
import { act, configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { calls, renderApp, type Harness } from "../../../app/__tests__/harness";
import { MOCK_API, MOCK_BOT_KEY, type MockBackendOptions } from "../../../ipc/mock";
import type { ErrorCode } from "../../../ipc/types";
import { useNav } from "../../../store/nav";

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
async function start(options?: MockBackendOptions, way = "Con bot") {
  const app = await open(options);
  await press(app, "Activar");
  await app.user.click(within(dialog()).getByRole("radio", { name: way }));
  await press(app, "Continuar");
  await screen.findByRole("heading", { name: "Crea tu bot" });
  return app;
}

/** The person copies something and comes back to the window. */
async function copy({ be, tick }: Harness, text: string) {
  be.setClipboard(text);
  fireEvent.focus(window);
  await tick(0);
}

const opened = ({ be }: Harness) => calls(be, "open_link").map((c) => c.args!.url);
const looks = ({ be }: Harness) => calls(be, "telegram_look_for_key").length;

const LISTEN_MS = 600;

/** The account is linked, and the chat stopped for a reason. */
async function openStopped(code: ErrorCode) {
  const app = await open({ telegram: "on" });
  act(() => app.be.troubleChat(code));
  return app;
}

describe("the chat of Telegram", () => {
  it("says how to ask for a file, and what comes back", async () => {
    await open({ telegram: "on" });
    expect(dialog()).toHaveAccessibleDescription(/^Comparte con tu bot el enlace/);
    const text = dialog().textContent;
    expect(text).toContain("con ymd abierto o en segundo plano");
    expect(text).toContain("Telegram guarda tus enlaces hasta 24 h");
    expect(text).toContain("con sus botones y toca Pedir siempre así.");
    expect(text).toContain("50 MB. Un audio más grande llega en partes.");
    expect(within(dialog()).queryByRole("alert")).toBeNull();
  });

  it("names the button of the chat in the language of ymd", async () => {
    await open({ telegram: "on", settings: { language: "en" } });
    expect(within(dialog()).getByText(/then tap Always ask for this/)).toBeInTheDocument();
  });

  it.each([
    ["telegram_busy", "Otro programa está usando tu bot"],
    ["telegram_failed", "ymd dejó de recibir tus enlaces"],
  ] as const)("stopped by %s, it is told and can be connected again", async (code, title) => {
    const app = await openStopped(code);
    expect(within(dialog()).getByRole("alert")).toHaveTextContent(title);
    expect(within(card()).getByText("No recibe enlaces")).toBeInTheDocument();
    expect(within(card()).queryByText("Activado")).toBeNull();

    await press(app, "Volver a conectar");
    expect(button("Volver a conectar")).toBeDisabled();
    expect(button("Volver a conectar")).toHaveAttribute("aria-busy", "true");
    await app.tick(LISTEN_MS);
    expect(calls(app.be, "telegram_listen")).toHaveLength(1);
    expect(within(dialog()).queryByRole("alert")).toBeNull();
    expect(within(card()).getByText("Activado")).toBeInTheDocument();
    // The button that was pressed is gone.
    expect(button("Abrir el chat")).toHaveFocus();
  });

  it("says when it could not connect again, and lets the person try once more", async () => {
    const app = await openStopped("telegram_busy");
    app.be.setTelegramListenFails("telegram_failed");
    await press(app, "Volver a conectar");
    await app.tick(LISTEN_MS);
    const alert = within(dialog()).getByRole("alert");
    expect(alert).toHaveTextContent("No se pudo volver a conectar");
    expect(alert).toHaveTextContent("Telegram: it did not work");
    expect(within(card()).getByText("No recibe enlaces")).toBeInTheDocument();

    app.be.setTelegramListenFails(null);
    await press(app, "Volver a conectar");
    await app.tick(LISTEN_MS);
    expect(within(dialog()).queryByRole("alert")).toBeNull();
  });

  it("a new reason takes the place of the attempt that failed", async () => {
    const app = await openStopped("telegram_failed");
    app.be.setTelegramListenFails("telegram_failed");
    await press(app, "Volver a conectar");
    await app.tick(LISTEN_MS);
    act(() => app.be.troubleChat("telegram_key"));
    const alert = within(dialog()).getByRole("alert");
    expect(alert).toHaveTextContent("La clave de tu bot ya no funciona");
    expect(alert).not.toHaveTextContent("No se pudo volver a conectar");
  });

  it("without a connection there is nothing to press, and the shelf does not alarm", async () => {
    const app = await openStopped("telegram_unreachable");
    const notice = within(dialog()).getByText("Sin conexión con Telegram");
    expect(notice).toBeInTheDocument();
    expect(within(dialog()).queryByRole("alert")).toBeNull();
    expect(within(dialog()).queryByRole("button", { name: "Volver a conectar" })).toBeNull();
    expect(within(card()).getByText("Activado")).toBeInTheDocument();
    act(() => app.be.troubleChat(null));
    expect(notice).not.toBeInTheDocument();
  });

  it("a key that stopped working is changed by turning it off and on", async () => {
    const app = await openStopped("telegram_key");
    const alert = within(dialog()).getByRole("alert");
    expect(alert).toHaveTextContent("La clave de tu bot ya no funciona");
    expect(within(alert).queryByRole("button")).toBeNull();
    expect(within(card()).getByText("No recibe enlaces")).toBeInTheDocument();

    await press(app, "Desactivar");
    const ask = screen.getByRole("dialog", { name: "¿Desactivar Telegram?" });
    await app.user.click(within(ask).getByRole("button", { name: "Desactivar" }));
    await waitFor(() => expect(within(card()).getByText("Desactivado")).toBeInTheDocument());
    await press(app, "Activar");
    await press(app, "Continuar");
    await copy(app, MOCK_BOT_KEY.replace("AAE", "BBE"));
    await screen.findByRole("heading", { name: "Vincula tu cuenta" });
    act(() => app.be.pressStart());
    expect(within(card()).getByText("Activado")).toBeInTheDocument();
    expect(within(dialog()).queryByRole("alert")).toBeNull();
  });
});

describe("Telegram", () => {
  it("says what it does, and that it uses the internet, before turning it on", async () => {
    const app = await open();
    expect(within(card()).getByText("Desactivado")).toBeInTheDocument();
    expect(dialog()).toHaveAccessibleDescription(/un bot de Telegram que es solo tuyo/);
    expect(within(dialog()).getByText("Este add-on usa internet")).toBeInTheDocument();
    expect(
      within(dialog()).getByText(/los enlaces y los archivos pasan por los servidores/),
    ).toBeInTheDocument();
    // What it is mostly for goes first.
    const uses = within(dialog()).getAllByRole("heading", { level: 3 });
    expect(uses.map((use) => use.textContent)).toEqual(["Desde el teléfono", "Desde el Catálogo"]);
    expect(
      within(dialog()).getByText("50 MB. Con la API de Telegram, unos 2 GB"),
    ).toBeInTheDocument();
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
    await press(app, "Continuar");
    await screen.findByRole("heading", { name: "Vincula tu cuenta" });
    await waitFor(() => expect(app.be.snapshot().telegram.link).not.toBeNull());
    await app.user.keyboard("{Escape}");
    await waitFor(() => expect(app.be.snapshot().telegram.link).toBeNull());
    await app.user.click(card());
    expect(dialog()).toHaveAccessibleDescription(/@ymd_k7p3x_bot. Falta que pulses Iniciar/);
    await press(app, "Vincular");
    await waitFor(() => expect(app.be.snapshot().telegram.link).not.toBeNull());
  });

  it("asks for one address, also when React mounts the step twice (StrictMode)", async () => {
    configure({ reactStrictMode: true });
    try {
      const app = await open({ telegram: "unlinked" });
      await press(app, "Vincular");
      await waitFor(() => expect(button("Abrir mi bot")).toBeEnabled());
      expect(calls(app.be, "telegram_link")).toHaveLength(1);
    } finally {
      configure({ reactStrictMode: false });
    }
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
    expect(ask).toHaveAccessibleDescription(/borra tus claves de este equipo/);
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
    expect(await within(ask).findByText("No se pudieron borrar tus claves")).toBeInTheDocument();
    app.be.setTelegramOffFails(false);
    await app.user.click(within(ask).getByRole("button", { name: "Desactivar" }));
    await waitFor(() => expect(within(card()).getByText("Desactivado")).toBeInTheDocument());
  });
});

const API_MS = 1500;
const heading = (name: string) => within(dialog()).getByRole("heading", { name });
const said = (text: string | RegExp) => within(dialog()).getByText(text);
const idField = () => within(dialog()).getByLabelText("api_id");
const hashField = () => within(dialog()).getByLabelText("api_hash");

async function fill({ user }: Harness, id = MOCK_API.id, hash = MOCK_API.hash) {
  await user.clear(idField());
  await user.type(idField(), id);
  await user.clear(hashField());
  await user.type(hashField(), hash);
}

/** Up to the step of the API. */
async function startApi(options?: MockBackendOptions) {
  const app = await start(options, "Con bot y API");
  await copy(app, MOCK_BOT_KEY);
  await screen.findByRole("heading", { name: "Configura la API" });
  return app;
}

describe("how to use Telegram", () => {
  it("is asked before anything else, with what each way gives and asks for", async () => {
    const app = await open();
    await press(app, "Activar");
    const group = within(dialog()).getByRole("radiogroup", { name: "¿Cómo quieres usarlo?" });
    expect(group).toHaveAccessibleDescription(/ymd nunca entra a tu cuenta personal/);
    const bot = within(group).getByRole("radio", { name: "Con bot" });
    const large = within(group).getByRole("radio", { name: "Con bot y API" });
    expect(bot).toBeChecked();
    expect(bot).toHaveFocus();
    expect(bot).toHaveAccessibleDescription(/hasta 50 MB.*en partes.*en 2 pasos/);
    expect(large).toHaveAccessibleDescription(/unos 2 GB.*my\.telegram\.org.*en 3 pasos/);

    await app.user.keyboard("{ArrowDown}");
    expect(large).toBeChecked();
    expect(large).toHaveFocus();
    expect(looks(app)).toBe(0);
    await app.user.keyboard("{Enter}");
    expect(heading("Crea tu bot")).toBeInTheDocument();
    expect(said("Paso 1 de 3")).toBeInTheDocument();
  });

  it("with only the bot there are two steps, and no word of the API", async () => {
    const app = await start();
    expect(said("Paso 1 de 2")).toBeInTheDocument();
    await copy(app, MOCK_BOT_KEY);
    await screen.findByRole("heading", { name: "Vincula tu cuenta" });
    expect(said("Paso 2 de 2")).toBeInTheDocument();
    expect(said("Clave guardada")).toBeInTheDocument();
  });

  it("is remembered by whoever leaves it half way", async () => {
    const app = await startApi();
    await press(app, "Cancelar");
    act(() => useNav.getState().navigate("catalog"));
    act(() => useNav.getState().navigate("addons"));
    await app.user.click(card());
    await press(app, "Vincular");
    expect(heading("Configura la API")).toBeInTheDocument();
  });

  it("starts from the beginning once turned off", async () => {
    const app = await startApi();
    await press(app, "Cancelar");
    await app.user.click(card());
    await press(app, "Desactivar");
    const ask = screen.getByRole("dialog", { name: "¿Desactivar Telegram?" });
    await app.user.click(within(ask).getByRole("button", { name: "Desactivar" }));
    await waitFor(() => expect(within(card()).getByText("Desactivado")).toBeInTheDocument());
    await press(app, "Activar");
    expect(within(dialog()).getByRole("radio", { name: "Con bot" })).toBeChecked();
  });
});

describe("the API of Telegram", () => {
  it("is the step between the bot and the account", async () => {
    const app = await startApi();
    expect(said("Paso 2 de 3")).toBeInTheDocument();
    expect(button("Abrir my.telegram.org")).toHaveFocus();
    await press(app, "Abrir my.telegram.org");
    expect(opened(app)).toEqual(["https://my.telegram.org"]);

    expect(hashField()).toHaveAttribute("type", "password");
    expect(hashField()).toHaveAttribute("autocomplete", "off");
    expect(idField()).toHaveAttribute("inputmode", "numeric");
    expect(button("Guardar")).toBeDisabled();
    await fill(app);
    await press(app, "Guardar");
    expect(button("Guardar")).toHaveAttribute("aria-busy", "true");
    await app.tick(API_MS);
    expect(heading("Vincula tu cuenta")).toBeInTheDocument();
    expect(said("Paso 3 de 3")).toBeInTheDocument();
    expect(said("Clave y API guardadas")).toBeInTheDocument();
    await waitFor(() => expect(button("Abrir mi bot")).toHaveFocus());

    act(() => app.be.pressStart());
    expect(said("2 GB. Los audios y los videos llegan enteros.")).toBeInTheDocument();
    expect(said("En uso: archivos de hasta unos 2 GB.")).toBeInTheDocument();
  });

  it("gives a name for the app that Telegram takes, to copy", async () => {
    const app = await startApi();
    // Only letters and digits, from 5 to 32.
    const name = said(/^ymd[a-z0-9]{5}$/).textContent!;
    await app.user.click(button(`Copiar ${name}`));
    expect(await navigator.clipboard.readText()).toBe(name);
  });

  it.each([
    ["telegram_api", "Telegram no acepta esos datos"],
    ["telegram_unreachable", "No se pudo conectar con Telegram"],
    ["telegram_failed", "Algo falló con Telegram"],
  ] as const)("says what went wrong (%s) and lets the person try again", async (code, title) => {
    const app = await startApi();
    app.be.setTelegramApiFails(code);
    await fill(app);
    await press(app, "Guardar");
    await app.tick(API_MS);
    expect(within(dialog()).getByRole("alert")).toHaveTextContent(title);
    // What was typed stays, to correct it.
    expect(idField()).toHaveValue(MOCK_API.id);
    expect(button("Guardar")).toBeEnabled();

    app.be.setTelegramApiFails(null);
    await press(app, "Guardar");
    expect(within(dialog()).queryByRole("alert")).toBeNull();
    await app.tick(API_MS);
    expect(heading("Vincula tu cuenta")).toBeInTheDocument();
  });

  it("data that was not copied whole is told without a wait", async () => {
    const app = await startApi();
    await fill(app, MOCK_API.id, MOCK_API.hash.slice(1));
    await press(app, "Guardar");
    expect(await within(dialog()).findByRole("alert")).toHaveTextContent(/api_hash tiene 32/);
  });

  it("can be left out half way", async () => {
    const app = await startApi();
    await press(app, "Seguir solo con el bot");
    expect(heading("Vincula tu cuenta")).toBeInTheDocument();
    expect(said("Paso 2 de 2")).toBeInTheDocument();
    expect(said("Clave guardada")).toBeInTheDocument();
    await waitFor(() => expect(button("Abrir mi bot")).toHaveFocus());
    expect(calls(app.be, "telegram_set_api")).toHaveLength(0);
  });

  it("without a keychain it says how long the data lasts", async () => {
    await startApi({ noKeychain: true });
    expect(said(/duran hasta que cierres ymd/)).toBeInTheDocument();
  });

  it("can be set up later from the card, and removed", async () => {
    const app = await open({ telegram: "on" });
    expect(said("Para enviar archivos de hasta unos 2 GB. Es opcional.")).toBeInTheDocument();
    await press(app, "Configurar");
    expect(heading("Configura la API")).toBeInTheDocument();
    expect(within(dialog()).queryByText(/^Paso/)).toBeNull();
    expect(within(dialog()).queryByRole("button", { name: "Seguir solo con el bot" })).toBeNull();
    await press(app, "Cancelar");
    expect(button("Abrir el chat")).toHaveFocus();

    await press(app, "Configurar");
    await fill(app);
    await press(app, "Guardar");
    await app.tick(API_MS);
    expect(said("En uso: archivos de hasta unos 2 GB.")).toBeInTheDocument();
    expect(button("Abrir el chat")).toHaveFocus();
    // The data is nowhere in the window, nor in what ymd announces.
    expect(document.body.innerHTML).not.toContain(MOCK_API.hash);
    expect(JSON.stringify(app.be.events)).not.toContain(MOCK_API.hash);

    await press(app, "Quitar la API");
    await waitFor(() => expect(button("Configurar")).toBeInTheDocument());
    expect(said(/^50 MB\. Un audio más grande/)).toBeInTheDocument();
    expect(app.be.snapshot().telegram).toMatchObject({ stage: "on", api: "off" });
    await press(app, "Configurar");
    expect(idField()).toHaveValue("");
    expect(hashField()).toHaveValue("");
  });

  it("says when Telegram stops taking it, and the bot goes on", async () => {
    const app = await open({ telegram: "on", telegramApi: "on" });
    act(() => app.be.refuseTelegramApi());
    expect(said("Telegram rechazó los datos de la API")).toBeInTheDocument();
    expect(said(/ymd vuelve a 50 MB por archivo/)).toBeInTheDocument();
    expect(said(/^50 MB\. Un audio más grande/)).toBeInTheDocument();
    expect(within(card()).getByText("Activado")).toBeInTheDocument();
    await press(app, "Configurar");
    expect(heading("Configura la API")).toBeInTheDocument();
    await press(app, "Cancelar");

    await press(app, "Seguir solo con el bot");
    await waitFor(() =>
      expect(screen.queryByText("Telegram rechazó los datos de la API")).toBeNull(),
    );
    expect(button("Configurar")).toBeInTheDocument();
    expect(button("Abrir el chat")).toHaveFocus();
  });

  it.each([
    ["on", "Quitar la API"],
    ["refused", "Seguir solo con el bot"],
  ] as const)("a keychain that does not let go of it is told (%s)", async (telegramApi, name) => {
    const app = await open({ telegram: "on", telegramApi });
    app.be.setTelegramOffFails(true);
    await press(app, name);
    expect(await within(dialog()).findByText("No se pudo quitar la API")).toBeInTheDocument();
    app.be.setTelegramOffFails(false);
    await press(app, name);
    await waitFor(() => expect(button("Configurar")).toBeInTheDocument());
    expect(screen.queryByText("No se pudo quitar la API")).toBeNull();
  });
});
