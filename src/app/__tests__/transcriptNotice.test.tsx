// The notice of a transcript in the running app: a toast in the window, a system notification
// in the background, and nothing twice.
import { act, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../../ipc/commands";
import { useNav } from "../../store/nav";
import { useSettings } from "../../store/settings";
import { useTranscripts } from "../../store/transcripts";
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

/** Transcribes an entry from outside the Catálogo until it ends. */
async function run({ be, tick }: Harness, kind: "free" | "taken" | "bare") {
  const item = be.snapshot().history.find((h) => {
    if (kind === "taken") return h.transcript;
    return h.exists && !h.transcript && (h.extractor === "youtube") === (kind === "free");
  })!;
  await act(() =>
    api
      .transcriptStart({
        itemId: item.id,
        language: null,
        useCaptions: true,
        translateTo: null,
        video: false,
      })
      .then(() => {}),
  );
  await tick(5000);
  return item;
}

describe("transcript notice", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    notifySystem.mockClear();
  });

  it("in the window, a finished text can be opened from the toast", async () => {
    const app = await renderApp();
    background(false);
    const item = await run(app, "free");
    expect(screen.getAllByText("Texto guardado")).toHaveLength(1);
    await app.user.click(await screen.findByRole("button", { name: "Abrir texto" }));
    expect(calls(app.be, "open_item").slice(-1)[0].args).toEqual({
      target: { kind: "transcript", id: item.id },
    });
    expect(notifySystem).not.toHaveBeenCalled();
  });

  it.each([
    ["Abrir video", false],
    ["Abrir carpeta", true],
  ])("a finished video offers «%s»", async (name, folder) => {
    const app = await renderApp();
    background(false);
    const item = app.be.snapshot().history.find((h) => h.transcript && h.kind === "video")!;
    const ask = { itemId: item.id, language: null, useCaptions: true, translateTo: null };
    await act(() => api.transcriptStart({ ...ask, video: true }).then(() => {}));
    await app.tick(5000);
    expect(screen.getByText("Video con subtítulos guardado")).toBeInTheDocument();
    expect(screen.queryByText("Texto guardado")).toBeNull();
    await app.user.click(screen.getByRole("button", { name }));
    expect(calls(app.be, "open_item").slice(-1)[0].args).toEqual({
      target: { kind: "captionedVideo", id: item.id, language: "es", folder },
    });
  });

  it("a video that fails is told apart from its text", async () => {
    const app = await renderApp();
    background(false);
    const item = app.be.snapshot().history.find((h) => h.transcript && h.kind === "video")!;
    const ask = { itemId: item.id, language: null, useCaptions: true, translateTo: null };
    await act(() => api.transcriptStart({ ...ask, video: true }).then(() => {}));
    await app.tick(500);
    act(() => app.be.failTranscript(item.id, "disk_full"));
    expect(screen.getByText(`No se pudo hacer el video de «${item.title}»`)).toBeInTheDocument();
    expect(screen.getByText("No queda espacio en el disco")).toBeInTheDocument();
  });

  it("a failure or a question leads to the Catálogo", async () => {
    const app = await renderApp();
    background(false);
    const failed = await run(app, "bare");
    expect(screen.getByText(`No se pudo transcribir «${failed.title}»`)).toBeInTheDocument();
    expect(screen.getByText("Falta el Transcriptor")).toBeInTheDocument();
    await run(app, "taken");
    expect(screen.getByText("Confirma si quieres reemplazar archivos")).toBeInTheDocument();
    await app.user.click(screen.getAllByRole("button", { name: "Ver en el Catálogo" })[0]);
    expect(useNav.getState().route).toBe("catalog");
    // both are still waiting there
    expect(await screen.findAllByTestId(/^catalog-transcript-/)).toHaveLength(2);
  });

  it("a text without its translation is told apart from one that failed", async () => {
    const app = await renderApp();
    background(false);
    const item = app.be.snapshot().history.find((h) => h.transcript)!;
    const ask = { itemId: item.id, language: null, useCaptions: true, video: false };
    await act(() => api.transcriptStart({ ...ask, translateTo: "en" }).then(() => {}));
    await app.tick(1000);
    expect(screen.getByText(`«${item.title}» quedó sin traducir`)).toBeInTheDocument();
    expect(screen.getByText("Falta el Traductor")).toBeInTheDocument();
    expect(screen.queryByText(/^No se pudo transcribir/)).toBeNull();
  });

  it("says nothing of a stop that is fixed by itself", async () => {
    const app = await renderApp({ scenario: "complete" });
    background(false);
    await api.depsRemove("translator");
    const item = app.be.snapshot().history.find((h) => h.exists && !h.transcript)!;
    const ask = { itemId: item.id, language: null, useCaptions: false, video: false };
    await act(() => api.transcriptStart({ ...ask, translateTo: "fr" }).then(() => {}));
    await app.tick(9000);
    // It asked once, before it knew the language.
    expect(screen.getAllByText(/quedó sin traducir$/)).toHaveLength(1);
    const run = useTranscripts.getState().byItem[item.id];
    expect(run.missing?.pairs).toEqual([]);
    act(() => void useTranscripts.getState().installAndRetry(run));
    await app.tick(2100);
    await app.tick(2100);
    await app.tick(3000);
    expect(calls(app.be, "translator_install")).toHaveLength(2);
    expect(screen.getAllByText(/quedó sin traducir$/)).toHaveLength(1);
    expect(screen.getByText("Traducción guardada")).toBeInTheDocument();
  });

  it("in the background it follows the setting of the downloads", async () => {
    const app = await renderApp();
    background(true);
    const item = await run(app, "free");
    await waitFor(() => expect(notifySystem).toHaveBeenCalledTimes(1));
    expect(notifySystem).toHaveBeenCalledWith("Texto guardado", item.title);

    act(() => useSettings.getState().update({ notifyDownloads: false }));
    await run(app, "bare");
    expect(notifySystem).toHaveBeenCalledTimes(1);
  });

  it("starting the app again finds what was waiting", async () => {
    const app = await renderApp();
    const item = await run(app, "taken");
    act(() => useTranscripts.setState({ byItem: {} }));
    await act(() => useTranscripts.getState().load());
    expect(useTranscripts.getState().byItem[item.id].stage).toBe("conflict");
    // an answer that comes late, when the run is gone, only refreshes the list
    await act(() => useTranscripts.getState().resolve("run-0", true));
    expect(Object.keys(useTranscripts.getState().byItem)).toHaveLength(1);
  });
});
