// Sending to Telegram from the Catálogo: the menu, the row while it goes, and how it ends.
import { act, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { calls, choose, more, openMore, renderApp } from "../../../app/__tests__/harness";
import type { MockBackendOptions } from "../../../ipc/mock";
import type { HistoryItem } from "../../../ipc/types";
import { useNav } from "../../../store/nav";

const LIMIT = 50_000_000;
const row = (item: HistoryItem) => screen.getByTestId(`catalog-row-${item.id}`);
const notice = (item: HistoryItem) => screen.findByTestId(`catalog-send-${item.id}`);
const status = (item: HistoryItem) => within(row(item)).getByRole("status");
const send = (app: App, item: HistoryItem) => choose(app, item.title, "Enviar a Telegram");

async function catalog(opts: MockBackendOptions = {}) {
  const app = await renderApp({ route: "catalog", telegram: "on", ...opts });
  const history = app.be.snapshot().history.slice(0, 20);
  await screen.findByTestId(`catalog-row-${history[0].id}`);
  const pick = (kind: "video" | "audio", large: boolean) =>
    history.filter((h) => h.exists && h.kind === kind && h.size! > LIMIT === large);
  return {
    ...app,
    songs: pick("audio", false),
    long: pick("audio", true)[0],
    movie: pick("video", true)[0],
    gone: history.find((h) => !h.exists)!,
  };
}

type App = Awaited<ReturnType<typeof catalog>>;

describe("Enviar a Telegram", () => {
  for (const telegram of ["off", "unlinked"] as const) {
    it(`nothing of it shows while it is ${telegram}`, async () => {
      const app = await catalog({ telegram });
      const menu = await openMore(app, app.songs[0].title);
      expect(within(menu).queryByRole("menuitem", { name: /Telegram/ })).toBeNull();
    });
  }

  it("a file that is gone can't go", async () => {
    const app = await catalog();
    const menu = await openMore(app, app.gone.title);
    expect(within(menu).queryByRole("menuitem", { name: /Telegram/ })).toBeNull();
  });

  it("shows how far it is and ends in a notice that opens the chat", async () => {
    const app = await catalog();
    const { be, user, tick } = app;
    const [song] = app.songs;
    await send(app, song);
    await tick(1);
    expect(calls(be, "telegram_send").map((c) => c.args)).toEqual([{ itemId: song.id }]);
    expect(status(song)).toHaveTextContent(`${song.title}: Preparando el envío`);
    expect(more(song.title)).toHaveFocus();
    await tick(1500);
    expect(status(song)).toHaveTextContent("Enviando a Telegram");
    const name = `Avance del envío de ${song.title}`;
    const bar = within(row(song)).getByRole("progressbar", { name });
    expect(bar).toHaveAttribute("aria-valuenow", "20");
    await tick(5000);
    expect(within(row(song)).queryByRole("status")).toBeNull();
    expect(screen.getByText("Enviado a Telegram")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Abrir el chat" }));
    const [chat] = calls(be, "plugin:opener|open_url");
    expect(chat.args!.url).toBe("https://t.me/ymd_k7p3x_bot");
  });

  it("a long audio says in how many parts it arrives", async () => {
    const app = await catalog();
    const { long } = app;
    const parts = `Llega en ${Math.ceil(long.size! / 48_000_000)} partes`;
    const menu = await openMore(app, long.title);
    await app.user.click(
      within(menu).getByRole("menuitem", { name: `Enviar a Telegram ${parts}` }),
    );
    await app.tick(1);
    expect(row(long)).toHaveTextContent(parts);
  });

  it("a large video says why it can't", async () => {
    const app = await catalog();
    const menu = await openMore(app, app.movie.title);
    const item = within(menu).getByRole("menuitem", { name: /^Enviar a Telegram/ });
    expect(item).toHaveTextContent("Pesa más de 50 MB");
    expect(item).toHaveAttribute("aria-disabled", "true");
    await app.user.click(item);
    expect(menu).toBeInTheDocument();
    expect(calls(app.be, "telegram_send")).toHaveLength(0);
  });

  it("goes one at a time, and each can be canceled", async () => {
    const app = await catalog();
    const [first, second] = app.songs;
    await send(app, first);
    await send(app, second);
    await app.tick(1);
    expect(status(second)).toHaveTextContent("En cola para enviar");
    const stop = { name: `Cancelar el envío de ${first.title}` };
    await app.user.click(within(row(first)).getByRole("button", stop));
    await app.tick(1);
    expect(within(row(first)).queryByRole("status")).toBeNull();
    expect(more(first.title)).toHaveFocus();
    expect(status(second)).toHaveTextContent("Preparando el envío");
    await choose(app, second.title, "Cancelar el envío");
    await app.tick(1);
    expect(app.be.snapshot().sends).toEqual([]);
    expect(screen.queryByText("Enviado a Telegram")).toBeNull();
  });

  it("goes at the same time as a separation, and the button is for the one at work", async () => {
    const app = await catalog({ scenario: "complete" });
    const [song] = app.songs;
    await choose(app, song.title, "Transcribir");
    const dialog = within(await screen.findByRole("dialog"));
    await app.user.click(dialog.getByRole("button", { name: "Transcribir" }));
    await send(app, song);
    await app.tick(1);
    expect(within(row(song)).getAllByRole("status")).toHaveLength(2);
    const stop = within(row(song)).getAllByRole("button", { name: /^Cancelar/ });
    expect(stop.map((b) => b.getAttribute("aria-label"))).toEqual([
      `Cancelar la transcripción de ${song.title}`,
    ]);
    const menu = await openMore(app, song.title);
    expect(within(menu).getByRole("menuitem", { name: "Cancelar el envío" })).toBeVisible();
  });

  async function fail(app: App, code: Parameters<App["be"]["failSend"]>[1]) {
    const [song] = app.songs;
    await send(app, song);
    await app.tick(1);
    act(() => app.be.failSend(song.id, code, "Telegram: why"));
    return within(await notice(song));
  }

  it("a failure says what happened and can be tried again", async () => {
    const app = await catalog();
    const said = await fail(app, "telegram_unreachable");
    expect(said.getByText("No se pudo conectar con Telegram")).toBeInTheDocument();
    expect(said.getByText("Telegram: why")).toBeInTheDocument();
    await app.user.click(said.getByRole("button", { name: /^Reintentar/ }));
    await app.tick(1);
    const [song] = app.songs;
    expect(screen.queryByTestId(`catalog-send-${song.id}`)).toBeNull();
    expect(status(song)).toHaveTextContent("Preparando el envío");
  });

  it("a bot that is blocked leads to its chat", async () => {
    const app = await catalog();
    const said = await fail(app, "telegram_blocked");
    await app.user.click(said.getByRole("button", { name: /^Abrir el chat/ }));
    expect(calls(app.be, "plugin:opener|open_url")).toHaveLength(1);
    expect(said.getByRole("button", { name: /^Reintentar/ })).toBeInTheDocument();
  });

  it("a key that is of no use leads to Add-ons, and can be dismissed", async () => {
    const app = await catalog();
    const [song] = app.songs;
    const said = await fail(app, "telegram_key");
    expect(said.queryByRole("button", { name: /^Reintentar/ })).toBeNull();
    await app.user.click(said.getByRole("button", { name: /^Abrir Add-ons/ }));
    expect(useNav.getState().route).toBe("addons");
    act(() => useNav.getState().navigate("catalog"));
    const again = within(await notice(song));
    await app.user.click(again.getByRole("button", { name: /^Descartar|^Cerrar/ }));
    await app.tick(1);
    expect(screen.queryByTestId(`catalog-send-${song.id}`)).toBeNull();
  });

  it("taking the entry out of the catalog stops it", async () => {
    const app = await catalog();
    const [song] = app.songs;
    await send(app, song);
    await app.tick(1);
    await choose(app, song.title, "Borrar del catálogo");
    await app.tick(1);
    expect(app.be.snapshot().sends).toEqual([]);
  });
});
