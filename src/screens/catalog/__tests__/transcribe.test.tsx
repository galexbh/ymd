// Transcribing from the Catálogo: the dialog, the row while it works, and how it ends.
import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls, choose, more, openMore, renderApp } from "../../../app/__tests__/harness";
import type { HistoryItem } from "../../../ipc/types";
import type { MockBackendOptions } from "../../../ipc/mock";
import { useNav } from "../../../store/nav";

const row = (item: HistoryItem) => screen.getByTestId(`catalog-row-${item.id}`);
const button = (item: HistoryItem, name: string) => within(row(item)).getByRole("button", { name });

/** The Catálogo open, with an entry of each kind that matters here. */
async function catalog(opts: MockBackendOptions = {}) {
  const app = await renderApp({ route: "catalog", ...opts });
  const { history } = app.be.snapshot();
  const pick = (which: (h: HistoryItem) => boolean) => history.slice(0, 20).find(which)!;
  const free = (h: HistoryItem) => h.exists && !h.transcript;
  await screen.findByTestId(`catalog-row-${history[0].id}`);
  return {
    ...app,
    video: pick((h) => free(h) && h.kind === "video" && h.extractor === "youtube"),
    song: pick((h) => free(h) && h.kind === "audio" && h.extractor === "youtube"),
    bare: pick((h) => free(h) && h.extractor !== "youtube"),
    done: pick((h) => h.transcript),
    gone: pick((h) => !h.exists),
  };
}

type App = Awaited<ReturnType<typeof catalog>>;

/** The name goes on with its description. */
const CAPTIONS = /^Usar los subtítulos del sitio si los hay/;
const notice = (item: HistoryItem) => screen.findByTestId(`catalog-transcript-${item.id}`);

/** Two clicks: the button of the row and the one of the dialog. */
async function transcribe(
  { user, tick }: App,
  item: HistoryItem,
  language?: string,
  useCaptions = true,
) {
  await choose({ user }, item.title, "Transcribir");
  const dialog = await screen.findByRole("dialog", { name: "Transcribir" });
  if (language) {
    await user.selectOptions(within(dialog).getByLabelText("Idioma hablado"), language);
  }
  if (!useCaptions) await user.click(within(dialog).getByRole("checkbox", { name: CAPTIONS }));
  await user.click(within(dialog).getByRole("button", { name: "Transcribir" }));
  await tick(1);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
}

describe("Transcribir", () => {
  afterEach(() => vi.restoreAllMocks());

  it("only offers it for a file that is there, and says what it will save", async () => {
    const app = await catalog();
    const { user, video, song, gone } = app;
    const menu = await openMore(app, gone.title);
    const names = within(menu).getAllByRole("menuitem");
    expect(names.map((i) => i.textContent)).toEqual([
      "Agregar a un álbum",
      "Volver a descargar",
      "Borrar del catálogo",
    ]);
    await user.keyboard("{Escape}");

    await choose(app, video.title, "Transcribir");
    let dialog = await screen.findByRole("dialog", { name: "Transcribir" });
    // The focus goes straight to the language, past what the dialog is about.
    expect(dialog).toHaveAccessibleDescription(expect.stringContaining(video.title));
    expect(dialog).toHaveAccessibleDescription(expect.stringContaining("junto al video"));
    expect(within(dialog).getByText(/un archivo \.srt para verlos y uno \.txt/)).toBeVisible();
    const languages = within(dialog).getByLabelText("Idioma hablado");
    expect(languages).toHaveDisplayValue("Detectar");
    const known = within(languages)
      .getAllByRole("option")
      .map((o) => o.textContent ?? "");
    expect(known).toContain("Español");
    expect(known).toContain("Japonés (solo con subtítulos)");
    const sorted = [...known.slice(1)].sort((a, b) => a.localeCompare(b, "es"));
    expect(known.slice(1)).toEqual(sorted);
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(calls(app.be, "transcript_start")).toHaveLength(0);

    await choose(app, song.title, "Transcribir");
    dialog = await screen.findByRole("dialog", { name: "Transcribir" });
    expect(within(dialog).queryByText(/\.srt/)).toBeNull();
  });

  it("shows the stage in the row and ends with the text one click away", async () => {
    const app = await catalog();
    const { be, user, tick, video } = app;
    await transcribe(app, video, "pt");
    expect(calls(be, "transcript_start")[0].args).toEqual({
      req: { itemId: video.id, language: "pt", useCaptions: true, translateTo: null, video: false },
    });
    expect(within(row(video)).getByRole("status")).toHaveTextContent(
      `${video.title}: Buscando subtítulos`,
    );
    let menu = await openMore(app, video.title);
    expect(within(menu).queryByRole("menuitem", { name: "Abrir texto" })).toBeNull();
    await user.keyboard("{Escape}");

    await tick(3000);
    menu = await openMore(app, video.title);
    await user.click(within(menu).getByRole("menuitem", { name: "Abrir texto" }));
    expect(calls(be, "open_item").slice(-1)[0].args).toEqual({
      target: { kind: "transcript", id: video.id },
    });
    expect(within(row(video)).queryByRole("status")).toBeNull();
    expect(screen.getByText("Texto guardado")).toBeInTheDocument();
  });

  it("queues the second one, and canceling the first lets it through", async () => {
    const app = await catalog();
    const { be, user, tick, video, song } = app;
    await transcribe(app, video);
    await transcribe(app, song);
    expect(within(row(song)).getByRole("status")).toHaveTextContent("En cola para transcribir");

    await user.click(button(video, `Cancelar la transcripción de ${video.title}`));
    await tick(1);
    expect(within(row(video)).queryByRole("status")).toBeNull();
    // the button is gone, and the keyboard stays in the row
    expect(more(video.title)).toHaveFocus();
    expect(within(row(song)).getByRole("status")).toHaveTextContent("Buscando");
    await tick(3000);
    const saved = be.snapshot().history.filter((h) => h.transcript);
    expect(saved.map((h) => h.id)).toContain(song.id);
    expect(saved.map((h) => h.id)).not.toContain(video.id);
  });

  it("where there is no transcriber, says that the site has no captions", async () => {
    const app = await catalog({ noAddons: true });
    const { be, user, tick, bare } = app;
    await choose(app, bare.title, "Transcribir");
    const first = await screen.findByRole("dialog", { name: "Transcribir" });
    expect(within(first).queryByRole("checkbox", { name: CAPTIONS })).toBeNull();
    expect(within(first).queryByText(/en tu equipo/)).toBeNull();
    await user.click(within(first).getByRole("button", { name: "Cancelar" }));

    await transcribe(app, bare);
    await tick(3000);
    const notice = await screen.findByTestId(`catalog-transcript-${bare.id}`);
    expect(within(notice).getByText("El sitio no tiene subtítulos que sirvan")).toBeVisible();
    // the row already says it
    expect(screen.queryByText(/^No se pudo transcribir «/)).toBeNull();

    const other = { name: `Elegir el idioma: ${bare.title}` };
    await user.click(within(notice).getByRole("button", other));
    let dialog = await screen.findByRole("dialog", { name: "Transcribir" });
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    // Starting again takes the notice away, and the keyboard goes on from the row.
    await user.click(within(notice).getByRole("button", other));
    dialog = await screen.findByRole("dialog", { name: "Transcribir" });
    await user.click(within(dialog).getByRole("button", { name: "Transcribir" }));
    await tick(1);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(more(bare.title)).toHaveFocus();

    await tick(3000);
    const again = await screen.findByTestId(`catalog-transcript-${bare.id}`);
    await user.click(within(again).getByRole("button", { name: `Descartar aviso: ${bare.title}` }));
    await tick(0);
    expect(screen.queryByTestId(`catalog-transcript-${bare.id}`)).toBeNull();
    expect(more(bare.title)).toHaveFocus();
    expect(be.snapshot().transcripts).toEqual([]);
  });

  it("asks before replacing files, and only replaces them when told to", async () => {
    const app = await catalog();
    const { be, user, tick, done } = app;
    await transcribe(app, done);
    await tick(3000);
    const notice = () => screen.findByTestId(`catalog-transcript-${done.id}`);
    expect(within(await notice()).getByText("Ya hay archivos con esos nombres")).toBeVisible();
    expect(within(await notice()).getByText(/\.es\.srt$/)).toBeVisible();
    await user.click(within(await notice()).getByRole("button", { name: /^Descartar: / }));
    await tick(0);
    expect(calls(be, "transcript_resolve")[0].args).toMatchObject({ replace: false });
    expect(screen.queryByTestId(`catalog-transcript-${done.id}`)).toBeNull();
    expect(screen.queryByText("Texto guardado")).toBeNull();

    await transcribe(app, done);
    await tick(3000);
    await user.click(within(await notice()).getByRole("button", { name: /^Reemplazar: / }));
    await tick(0);
    expect(calls(be, "transcript_resolve")[1].args).toMatchObject({ replace: true });
    expect(await screen.findByText("Texto guardado")).toBeInTheDocument();
  });

  it("offers what fixes each failure", async () => {
    const app = await catalog();
    const { be, user, tick, video } = app;
    await transcribe(app, video, "en");
    be.failTranscript(video.id, "folder_not_writable");
    await tick(0);
    const notice = () => screen.findByTestId(`catalog-transcript-${video.id}`);
    await user.click(within(await notice()).getByRole("button", { name: /^Abrir carpeta: / }));
    expect(calls(be, "plugin:opener|reveal_item_in_dir")).toHaveLength(1);
    // the retry keeps the language
    await user.click(within(await notice()).getByRole("button", { name: /^Reintentar: / }));
    await tick(0);
    expect(calls(be, "transcript_start")[1].args).toEqual({
      req: { itemId: video.id, language: "en", useCaptions: true, translateTo: null, video: false },
    });

    be.failTranscript(video.id, "file_changed");
    await tick(0);
    expect(within(await notice()).getByText("El archivo cambió o ya no está")).toBeVisible();
    expect(within(await notice()).queryByRole("button", { name: /^Reintentar/ })).toBeNull();

    be.failTranscript(video.id, "transcribe_failed");
    await tick(0);
    await user.click(within(await notice()).getByRole("button", { name: /yt-dlp/ }));
    expect(await screen.findByRole("heading", { name: "Dependencias" })).toBeVisible();
  });

  it("installs the transcriber and goes on, even away from the Catálogo", async () => {
    const app = await catalog();
    const { be, user, tick, bare } = app;
    await transcribe(app, bare, "pt");
    await tick(3000);
    const offer = await notice(bare);
    expect(within(offer).getByText("Falta el Transcriptor")).toBeVisible();
    expect(within(offer).getByText("El sitio no tiene subtítulos que sirvan.")).toBeVisible();
    expect(within(offer).getByText(/Ocupa 709,1 MiB/)).toBeVisible();
    expect(calls(be, "deps_install")).toHaveLength(0);

    await user.click(within(offer).getByRole("button", { name: /^Instalar y seguir: / }));
    await tick(600);
    const bar = within(await notice(bare)).getByRole("progressbar", {
      name: "Descargando Transcriptor",
    });
    expect(Number(bar.getAttribute("aria-valuenow"))).toBeGreaterThan(0);
    act(() => useNav.getState().navigate("queue"));
    await tick(1500);
    act(() => useNav.getState().navigate("catalog"));
    await screen.findByTestId(`catalog-row-${bare.id}`);

    // The site was already asked: not again.
    expect(calls(be, "transcript_start")[1].args).toEqual({
      req: { itemId: bare.id, language: "pt", useCaptions: false, translateTo: null, video: false },
    });
    await tick(2000);
    expect(within(row(bare)).getByRole("status")).toHaveTextContent("Transcribiendo");
    const done = within(row(bare)).getByRole("progressbar", { name: /^Avance de la trans/ });
    const percent = Number(done.getAttribute("aria-valuenow"));
    expect(percent).toBeGreaterThan(0);
    expect(done).toHaveTextContent(`${percent} %`);
    // The percentage isn't read out at every step.
    expect(within(row(bare)).getByRole("status")).not.toHaveTextContent("%");
    await tick(6000);
    const menu = await openMore(app, bare.title);
    expect(within(menu).getByRole("menuitem", { name: "Abrir texto" })).toBeVisible();
  });

  it("an install can be canceled, and one that fails can be tried again", async () => {
    const app = await catalog({ failDeps: ["transcriber"] });
    const { be, user, tick, bare } = app;
    await transcribe(app, bare);
    await tick(3000);
    const install = async (name: RegExp) =>
      user.click(within(await notice(bare)).getByRole("button", { name }));
    await install(/^Instalar y seguir: /);
    await tick(300);
    await install(/^Cancelar: /);
    await tick(0);
    expect(within(await notice(bare)).getByText("Falta el Transcriptor")).toBeVisible();
    expect(calls(be, "transcript_start")).toHaveLength(1);

    await install(/^Instalar y seguir: /);
    await tick(2500);
    const failed = await notice(bare);
    expect(within(failed).getByText("No se pudo instalar Transcriptor")).toBeVisible();
    expect(within(failed).getByText(/SHA-256 mismatch/)).toBeVisible();
    be.setDepFails("transcriber", false);
    await install(/^Reintentar: /);
    await tick(2500);
    expect(calls(be, "transcript_start")).toHaveLength(2);
  });

  it("a second file that waits for the transcriber learns that it is there", async () => {
    const app = await catalog();
    const { be, user, tick, bare, video } = app;
    await transcribe(app, bare);
    await tick(3000);
    await transcribe(app, video, undefined, false);
    await tick(0);
    // Nobody asked the site about this one.
    expect(within(await notice(video)).queryByText(/subtítulos que sirvan/)).toBeNull();
    await user.click(
      within(await notice(bare)).getByRole("button", { name: /^Instalar y seguir: / }),
    );
    await tick(2100);
    expect(within(await notice(video)).getByText(/ya está instalado/)).toBeVisible();
    await user.click(within(await notice(video)).getByRole("button", { name: /^Transcribir: / }));
    await tick(0);
    expect(calls(be, "deps_install")).toHaveLength(1);
    expect(within(row(video)).getByRole("status")).toHaveTextContent("En cola");
  });

  it("canceling one of two that wait for it leaves the download for the other", async () => {
    const app = await catalog();
    const { be, user, tick, bare, video } = app;
    await transcribe(app, bare);
    await tick(3000);
    await transcribe(app, video, undefined, false);
    await tick(0);
    const press = async (item: HistoryItem, name: RegExp) =>
      user.click(within(await notice(item)).getByRole("button", { name }));
    await press(bare, /^Instalar y seguir: /);
    await press(video, /^Instalar y seguir: /);
    await press(video, /^Cancelar: /);
    expect(calls(be, "deps_cancel")).toHaveLength(0);
    await press(bare, /^Cancelar: /);
    expect(calls(be, "deps_cancel")).toHaveLength(1);
  });

  it("with the transcriber, the row says why it isn't using the captions", async () => {
    const app = await catalog({ scenario: "complete" });
    const { tick, bare, video } = app;
    await transcribe(app, bare);
    await tick(3000);
    expect(row(bare)).toHaveTextContent("Sin subtítulos del sitio");
    await tick(6000);
    await transcribe(app, video, undefined, false);
    await tick(0);
    expect(within(row(video)).getByRole("status")).toHaveTextContent("Preparando el audio");
    expect(row(video)).not.toHaveTextContent("subtítulos");
  });

  it("offers what fixes each failure of the transcriber", async () => {
    const app = await catalog({ scenario: "complete" });
    const { be, user, tick, bare: video } = app;
    await transcribe(app, video, "ja");
    await tick(3000);
    expect(within(await notice(video)).getByText(/no entiende ese idioma/)).toBeVisible();
    await user.click(
      within(await notice(video)).getByRole("button", { name: /^Elegir el idioma: / }),
    );
    const dialog = await screen.findByRole("dialog", { name: "Transcribir" });
    // It remembers what was chosen, and says that only the site could have it.
    const languages = within(dialog).getByLabelText("Idioma hablado");
    expect(languages).toHaveDisplayValue("Japonés (solo con subtítulos)");
    await user.click(within(dialog).getByRole("checkbox", { name: CAPTIONS }));
    expect(languages).toHaveDisplayValue("Detectar");
    expect(within(languages).queryByRole("option", { name: /Japonés/ })).toBeNull();
    expect(within(languages).getByRole("option", { name: "Español" })).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Transcribir" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await tick(1);
    expect(within(row(video)).getByRole("status")).toHaveTextContent("Preparando el audio");

    // Updating yt-dlp doesn't fix the transcriber.
    be.failTranscript(video.id, "transcribe_failed", "it stopped");
    await tick(0);
    const failed = await notice(video);
    expect(within(failed).getByText("it stopped")).toBeVisible();
    expect(within(failed).queryByRole("button", { name: /yt-dlp/ })).toBeNull();
    await user.click(within(failed).getByRole("button", { name: /^Reintentar: / }));
    await tick(0);
    expect(calls(be, "transcript_start").slice(-1)[0].args).toEqual({
      req: {
        itemId: video.id,
        language: null,
        useCaptions: false,
        translateTo: null,
        video: false,
      },
    });

    be.failTranscript(video.id, "no_speech");
    await tick(0);
    expect(within(await notice(video)).getByText(/No se encontró voz/)).toBeVisible();
    expect(within(await notice(video)).queryByRole("button", { name: /^Reintentar/ })).toBeNull();
  });

  it("trying again never asks a site nobody wanted to ask", async () => {
    const app = await catalog({ scenario: "complete" });
    const { be, user, tick, bare, video } = app;
    await transcribe(app, bare);
    // It fails while it waits for its turn, before getting to the transcriber.
    await transcribe(app, video, undefined, false);
    be.failTranscript(video.id, "transcribe_failed");
    await tick(0);
    await user.click(within(await notice(video)).getByRole("button", { name: /^Reintentar: / }));
    await tick(0);
    expect(calls(be, "transcript_start").slice(-1)[0].args).toEqual({
      req: {
        itemId: video.id,
        language: null,
        useCaptions: false,
        translateTo: null,
        video: false,
      },
    });
  });

  it("keeps the dialog open when it can't even start", async () => {
    const app = await catalog();
    const { be, user, tick, video } = app;
    await choose(app, video.title, "Transcribir");
    const dialog = await screen.findByRole("dialog", { name: "Transcribir" });
    await be.invoke("history_delete", { id: video.id });
    await user.click(within(dialog).getByRole("button", { name: "Transcribir" }));
    await tick(0);
    expect(await within(dialog).findByText("El archivo cambió o ya no está")).toBeVisible();
  });
});
