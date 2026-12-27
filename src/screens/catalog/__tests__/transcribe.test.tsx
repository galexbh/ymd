// Transcribing from the Catálogo: the dialog, the row while it works, and how it ends.
import { screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls, renderApp } from "../../../app/__tests__/harness";
import type { HistoryItem } from "../../../ipc/types";

const row = (item: HistoryItem) => screen.getByTestId(`catalog-row-${item.id}`);
const button = (item: HistoryItem, name: string) => within(row(item)).getByRole("button", { name });

/** The Catálogo open, with an entry of each kind that matters here. */
async function catalog() {
  const app = await renderApp({ route: "catalog" });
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

/** Two clicks: the button of the row and the one of the dialog. */
async function transcribe({ user, tick }: App, item: HistoryItem, language?: string) {
  await user.click(button(item, `Transcribir ${item.title}`));
  const dialog = await screen.findByRole("dialog", { name: "Transcribir" });
  if (language) {
    await user.selectOptions(within(dialog).getByLabelText("Idioma hablado"), language);
  }
  await user.click(within(dialog).getByRole("button", { name: "Transcribir" }));
  await tick(1);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
}

describe("Transcribir", () => {
  afterEach(() => vi.restoreAllMocks());

  it("only offers it for a file that is there, and says what it will save", async () => {
    const app = await catalog();
    const { user, video, song, gone } = app;
    expect(
      within(row(gone)).queryByRole("button", { name: `Transcribir ${gone.title}` }),
    ).toBeNull();

    await user.click(button(video, `Transcribir ${video.title}`));
    let dialog = await screen.findByRole("dialog", { name: "Transcribir" });
    // The focus goes straight to the language, past what the dialog is about.
    expect(dialog).toHaveAccessibleDescription(expect.stringContaining(video.title));
    expect(dialog).toHaveAccessibleDescription(expect.stringContaining("junto al video"));
    expect(within(dialog).getByText(/un archivo \.srt para verlos y uno \.txt/)).toBeVisible();
    const languages = within(dialog).getByLabelText("Idioma hablado");
    expect(languages).toHaveDisplayValue("Detectar");
    const names = within(languages)
      .getAllByRole("option")
      .map((o) => o.textContent ?? "");
    expect(names).toContain("Español");
    const sorted = [...names.slice(1)].sort((a, b) => a.localeCompare(b, "es"));
    expect(names.slice(1)).toEqual(sorted);
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(calls(app.be, "transcript_start")).toHaveLength(0);

    await user.click(button(song, `Transcribir ${song.title}`));
    dialog = await screen.findByRole("dialog", { name: "Transcribir" });
    expect(within(dialog).queryByText(/\.srt/)).toBeNull();
  });

  it("shows the stage in the row and ends with the text one click away", async () => {
    const app = await catalog();
    const { be, user, tick, video } = app;
    await transcribe(app, video, "pt");
    expect(calls(be, "transcript_start")[0].args).toEqual({
      req: { itemId: video.id, language: "pt" },
    });
    expect(within(row(video)).getByRole("status")).toHaveTextContent(
      `${video.title}: Buscando subtítulos`,
    );
    expect(within(row(video)).queryByRole("button", { name: /^Abrir el texto/ })).toBeNull();

    await tick(3000);
    await user.click(
      await within(row(video)).findByRole("button", { name: `Abrir el texto de ${video.title}` }),
    );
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
    // the same button, so the keyboard stays where it was
    expect(button(video, `Transcribir ${video.title}`)).toHaveFocus();
    expect(within(row(song)).getByRole("status")).toHaveTextContent("Buscando");
    await tick(3000);
    const saved = be.snapshot().history.filter((h) => h.transcript);
    expect(saved.map((h) => h.id)).toContain(song.id);
    expect(saved.map((h) => h.id)).not.toContain(video.id);
  });

  it("without captions says so, and lets choose the language or dismiss it", async () => {
    const app = await catalog();
    const { be, user, tick, bare } = app;
    await transcribe(app, bare);
    await tick(3000);
    const notice = await screen.findByTestId(`catalog-transcript-${bare.id}`);
    expect(within(notice).getByText("El sitio no tiene subtítulos que sirvan")).toBeVisible();
    // the row already says it
    expect(screen.queryByText(/^No se pudo transcribir «/)).toBeNull();

    const choose = { name: `Elegir el idioma: ${bare.title}` };
    await user.click(within(notice).getByRole("button", choose));
    let dialog = await screen.findByRole("dialog", { name: "Transcribir" });
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    // Starting again takes the notice away, and the keyboard goes on from the row.
    await user.click(within(notice).getByRole("button", choose));
    dialog = await screen.findByRole("dialog", { name: "Transcribir" });
    await user.click(within(dialog).getByRole("button", { name: "Transcribir" }));
    await tick(1);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(button(bare, `Cancelar la transcripción de ${bare.title}`)).toHaveFocus();

    await tick(3000);
    const again = await screen.findByTestId(`catalog-transcript-${bare.id}`);
    await user.click(within(again).getByRole("button", { name: `Descartar aviso: ${bare.title}` }));
    await tick(0);
    expect(screen.queryByTestId(`catalog-transcript-${bare.id}`)).toBeNull();
    expect(button(bare, `Transcribir ${bare.title}`)).toHaveFocus();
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
      req: { itemId: video.id, language: "en" },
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

  it("keeps the dialog open when it can't even start", async () => {
    const app = await catalog();
    const { be, user, tick, video } = app;
    await user.click(button(video, `Transcribir ${video.title}`));
    const dialog = await screen.findByRole("dialog", { name: "Transcribir" });
    await be.invoke("history_delete", { id: video.id });
    await user.click(within(dialog).getByRole("button", { name: "Transcribir" }));
    await tick(0);
    expect(await within(dialog).findByText("El archivo cambió o ya no está")).toBeVisible();
  });
});
