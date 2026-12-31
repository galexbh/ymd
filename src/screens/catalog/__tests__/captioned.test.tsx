// The video with its captions in the picture, from the Catálogo: what the dialog asks, the row while
// it is made, and how it ends.
import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { calls, choose, openMore, renderApp } from "../../../app/__tests__/harness";
import type { HistoryItem } from "../../../ipc/types";
import type { MockBackendOptions } from "../../../ipc/mock";

const VIDEO = { name: /^Guardar también el video con los subtítulos puestos/ };
const SITE = { name: /^Usar los subtítulos del sitio si los hay/ };

const row = (item: HistoryItem) => screen.getByTestId(`catalog-row-${item.id}`);
const status = (item: HistoryItem) => within(row(item)).getByRole("status");
const notice = (item: HistoryItem) => screen.findByTestId(`catalog-transcript-${item.id}`);

async function catalog(opts: MockBackendOptions = {}) {
  const app = await renderApp({ route: "catalog", ...opts });
  const { history } = app.be.snapshot();
  const pick = (which: (h: HistoryItem) => boolean) => history.slice(0, 20).find(which)!;
  const free = (h: HistoryItem) => h.exists && !h.transcript && h.extractor === "youtube";
  await screen.findByTestId(`catalog-row-${history[0].id}`);
  return {
    ...app,
    video: pick((h) => free(h) && h.kind === "video"),
    song: pick((h) => free(h) && h.kind === "audio"),
    done: pick((h) => h.transcript && h.kind === "video"),
  };
}

type App = Awaited<ReturnType<typeof catalog>>;

async function ask(app: App, item: HistoryItem) {
  await choose(app, item.title, "Transcribir");
  return screen.findByRole("dialog", { name: "Transcribir" });
}

/** Asks for the video, and for a translation if there is a language to translate to. */
async function make(app: App, item: HistoryItem, to?: string) {
  const dialog = await ask(app, item);
  if (to) await app.user.selectOptions(within(dialog).getByLabelText("Traducir a"), to);
  const box = within(dialog).getByRole<HTMLInputElement>("checkbox", VIDEO);
  if (!box.checked) await app.user.click(box);
  const go = { name: /^(Transcribir|Traducir|Hacer el video)$/ };
  await app.user.click(within(dialog).getByRole("button", go));
  await app.tick(1);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
}

const started = ({ be }: App) => calls(be, "transcript_start").map((c) => c.args!.req);

describe("El video con los subtítulos puestos", () => {
  it("is only for videos, and only if it is asked for", async () => {
    const app = await catalog();
    const { user, tick, video, song } = app;
    let dialog = await ask(app, song);
    expect(within(dialog).queryByRole("checkbox", VIDEO)).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    dialog = await ask(app, video);
    const box = within(dialog).getByRole("checkbox", VIDEO);
    expect(box).not.toBeChecked();
    expect(within(dialog).getByText("Se ven en cualquier tele o teléfono.")).toBeVisible();
    // Below the one of the captions of the site.
    const boxes = within(dialog).getAllByRole("checkbox");
    expect(boxes).toEqual([within(dialog).getByRole("checkbox", SITE), box]);
    await user.click(within(dialog).getByRole("button", { name: "Transcribir" }));
    await tick(4000);
    expect(started(app)).toEqual([
      { itemId: video.id, language: null, useCaptions: true, translateTo: null, video: false },
    ]);
    expect(screen.getByText("Texto guardado")).toBeInTheDocument();
  });

  it("is asked for each time, unless it is the one that failed", async () => {
    const app = await catalog({ scenario: "complete" });
    const { be, user, tick, video } = app;
    const isChecked = (dialog: HTMLElement) =>
      within(dialog).getByRole<HTMLInputElement>("checkbox", VIDEO).checked;
    let dialog = await ask(app, video);
    await user.click(within(dialog).getByRole("checkbox", VIDEO));
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    dialog = await ask(app, video);
    expect(isChecked(dialog)).toBe(false);
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    await make(app, video, "Inglés");
    await tick(3000);
    be.failTranscript(video.id, "translate_failed", "it stopped");
    await tick(0);
    const failed = within(await notice(video));
    await user.click(failed.getByRole("button", { name: /^Elegir el idioma: / }));
    dialog = await screen.findByRole("dialog", { name: "Transcribir" });
    expect(isChecked(dialog)).toBe(true);
    // And it can be left out.
    await user.click(within(dialog).getByRole("checkbox", VIDEO));
    expect(isChecked(dialog)).toBe(false);
  });

  it("the text is there while the video is made, and stays when it is canceled", async () => {
    const app = await catalog();
    const { be, user, tick, video } = app;
    await make(app, video);
    expect(started(app)[0]).toMatchObject({ video: true, translateTo: null });
    await tick(3700);
    expect(status(video)).toHaveTextContent("Poniendo los subtítulos");
    const bar = within(row(video)).getByRole("progressbar", {
      name: `Avance del video con subtítulos de ${video.title}`,
    });
    expect(bar).toHaveTextContent("40 %");
    const menu = await openMore(app, video.title);
    expect(within(menu).getByRole("menuitem", { name: "Abrir texto" })).toBeVisible();
    expect(within(menu).getByRole("menuitem", { name: "Cancelar el video" })).toBeVisible();
    await user.keyboard("{Escape}");

    const stop = { name: `Cancelar el video de ${video.title}` };
    await user.click(within(row(video)).getByRole("button", stop));
    await tick(5000);
    expect(within(row(video)).queryByRole("status")).toBeNull();
    expect(screen.queryByText("Video con subtítulos guardado")).toBeNull();
    expect(be.snapshot().history.find((h) => h.id === video.id)!.transcript).toBe(true);
  });

  it("a video with its text only needs a click more, and nothing else is asked", async () => {
    const app = await catalog();
    const { be, user, tick, done } = app;
    const dialog = await ask(app, done);
    await user.selectOptions(within(dialog).getByLabelText("Idioma hablado"), "Portugués");
    await user.click(within(dialog).getByRole("checkbox", VIDEO));
    expect(dialog).toHaveAccessibleDescription(
      expect.stringContaining("ymd lo usa, con las correcciones que le hayas hecho."),
    );
    expect(within(dialog).queryByLabelText("Idioma hablado")).toBeNull();
    expect(within(dialog).queryByRole("checkbox", SITE)).toBeNull();
    expect(within(dialog).queryByText(/conviene revisarlo/)).toBeNull();
    // With a translation there is a text to make again.
    const to = within(dialog).getByLabelText("Traducir a");
    await user.selectOptions(to, "Francés");
    expect(within(dialog).getByRole("button", { name: "Traducir" })).toBeVisible();
    await user.selectOptions(to, "No traducir");

    await user.click(within(dialog).getByRole("button", { name: "Hacer el video" }));
    await tick(1);
    expect(started(app)[0]).toMatchObject({ language: null, translateTo: null, video: true });
    expect(status(done)).toHaveTextContent("Poniendo los subtítulos");
    await tick(4000);
    expect(screen.getByText("Video con subtítulos guardado")).toBeInTheDocument();

    // Again, there is one: it asks, and before working.
    await make(app, done);
    const file = within(await notice(done)).getByText(/\.mp4$/);
    expect(file).toHaveTextContent(/ \(subtítulos es\)\.mp4$/);
    await user.click(within(await notice(done)).getByRole("button", { name: /^Reemplazar: / }));
    await tick(1);
    expect(status(done)).toHaveTextContent("Poniendo los subtítulos");
    await tick(4000);
    expect(be.snapshot().transcripts).toEqual([]);
  });

  it("waits for its turn with a name of its own", async () => {
    const app = await catalog();
    const { tick, video, done } = app;
    await make(app, video);
    await make(app, done);
    expect(status(done)).toHaveTextContent("En cola para hacer el video");
    await tick(7000);
    expect(status(done)).toHaveTextContent("Poniendo los subtítulos");
  });

  it("when it fails says that the text is saved, and trying again only makes the video", async () => {
    const app = await catalog({ scenario: "complete" });
    const { be, user, tick, video } = app;
    await make(app, video, "Inglés");
    await tick(5000);
    expect(status(video)).toHaveTextContent("Poniendo los subtítulos");

    be.failTranscript(video.id, "video_failed", "FFmpeg: it stopped");
    await tick(0);
    let shown = within(await notice(video));
    expect(shown.getByText("No se pudo hacer el video con los subtítulos")).toBeVisible();
    expect(shown.getByText(/^El texto ya está guardado/)).toBeVisible();
    expect(shown.getByText("FFmpeg: it stopped")).toBeVisible();
    await user.click(shown.getByRole("button", { name: /^Reintentar: / }));
    await tick(1);
    expect(started(app)[1]).toMatchObject({ translateTo: "en", video: true });
    expect(status(video)).toHaveTextContent("Poniendo los subtítulos");

    // What this one says for a text is not true here: nothing was lost.
    be.failTranscript(video.id, "disk_full");
    await tick(0);
    shown = within(await notice(video));
    expect(shown.getByText("No queda espacio en el disco")).toBeVisible();
    expect(shown.getByText("El texto ya está guardado: solo falta el video.")).toBeVisible();
    await user.click(shown.getByRole("button", { name: /^Abrir carpeta: / }));
    expect(calls(be, "plugin:opener|reveal_item_in_dir")).toHaveLength(1);
    await user.click(shown.getByRole("button", { name: /^Reintentar: / }));
    await tick(1);

    // Another file has that name now, and its captions are not these.
    be.failTranscript(video.id, "file_changed");
    await tick(0);
    shown = within(await notice(video));
    expect(shown.queryByRole("button", { name: /^Reintentar: / })).toBeNull();
    expect(shown.queryByText(/No se guardó nada/)).toBeNull();
  });

  it("without the translator the video waits with the translation", async () => {
    const app = await catalog();
    const { user, tick, video } = app;
    await make(app, video, "Francés");
    await tick(3000);
    const offer = within(await notice(video));
    expect(offer.getByText("Falta el Traductor")).toBeVisible();
    await user.click(offer.getByRole("button", { name: /^Instalar y seguir: / }));
    await tick(3000);
    expect(started(app)[1]).toMatchObject({ translateTo: "fr", video: true });
    await tick(8000);
    expect(screen.getByText("Video con subtítulos guardado")).toBeInTheDocument();
  });
});
