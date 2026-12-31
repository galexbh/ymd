// The files of the person in the Catálogo: what they have no link for is not offered, and nothing of
// it is said.
import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls, choose, openMore, renderApp } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import type { MockBackendOptions } from "../../../ipc/mock";
import type { HistoryItem } from "../../../ipc/types";
import { useNav } from "../../../store/nav";

const VIDEO = "Cumpleaños de Ana";
const SONG = "Ensayo de la banda";

async function catalog(opts: MockBackendOptions = {}, transcribed = false) {
  const app = await renderApp({ ownFiles: true, ...opts });
  const { history } = app.be.snapshot();
  const [video, song] = [VIDEO, SONG].map((title) => history.find((h) => h.title === title)!);
  if (transcribed) app.be.addTranscript(video.id);
  act(() => useNav.getState().navigate("catalog"));
  await screen.findByTestId(`catalog-row-${video.id}`);
  return { ...app, video, song };
}
type App = Awaited<ReturnType<typeof catalog>>;

const row = (item: HistoryItem) => screen.getByTestId(`catalog-row-${item.id}`);

async function actions(app: App, title: string) {
  const menu = await openMore(app, title);
  const names = within(menu)
    .getAllByRole("menuitem")
    .map((item) => item.textContent);
  await app.user.keyboard("{Escape}");
  return names;
}

async function dialog(app: App, title: string, action: string, name = action) {
  await choose(app, title, action);
  return within(await screen.findByRole("dialog", { name }));
}

afterEach(() => void vi.restoreAllMocks());

describe("a file of the person, in the Catálogo", () => {
  it("has no number, no format and nothing to download again", async () => {
    const app = await catalog({ scenario: "complete", telegram: "on" });
    expect(row(app.video)).toHaveTextContent("Archivo tuyo");
    expect(within(row(app.video)).getByText("—")).toBeInTheDocument();
    expect(await actions(app, VIDEO)).toEqual([
      "Transcribir",
      "Separar voz",
      "Cantar",
      "Enviar a Telegram",
      "Borrar del catálogo",
    ]);
    const other = app.be.snapshot().history.find((h) => h.url && h.exists)!;
    expect(await actions(app, other.title)).toContain("Volver a descargar");
  });

  it("is found without a link", async () => {
    const app = await catalog();
    const search = screen.getByRole("searchbox", { name: "Buscar en el catálogo" });
    await app.user.type(search, "cumpleaños");
    await app.tick(500);
    await waitFor(() => expect(screen.getAllByTestId(/^catalog-row-/)).toHaveLength(1));
    expect(row(app.video)).toBeInTheDocument();
  });

  it("does not count as something that was downloaded already", async () => {
    const { video } = await catalog();
    expect(video.url).toBeNull();
    const { items } = await api.historyQuery({ search: null, kind: null, limit: 3, offset: 0 });
    expect(items.map((item) => item.seq)).toEqual([null, null, null]);
    expect(await api.historyOwned([{ id: "Ana", site: null }])).toEqual([]);
  });
});

describe("Transcribir", () => {
  it("says nothing of a site, and asks none", async () => {
    const app = await catalog({ scenario: "complete" });
    const { be, user, tick, video } = app;
    const asks = await dialog(app, VIDEO, "Transcribir");
    expect(asks.getByText(/^ymd convierte la voz en texto en tu equipo/)).toBeVisible();
    expect(asks.queryByRole("checkbox", { name: /subtítulos del sitio/ })).toBeNull();
    expect(asks.queryByText(/sitio/)).toBeNull();
    // Nor of the languages that only a site can have.
    expect(asks.queryByRole("option", { name: /solo con subtítulos/ })).toBeNull();
    await user.click(asks.getByRole("button", { name: "Transcribir" }));
    await tick(1);
    const [{ args }] = calls(be, "transcript_start");
    expect(args).toMatchObject({ req: { itemId: video.id, useCaptions: false } });
    expect(within(row(video)).getByRole("status")).not.toHaveTextContent("subtítulos");
    await tick(20_000);
    expect(be.snapshot().history.find((h) => h.id === video.id)!.transcript).toBe(true);
  });

  it("without the Transcriptor for this system, is only for what has its text", async () => {
    const app = await catalog({ scenario: "complete", noAddons: true });
    expect(await actions(app, VIDEO)).not.toContain("Transcribir");
    const other = app.be.snapshot().history.find((h) => h.url && h.exists)!;
    expect(await actions(app, other.title)).toContain("Transcribir");
  });

  it("without it, the text that is there can still go in the video", async () => {
    const app = await catalog({ scenario: "complete", noAddons: true }, true);
    const { be, user } = app;
    expect(await actions(app, SONG)).not.toContain("Transcribir");
    const asks = await dialog(app, VIDEO, "Transcribir");
    expect(asks.getByText(/^Este archivo ya tiene su texto. ymd lo usa/)).toBeVisible();
    // It has to be said what for: there is nobody to listen to it.
    const start = asks.getByRole("button", { name: "Hacer el video" });
    expect(start).toBeDisabled();
    await user.click(asks.getByRole("checkbox", { name: /^Guardar también el video/ }));
    await user.click(start);
    expect(calls(be, "transcript_start")[0].args).toMatchObject({
      req: { useCaptions: false, video: true },
    });
  });

  it("or be translated", async () => {
    withoutTranscriber();
    const app = await catalog({ scenario: "complete" }, true);
    const { be, user } = app;
    expect(await actions(app, SONG)).not.toContain("Transcribir");
    const asks = await dialog(app, VIDEO, "Transcribir");
    expect(asks.getByText(/^Este archivo ya tiene su texto. ymd lo traduce/)).toBeVisible();
    const start = asks.getByRole("button", { name: "Traducir" });
    expect(start).toBeDisabled();
    await user.selectOptions(asks.getByLabelText("Traducir a"), "en");
    await user.click(start);
    expect(calls(be, "transcript_start")[0].args).toMatchObject({
      req: { useCaptions: false, translateTo: "en" },
    });
  });
});

/** A system the Transcriptor is not built for, and the other add-ons are. */
function withoutTranscriber() {
  const real = api.depsReport;
  vi.spyOn(api, "depsReport").mockImplementation(async (latest) => {
    const report = await real(latest);
    const deps = report.deps.map((dep) =>
      dep.id === "transcriber" ? { ...dep, canInstall: false, state: "missing" as const } : dep,
    );
    return { ...report, deps };
  });
}

describe("Cantar", () => {
  it("offers LRCLIB, pasting and the draft, without looking for a site", async () => {
    const app = await catalog({ scenario: "complete" });
    const asks = await dialog(app, SONG, "Cantar", "Preparar la canción");
    const says = "Búscala en LRCLIB, una base de letras abierta.";
    expect(asks.getByRole("status")).toHaveTextContent(says);
    await app.tick(900);
    expect(asks.getByRole("status")).toHaveTextContent(says);
    expect(asks.queryByText(/sitio/)).toBeNull();
    for (const way of asks.getAllByRole("radio")) expect(way).toBeEnabled();
  });

  it("tells that a song is too long before anything is chosen", async () => {
    const app = await catalog({ scenario: "complete" });
    app.be.karaoke.setTooLong(app.song.id);
    const asks = await dialog(app, SONG, "Cantar", "Preparar la canción");
    expect(await asks.findByText("La canción dura demasiado")).toBeVisible();
    expect(asks.getByText(SONG)).toBeVisible();
    expect(asks.queryByRole("radio")).toBeNull();
    expect(asks.queryByRole("button", { name: /reparar/ })).toBeNull();
    const close = asks.getByRole("button", { name: "Cerrar" });
    expect(close).toHaveFocus();
    await app.user.click(close);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(calls(app.be, "karaoke_prepare")).toEqual([]);
  });
});

describe("a result with the name of a file of the Catálogo", () => {
  it("says which one, asks nothing, and can be tried again", async () => {
    const app = await catalog({ scenario: "complete" });
    const { be, user, tick, song } = app;
    const asks = await dialog(app, SONG, "Separar voz");
    for (const box of asks.getAllByRole("checkbox")) {
      if (!(box as HTMLInputElement).checked) await user.click(box);
    }
    await user.click(asks.getByRole("button", { name: /^Separar/ }));
    await tick(1);
    const notice = within(await screen.findByTestId(`catalog-separation-${song.id}`));
    expect(notice.getByText("El resultado reemplazaría un archivo del catálogo")).toBeVisible();
    expect(notice.getByRole("listitem")).toHaveTextContent("Ensayo de la banda (voz).mp3");
    expect(notice.queryByRole("button", { name: "Reemplazar" })).toBeNull();

    await choose(app, "Ensayo de la banda (voz)", "Borrar del catálogo");
    await user.click(notice.getByRole("button", { name: /^Reintentar/ }));
    await tick(1);
    expect(screen.queryByTestId(`catalog-separation-${song.id}`)).toBeNull();
    expect(be.snapshot().separations[0].stage).not.toBe("error");
  });

  it("of a video, says that its text is saved", async () => {
    const app = await catalog({ scenario: "complete" });
    const { be, user, tick, video } = app;
    const asks = await dialog(app, VIDEO, "Transcribir");
    await user.click(asks.getByRole("checkbox", { name: /^Guardar también el video/ }));
    await user.click(asks.getByRole("button", { name: "Transcribir" }));
    await tick(1);
    const name = `${VIDEO} (subtítulos es).mp4`;
    const more = { onlyVideo: true, conflicts: [name] };
    act(() => be.failTranscript(video.id, "in_catalog", "it is there", more));
    const notice = within(await screen.findByTestId(`catalog-transcript-${video.id}`));
    expect(notice.getByRole("listitem")).toHaveTextContent(name);
    expect(notice.getByText(/El texto/)).toBeVisible();
    expect(notice.getByRole("button", { name: /^Reintentar/ })).toBeEnabled();
  });
});

describe("a folder that takes no files", () => {
  it("is told before working, and can be tried again", async () => {
    const app = await catalog({ scenario: "complete" });
    const { be, user, tick, video, song } = app;
    be.setFolderReadOnly(true);
    const separates = await dialog(app, SONG, "Separar voz");
    await user.click(separates.getByRole("button", { name: /^Separar/ }));
    await tick(1);
    const transcribes = await dialog(app, VIDEO, "Transcribir");
    await user.click(transcribes.getByRole("button", { name: "Transcribir" }));
    await tick(1);
    const why = "No se puede guardar en la carpeta del archivo";
    for (const id of [`catalog-separation-${song.id}`, `catalog-transcript-${video.id}`]) {
      const notice = within(await screen.findByTestId(id));
      expect(notice.getByText(why)).toBeVisible();
      expect(notice.getByRole("button", { name: /^Abrir carpeta/ })).toBeEnabled();
    }
    be.setFolderReadOnly(false);
    const notice = within(screen.getByTestId(`catalog-transcript-${video.id}`));
    await user.click(notice.getByRole("button", { name: /^Reintentar/ }));
    await tick(1);
    expect(screen.queryByTestId(`catalog-transcript-${video.id}`)).toBeNull();
  });
});
