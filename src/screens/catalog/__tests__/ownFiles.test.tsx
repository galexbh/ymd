// The files of the person in the Catálogo: what they have no link for is not offered, and nothing of
// it is said.
import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls, choose, openMore, renderApp } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import type { MockBackendOptions } from "../../../ipc/mock";
import type { PickedFile } from "../../../ipc/mock/fixtures";
import type { HistoryItem } from "../../../ipc/types";
import { useHistory } from "../../../store/history";
import { useKaraoke } from "../../../store/karaoke";
import { useNav } from "../../../store/nav";
import { useToasts } from "../../../ui";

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
      "Agregar a un álbum",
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
    const { items } = await api.historyQuery({
      search: null,
      kind: null,
      album: null,
      limit: 3,
      offset: 0,
    });
    expect(items.map((item) => item.seq)).toEqual([null, null, null]);
    expect(await api.historyOwned([{ id: "Ana", site: null }])).toEqual([]);
  });
});

describe("Agregar archivos", () => {
  const ADD = "Agregar archivos";
  const button = () => screen.getByRole("button", { name: ADD });
  const rows = () => screen.queryAllByTestId(/^catalog-row-/).map((r) => r.textContent);
  const search = () => screen.getByRole("searchbox", { name: "Buscar en el catálogo" });
  const header = () => screen.getByRole("button", { name: "Vaciar catálogo" }).parentElement!;
  /** What a notice says, below its title. */
  const said = (title: string) =>
    screen.getByText(title).parentElement!.textContent.slice(title.length);

  async function empty(opts: MockBackendOptions = {}) {
    const app = await renderApp({ seedHistory: false, route: "catalog", ...opts });
    await screen.findByText("El catálogo está vacío");
    return app;
  }
  async function add({ user, tick }: Pick<App, "user" | "tick">) {
    await user.click(button());
    await tick(0);
  }

  it("puts what was chosen first, in that order, and says how many", async () => {
    const app = await renderApp({ route: "catalog" });
    const { be, user, tick } = app;
    // Neither what was being looked for nor the type hides them.
    await user.type(search(), "volcanes");
    await user.click(screen.getByRole("radio", { name: "Video" }));
    await tick(500);
    await add(app);
    expect(calls(be, "files_add").map((c) => c.args)).toEqual([{ album: null }]);
    await waitFor(() => expect(rows()[0]).toContain(SONG));
    expect(rows()[1]).toContain(VIDEO);
    expect(rows()[0]).toContain("Archivo tuyo");
    expect(search()).toHaveValue("");
    expect(screen.getByRole("radio", { name: "Todo" })).toBeChecked();
    expect(screen.getByText("2 archivos agregados")).toBeVisible();
    expect(useToasts.getState().toasts).toHaveLength(1);
    expect(button()).toHaveFocus();
  });

  it("changes nothing when the dialog is closed", async () => {
    const app = await empty();
    app.be.setPicked(null);
    await add(app);
    expect(calls(app.be, "files_add")).toHaveLength(1);
    expect(screen.getByText("El catálogo está vacío")).toBeVisible();
    expect(useToasts.getState().toasts).toEqual([]);
    expect(button()).toBeEnabled();
    expect(button()).toHaveFocus();
  });

  it("is in the card of an empty catalog and then in the header, never in both", async () => {
    const app = await empty();
    expect(header()).not.toContainElement(button());
    app.be.setPicked([{ name: "Ensayo.mp3", title: "Los Faroles - Ensayo" }]);
    await add(app);
    expect(screen.getByText("1 archivo agregado")).toBeVisible();
    await waitFor(() => expect(header()).toContainElement(button()));
    expect(rows()[0]).toContain("Los Faroles - Ensayo");
    expect(button()).toHaveFocus();
    // One that is not found is not an empty catalog.
    await app.user.type(search(), "nada de esto");
    await app.tick(500);
    await screen.findByText("Sin resultados");
    expect(header()).toContainElement(button());
  });

  it("cannot be pressed again while it works", async () => {
    const { user } = await empty();
    let close = () => {};
    const dialog = new Promise<null>((resolve) => (close = () => resolve(null)));
    vi.spyOn(api, "filesAdd").mockReturnValue(dialog);
    await user.click(button());
    expect(button()).toBeDisabled();
    expect(button()).toHaveAttribute("aria-busy", "true");
    await act(async () => close());
    expect(button()).toBeEnabled();
  });

  it("says once what was refused, with the names and the reason, until it is read", async () => {
    const app = await empty();
    app.be.setPicked([
      { name: "vacaciones.jpg", refused: "not_media" },
      { name: "Ensayo.mp3" },
      { name: "clase.mp4", refused: "file_damaged" },
      { name: "notas.txt", refused: "not_media" },
    ]);
    await add(app);
    expect(screen.getByText("1 archivo agregado")).toBeVisible();
    const title = "No se agregaron 3 archivos";
    expect(said(title)).toBe(
      "vacaciones.jpg y notas.txt no son audios ni videos. clase.mp4 está dañado o incompleto.",
    );
    // The good news leaves by itself; this one does not.
    const [good, bad] = useToasts.getState().toasts;
    expect([good.timeout, bad.timeout]).toEqual([undefined, 0]);
    // The next time it is about other files.
    app.be.setPicked([{ name: "nube.mp4", refused: "file_in_cloud" }]);
    await add(app);
    expect(screen.queryByText(title)).toBeNull();
    expect(said("No se agregó 1 archivo")).toMatch(/^nube.mp4 solo está en la nube: .*agrégalo/);
    app.be.setPicked([{ name: "Otro.mp3" }]);
    await add(app);
    expect(screen.queryByText("No se agregó 1 archivo")).toBeNull();
  });

  it("does not name them all when they are many", async () => {
    const app = await empty();
    const names = Array.from({ length: 58 }, (_, n) => `${n + 1}.mp3`);
    app.be.setPicked(names.map((name, n) => (n < 49 ? { name, refused: "unknown" } : { name })));
    await add(app);
    expect(said("No se agregaron 57 archivos")).toBe(
      "No se pudieron leer 1.mp3, 2.mp3, 3.mp3, 4.mp3, 5.mp3 y 44 más. " +
        "Se agregan hasta 50 por vez: faltan 51.mp3, 52.mp3, 53.mp3, 54.mp3, 55.mp3 y 3 más.",
    );
  });

  it("looks for the one that was there already", async () => {
    const app = await catalog();
    const { be, user, tick } = app;
    be.setPicked([{ name: `${SONG} (voz).mp3` }]);
    await user.click(screen.getByRole("radio", { name: "Video" }));
    await tick(0);
    await add(app);
    expect(said("Ya estaba en el catálogo")).toBe(`${SONG} (voz)`);
    expect(search()).toHaveValue(`${SONG} (voz)`);
    await waitFor(() => expect(rows()).toHaveLength(1));
    expect(rows()[0]).toContain(`${SONG} (voz)`);
    // With new ones, those are what is shown.
    be.setPicked([{ name: `${SONG}.mp3` }, { name: "Nueva.mp3" }, { name: `${SONG} (voz).mp3` }]);
    await add(app);
    expect(said("2 archivos ya estaban en el catálogo")).toBe("");
    await waitFor(() => expect(rows()[0]).toContain("Nueva"));
    expect(search()).toHaveValue("");
  });

  it("offers to install ffmpeg when there is none", async () => {
    const app = await empty();
    await act(() => api.depsRemove("ffmpeg"));
    await add(app);
    expect(screen.getByText("Falta ffmpeg")).toBeVisible();
    await app.user.click(screen.getByRole("button", { name: "Instalar ffmpeg" }));
    await app.tick(0);
    expect(useNav.getState().route).toBe("deps");
    expect(calls(app.be, "deps_install")[0].args).toMatchObject({ id: "ffmpeg" });
  });

  it("says why when nothing could be added", async () => {
    const app = await empty();
    const why = { code: "unknown", detail: "database is locked" };
    vi.spyOn(api, "filesAdd").mockRejectedValue(why);
    await add(app);
    expect(said("No se pudieron agregar los archivos")).toBe("database is locked");
    expect(button()).toBeEnabled();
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

describe("files that are dropped on the window", () => {
  const signal = () => screen.queryByText("Suelta para agregar al Catálogo");
  const rows = () => screen.queryAllByTestId(/^catalog-row-/).map((r) => r.textContent);
  const songs = [{ name: "Ensayo.mp3" }, { name: "foto.jpg", refused: "not_media" as const }];

  /** Files are dragged over the window, or not any more. */
  const drag = (be: App["be"], over = true) => act(async () => be.dragFiles(over));
  const drop = (be: App["be"], files: PickedFile[] = songs) => act(async () => be.dropFiles(files));
  /** Nothing is said nor changes, and what was dropped is not added later. */
  async function isIgnored({ be }: Pick<App, "be">) {
    const before = [useNav.getState().route, useNav.getState().seq];
    const { length } = be.snapshot().history;
    await drag(be);
    expect(signal()).toBeNull();
    await drop(be);
    expect([useNav.getState().route, useNav.getState().seq]).toEqual(before);
    expect(useToasts.getState().toasts).toEqual([]);
    expect(calls(be, "files_add_dropped")).toEqual([]);
    expect(await api.filesAddDropped(null)).toEqual({
      items: [],
      already: [],
      refused: [],
      album: null,
    });
    expect(be.snapshot().history).toHaveLength(length);
  }

  it("are added as with the button, and the Catálogo opens", async () => {
    const { be } = await renderApp({ route: "settings" });
    await drag(be);
    expect(signal()).toBeVisible();
    await drop(be);
    expect(signal()).toBeNull();
    expect(useNav.getState().route).toBe("catalog");
    expect(screen.getByRole("heading", { name: "Catálogo" })).toHaveFocus();
    expect(calls(be, "files_add_dropped").map((c) => c.args)).toEqual([{ album: null }]);
    await waitFor(() => expect(rows()[0]).toContain("Ensayo"));
    expect(screen.getByText("1 archivo agregado")).toBeVisible();
    expect(screen.getByText("foto.jpg no es un audio ni un video.")).toBeVisible();
  });

  it("show whatever was being looked for in the Catálogo", async () => {
    const { be, user } = await renderApp({ route: "catalog" });
    const search = screen.getByRole("searchbox", { name: "Buscar en el catálogo" });
    await user.type(search, "volcanes");
    await waitFor(() => expect(useHistory.getState().search).toBe("volcanes"));
    await drop(be);
    await waitFor(() => expect(rows()[0]).toContain("Ensayo"));
    expect(search).toHaveValue("");
  });

  it("can be taken out of the window", async () => {
    const { be } = await renderApp();
    await drag(be);
    expect(signal()).toBeVisible();
    await drag(be, false);
    expect(signal()).toBeNull();
    expect(useNav.getState().route).toBe("receive");
  });

  it("are all added when some come while others are read", async () => {
    const { be } = await renderApp({ route: "catalog", seedHistory: false });
    const button = () => screen.getByRole("button", { name: "Agregar archivos" });
    const real = api.filesAddDropped;
    let read = () => {};
    const slow = new Promise<void>((resolve) => (read = resolve));
    vi.spyOn(api, "filesAddDropped").mockImplementationOnce(async () => {
      const added = await real(null);
      await slow;
      return added;
    });
    await drop(be, [{ name: "Una.mp3" }, { name: "foto.jpg", refused: "not_media" }]);
    expect(button()).toBeDisabled();
    await drop(be, [{ name: "Otra.mp3" }, { name: "clase.mp4", refused: "file_damaged" }]);
    // The first ones are not over yet.
    expect(button()).toBeDisabled();
    await act(async () => read());
    expect(button()).toBeEnabled();
    await waitFor(() => expect(rows()).toHaveLength(2));
    // What is said of some does not hide what is said of the others.
    expect(screen.getByText("clase.mp4 está dañado o incompleto.")).toBeVisible();
    expect(screen.getByText("foto.jpg no es un audio ni un video.")).toBeVisible();
    // With the next ones, both are old.
    await drop(be, [{ name: "La última.mp3" }]);
    expect(screen.queryByText(/clase.mp4|foto.jpg/)).toBeNull();
  });

  it("offer to install ffmpeg when there is none", async () => {
    const { be } = await renderApp();
    await act(() => api.depsRemove("ffmpeg"));
    await drop(be);
    expect(screen.getByRole("button", { name: "Instalar ffmpeg" })).toBeVisible();
    expect(useNav.getState().route).toBe("catalog");
  });

  it("are forgotten while a question waits for its answer", async () => {
    const app = await renderApp({ route: "catalog" });
    await app.user.click(screen.getByRole("button", { name: "Vaciar catálogo" }));
    await isIgnored(app);
    expect(screen.getByRole("dialog", { name: "¿Vaciar el catálogo?" })).toBeVisible();
    // Then they can.
    await app.user.click(screen.getByRole("button", { name: "Cancelar" }));
    await drag(app.be);
    expect(signal()).toBeVisible();
  });

  it("are forgotten in the first steps with ymd, and nowhere else", async () => {
    const app = await renderApp({ settings: { language: "es", onboarded: false } });
    expect(screen.getByTestId("onboarding")).toBeVisible();
    await isIgnored(app);
    act(() => useNav.getState().navigate("settings"));
    await drag(app.be);
    expect(signal()).toBeVisible();
  });

  it("are forgotten while somebody sings", async () => {
    const app = await renderApp({ karaoke: "songs", route: "karaoke" });
    const [song] = useKaraoke.getState().songs!;
    act(() => useNav.getState().openSong("sing", song.itemId));
    await app.tick(0);
    await isIgnored(app);
    // The song is over with the files still over the window.
    await drag(app.be);
    act(() => useNav.getState().openSong("lyrics", song.itemId));
    expect(signal()).toBeVisible();
  });

  it("say nothing of a link or a text", async () => {
    const { be } = await renderApp();
    await drop(be, []);
    expect(useNav.getState().route).toBe("receive");
    expect(calls(be, "files_add_dropped")).toEqual([]);
    expect(calls(be, "files_forget_dropped")).toEqual([]);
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
