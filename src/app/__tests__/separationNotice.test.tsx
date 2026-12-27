// The notice of a separation in the running app. What it shares with the transcripts is tested
// in `transcriptNotice.test.tsx`.
import { act, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../../ipc/commands";
import { useNav } from "../../store/nav";
import { useSeparations } from "../../store/separations";
import type * as UpdateNotice from "../updateNotice";
import { calls, renderApp, type Harness } from "./harness";

const notifySystem = vi.hoisted(() => vi.fn(async (_title: string, _body: string) => {}));
vi.mock("../updateNotice", async (orig) => ({
  ...(await orig<typeof UpdateNotice>()),
  notifySystem,
}));

function background(on: boolean) {
  vi.spyOn(document, "hasFocus").mockReturnValue(!on);
  vi.spyOn(document, "visibilityState", "get").mockReturnValue(on ? "hidden" : "visible");
}

/** Separates an entry from outside the Catálogo until it ends. */
async function run({ be, tick }: Harness, quality: "fast" | "best" = "fast") {
  const item = be.snapshot().history.find((h) => h.exists)!;
  const outputs = ["instrumental" as const, "vocals" as const];
  await act(() => api.separationStart({ itemId: item.id, outputs, quality }).then(() => {}));
  await tick(6000);
  return item;
}

describe("separation notice", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    notifySystem.mockClear();
  });

  it("in the window, opens what is finished or its folder", async () => {
    const app = await renderApp({ scenario: "complete" });
    background(false);
    const item = await run(app);
    const target = { kind: "separation", id: item.id, output: "instrumental" };
    await app.user.click(await screen.findByRole("button", { name: "Abrir carpeta" }));
    expect(calls(app.be, "open_item").slice(-1)[0].args!.target).toEqual({
      ...target,
      folder: true,
    });
    expect(notifySystem).not.toHaveBeenCalled();
  });

  it("a failure or a question leads to the Catálogo", async () => {
    const app = await renderApp({ scenario: "complete" });
    background(false);
    const item = await run(app, "best");
    expect(screen.getByText(`No se pudo separar «${item.title}»`)).toBeInTheDocument();
    expect(screen.getByText("Falta el Separador")).toBeInTheDocument();
    await run(app);
    await run(app);
    expect(screen.getByText("Confirma si quieres reemplazar archivos")).toBeInTheDocument();
    await app.user.click(screen.getAllByRole("button", { name: "Ver en el Catálogo" })[0]);
    expect(useNav.getState().route).toBe("catalog");
    expect(await screen.findByTestId(`catalog-separation-${item.id}`)).toBeInTheDocument();
  });

  it("in the background, tells the system", async () => {
    const app = await renderApp({ scenario: "complete" });
    background(true);
    const item = await run(app);
    await waitFor(() => expect(notifySystem).toHaveBeenCalledTimes(1));
    expect(notifySystem).toHaveBeenCalledWith("Separación guardada", item.title);
  });

  it("starting the app again finds what was waiting", async () => {
    const app = await renderApp({ scenario: "complete" });
    await run(app);
    const item = await run(app);
    act(() => useSeparations.setState({ byItem: {} }));
    await act(() => useSeparations.getState().load());
    expect(useSeparations.getState().byItem[item.id].stage).toBe("conflict");
    // an answer that comes late, when the run is gone, only refreshes the list
    await act(() => useSeparations.getState().resolve("run-0", true));
    expect(Object.keys(useSeparations.getState().byItem)).toHaveLength(1);
  });
});
