// The notice of a song that is prepared, in the running app. In the window it is tested with the
// preparation, in `screens/karaoke/__tests__/prepare.test.tsx`.
import { act, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../../ipc/commands";
import type { KaraokeLyricsFrom } from "../../ipc/types";
import { useKaraoke } from "../../store/karaoke";
import type * as UpdateNotice from "../updateNotice";
import { renderApp, type Harness } from "./harness";

const notifySystem = vi.hoisted(() => vi.fn(async (_title: string, _body: string) => {}));
vi.mock("../updateNotice", async (orig) => ({
  ...(await orig<typeof UpdateNotice>()),
  notifySystem,
}));

const TITLE = "Martes de Lluvia - Paraguas";

/** Prepares it from outside the Catálogo until it ends. */
async function run({ be, tick }: Harness, kind: "written" | "draft" = "written") {
  const { id } = be.snapshot().history.find((h) => h.title === TITLE)!;
  const lyrics: KaraokeLyricsFrom = { kind };
  await act(() => api.karaokePrepare({ itemId: id, lyrics }).then(() => {}));
  await tick(8000);
  return id;
}

describe("karaoke notice", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    notifySystem.mockClear();
  });

  it("in the background, tells the system what there is to do", async () => {
    const app = await renderApp({ karaoke: "songs" });
    vi.spyOn(document, "hasFocus").mockReturnValue(false);
    vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    await run(app);
    await waitFor(() => expect(notifySystem).toHaveBeenCalledTimes(1));
    expect(notifySystem).toHaveBeenLastCalledWith("Lista para cantar", TITLE);
    await run(app, "draft");
    await waitFor(() => expect(notifySystem).toHaveBeenCalledTimes(2));
    expect(notifySystem).toHaveBeenLastCalledWith("Falta revisar la letra", TITLE);
  });

  it("says nothing about a song that was removed meanwhile", async () => {
    const app = await renderApp({ karaoke: "songs" });
    vi.spyOn(api, "karaokeSongs").mockResolvedValue([]);
    await run(app);
    expect(screen.queryByText("Lista para cantar")).toBeNull();
    expect(notifySystem).not.toHaveBeenCalled();
  });

  it("starting the app again finds what was being prepared, and what failed", async () => {
    const app = await renderApp({ karaoke: "songs" });
    const { id } = app.be.snapshot().history.find((h) => h.title === TITLE)!;
    const lyrics = { kind: "written" } as const;
    await act(() => api.karaokePrepare({ itemId: id, lyrics }).then(() => {}));
    await app.tick(700);
    act(() => useKaraoke.setState({ byItem: {} }));
    await act(() => useKaraoke.getState().load());
    expect(useKaraoke.getState().byItem[id].stage).toBe("audio");
    await app.tick(8000);
    expect(useKaraoke.getState().byItem).toEqual({});
  });
});
