// The notice of a file for Telegram in the running app. What it shares with the others is tested
// in `transcriptNotice.test.tsx`.
import { act, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../../ipc/commands";
import { useNav } from "../../store/nav";
import { useTelegram } from "../../store/telegram";
import type * as UpdateNotice from "../updateNotice";
import { renderApp } from "./harness";

const notifySystem = vi.hoisted(() => vi.fn(async (_title: string, _body: string) => {}));
vi.mock("../updateNotice", async (orig) => ({
  ...(await orig<typeof UpdateNotice>()),
  notifySystem,
}));

/** Sends an entry from outside the Catálogo. */
async function start() {
  const app = await renderApp({ telegram: "on" });
  const item = app.be.snapshot().history.find((h) => h.exists && h.kind === "audio")!;
  await act(() => api.telegramSend(item.id).then(() => {}));
  await app.tick(1);
  return { ...app, item };
}

describe("Telegram notice", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    notifySystem.mockClear();
  });

  it("in the background, tells the system that it arrived", async () => {
    const { tick, item } = await start();
    vi.spyOn(document, "hasFocus").mockReturnValue(false);
    vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    await tick(8000);
    await waitFor(() => expect(notifySystem).toHaveBeenCalledTimes(1));
    expect(notifySystem).toHaveBeenCalledWith("Enviado a Telegram", item.title);
  });

  it("a failure leads to the Catálogo", async () => {
    const { be, user, item } = await start();
    act(() => be.failSend(item.id, "telegram_failed"));
    expect(await screen.findByText(`No se pudo enviar «${item.title}»`)).toBeInTheDocument();
    expect(screen.getByText("Algo falló con Telegram")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Ver en el Catálogo" }));
    expect(useNav.getState().route).toBe("catalog");
    expect(await screen.findByTestId(`catalog-send-${item.id}`)).toBeInTheDocument();
  });

  it("starting the app again finds what was on its way", async () => {
    const { item } = await start();
    act(() => useTelegram.setState({ status: null, byItem: {} }));
    await act(() => useTelegram.getState().load());
    expect(useTelegram.getState().status?.stage).toBe("on");
    expect(useTelegram.getState().byItem[item.id].stage).toBe("preparing");
  });
});
