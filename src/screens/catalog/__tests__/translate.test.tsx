// Translating from the Catálogo: what the dialog offers, what is missing, and how it ends.
import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { calls, choose, openMore, renderApp } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import type { HistoryItem } from "../../../ipc/types";
import type { MockBackendOptions } from "../../../ipc/mock";

const row = (item: HistoryItem) => screen.getByTestId(`catalog-row-${item.id}`);
const notice = (item: HistoryItem) => screen.findByTestId(`catalog-transcript-${item.id}`);

async function catalog(opts: MockBackendOptions = {}) {
  const app = await renderApp({ route: "catalog", ...opts });
  const { history } = app.be.snapshot();
  const pick = (which: (h: HistoryItem) => boolean) => history.slice(0, 20).find(which)!;
  const free = (h: HistoryItem) => h.exists && !h.transcript;
  await screen.findByTestId(`catalog-row-${history[0].id}`);
  return {
    ...app,
    video: pick((h) => free(h) && h.kind === "video" && h.extractor === "youtube"),
    bare: pick((h) => free(h) && h.extractor !== "youtube"),
    done: pick((h) => h.transcript),
  };
}

type App = Awaited<ReturnType<typeof catalog>>;

/** Whether it has a text to open. */
async function hasText(app: App, item: HistoryItem) {
  const menu = await openMore(app, item.title);
  const found = within(menu).queryByRole("menuitem", { name: "Abrir texto" }) !== null;
  await app.user.keyboard("{Escape}");
  return found;
}

async function ask(app: App, item: HistoryItem) {
  await choose(app, item.title, "Transcribir");
  return screen.findByRole("dialog", { name: "Transcribir" });
}

async function translate(app: App, item: HistoryItem, to: string) {
  const dialog = await ask(app, item);
  await app.user.selectOptions(within(dialog).getByLabelText("Traducir a"), to);
  const go = { name: /^(Transcribir|Traducir)$/ };
  await app.user.click(within(dialog).getByRole("button", go));
  await app.tick(1);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
}

const started = ({ be }: App) => calls(be, "transcript_start").map((c) => c.args!.req);

describe("Traducir", () => {
  it("nothing is translated unless it is asked for", async () => {
    const app = await catalog();
    const { user, tick, video } = app;
    const dialog = await ask(app, video);
    const to = within(dialog).getByLabelText("Traducir a");
    expect(to).toHaveDisplayValue("No traducir");
    expect(to).toHaveAccessibleDescription(/Guarda los dos idiomas/);
    // 37 and «No traducir»; there is no model for Maltese.
    expect(within(to).getAllByRole("option")).toHaveLength(38);
    expect(within(to).queryByRole("option", { name: "Maltés" })).toBeNull();

    // To the language that is spoken makes no sense.
    await user.selectOptions(to, "Español");
    expect(within(dialog).getByText(/puede fallar en nombres, jerga/)).toBeVisible();
    await user.selectOptions(within(dialog).getByLabelText("Idioma hablado"), "Español");
    expect(to).toHaveDisplayValue("No traducir");
    expect(within(to).queryByRole("option", { name: "Español" })).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Transcribir" }));
    await tick(1);
    expect(started(app)).toEqual([
      { itemId: video.id, language: "es", useCaptions: true, translateTo: null, video: false },
    ]);
  });

  it("without a translator for this system, doesn't offer it", async () => {
    const app = await catalog({ noAddons: true });
    const dialog = await ask(app, app.video);
    expect(within(dialog).queryByLabelText("Traducir a")).toBeNull();
  });

  it("shows how far it is and ends with the translation one click away", async () => {
    const app = await catalog({ scenario: "complete" });
    const { tick, video } = app;
    await translate(app, video, "Inglés");
    await tick(3000);
    expect(within(row(video)).getByRole("status")).toHaveTextContent("Traduciendo");
    const name = `Avance de la traducción de ${video.title}`;
    const bar = within(row(video)).getByRole("progressbar", { name });
    expect(Number(bar.getAttribute("aria-valuenow"))).toBeGreaterThan(0);
    await tick(3000);
    expect(screen.getByText("Traducción guardada")).toBeInTheDocument();
    expect(await hasText(app, video)).toBe(true);
  });

  it("a file that has its text is only translated, and says so", async () => {
    const app = await catalog({ scenario: "complete" });
    const { user, tick, done } = app;
    const dialog = await ask(app, done);
    const site = { name: /^Usar los subtítulos del sitio si los hay/ };
    expect(within(dialog).getByRole("checkbox", site)).toBeVisible();
    await user.selectOptions(within(dialog).getByLabelText("Traducir a"), "Inglés");
    expect(within(dialog).queryByRole("checkbox", site)).toBeNull();
    expect(dialog).toHaveAccessibleDescription(/Este archivo ya tiene su texto/);
    await user.click(within(dialog).getByRole("button", { name: "Traducir" }));
    await tick(1);
    // Neither the site nor the transcriber.
    expect(within(row(done)).getByRole("status")).toHaveTextContent("Traduciendo");
    await tick(3000);
    expect(screen.getByText("Traducción guardada")).toBeInTheDocument();

    // Again, it only asks about the translation.
    await translate(app, done, "Inglés");
    await tick(3000);
    const files = within(await notice(done)).getAllByText(/\.(srt|txt)$/);
    for (const file of files) expect(file).toHaveTextContent(/\.en\.(srt|txt)$/);
  });

  it("installs the translator with its languages and goes on", async () => {
    const app = await catalog();
    const { be, user, tick, video } = app;
    await translate(app, video, "Francés");
    await tick(3000);
    const offer = await notice(video);
    expect(within(offer).getByText("Falta el Traductor")).toBeVisible();
    // The program and two languages: it goes through English.
    expect(within(offer).getByText(/Se descargan 48,0 MiB/)).toBeVisible();
    expect(within(offer).getByText("El texto original ya está guardado.")).toBeVisible();
    // The original is there already.
    expect(await hasText(app, video)).toBe(true);
    expect(calls(be, "translator_install")).toHaveLength(0);

    await user.click(within(offer).getByRole("button", { name: /^Instalar y seguir: / }));
    await tick(600);
    expect(within(await notice(video)).getByRole("progressbar")).toHaveAccessibleName(
      "Descargando Traductor",
    );
    await tick(1500);
    expect(started(app)[1]).toEqual({
      itemId: video.id,
      language: "es",
      useCaptions: true,
      translateTo: "fr",
      video: false,
    });
    await tick(3000);
    expect(screen.getByText("Traducción guardada")).toBeInTheDocument();

    // To another language only what is missing is downloaded.
    await translate(app, video, "Alemán");
    await tick(1);
    const language = await notice(video);
    expect(within(language).getByText("Falta descargar el idioma")).toBeVisible();
    expect(within(language).getByText(/Se descargan 23,8 MiB/)).toBeVisible();
  });

  it("when only the translator can tell the language, asks once", async () => {
    const app = await catalog({ scenario: "complete" });
    const { be, user, tick, bare } = app;
    await api.depsRemove("translator");
    await translate(app, bare, "Francés");
    await tick(9000);
    const offer = await notice(bare);
    expect(within(offer).getByText(/Primero se descarga el Traductor/)).toBeVisible();
    await user.click(within(offer).getByRole("button", { name: /^Instalar y seguir: / }));
    await tick(2100);
    await tick(2100);
    expect(calls(be, "translator_install")).toHaveLength(2);
    await tick(3000);
    expect(screen.getByText("Traducción guardada")).toBeInTheDocument();
    expect(screen.queryByText(/quedó sin traducir/)).toBeNull();
  });

  it("canceling the download of the languages leaves the notice as it was", async () => {
    const app = await catalog();
    const { be, user, tick, video } = app;
    await translate(app, video, "Inglés");
    await tick(3000);
    const press = async (name: RegExp) =>
      user.click(within(await notice(video)).getByRole("button", { name }));
    await press(/^Instalar y seguir: /);
    await tick(300);
    await press(/^Cancelar: /);
    await tick(0);
    expect(within(await notice(video)).getByText("Falta el Traductor")).toBeVisible();
    expect(started(app)).toHaveLength(1);

    be.setDepFails("translator", true);
    await press(/^Instalar y seguir: /);
    await tick(2500);
    expect(within(await notice(video)).getByText("No se pudo instalar Traductor")).toBeVisible();
    be.setDepFails("translator", false);
    await press(/^Reintentar: /);
    await tick(2500);
    expect(started(app)).toHaveLength(2);
  });

  it("canceling a file that waits its turn leaves the other one alone", async () => {
    const app = await catalog();
    const { be, user, tick, video, done } = app;
    await translate(app, video, "Inglés");
    await tick(3000);
    await translate(app, done, "Alemán");
    await tick(3000);
    const press = async (item: HistoryItem, name: RegExp) =>
      user.click(within(await notice(item)).getByRole("button", { name }));
    await press(video, /^Instalar y seguir: /);
    await press(done, /^Instalar y seguir: /);
    await tick(300);
    await press(done, /^Cancelar: /);
    expect(calls(be, "deps_cancel")).toHaveLength(0);
    expect(
      within(await notice(done)).getByRole("button", { name: /^Instalar y seguir: / }),
    ).toBeVisible();
    await tick(2100);
    await tick(3000);
    expect(screen.getByText("Traducción guardada")).toBeInTheDocument();
    expect(calls(be, "translator_install")).toHaveLength(1);
  });

  it("the translator alone, from its card, is not enough", async () => {
    const app = await catalog();
    const { user, tick, video } = app;
    await translate(app, video, "Inglés");
    await tick(3000);
    void api.depsInstall("translator");
    await tick(2500);
    // Its languages are still missing, so nothing says that it is ready.
    const offer = await notice(video);
    expect(within(offer).getByText("Falta descargar el idioma")).toBeVisible();
    await user.click(within(offer).getByRole("button", { name: /^Instalar y seguir: / }));
    await tick(2500);
    await tick(3000);
    expect(screen.getByText("Traducción guardada")).toBeInTheDocument();
  });

  it("a text in that language is not a failure", async () => {
    const app = await catalog({ scenario: "complete" });
    const { user, tick, video } = app;
    await translate(app, video, "Español");
    await tick(3000);
    const said = await notice(video);
    expect(within(said).getByText("El texto ya está en ese idioma")).toBeVisible();
    expect(within(said).queryByRole("button", { name: /^Reintentar/ })).toBeNull();
    await user.click(within(said).getByRole("button", { name: /^Elegir el idioma: / }));
    const dialog = await screen.findByRole("dialog", { name: "Transcribir" });
    // It remembers where it was going.
    expect(within(dialog).getByLabelText("Traducir a")).toHaveDisplayValue("Español");
  });

  it("a translation that fails can be tried again, or its language chosen", async () => {
    const app = await catalog({ scenario: "complete" });
    const { be, user, tick, video } = app;
    await translate(app, video, "Inglés");
    await tick(3000);
    be.failTranscript(video.id, "translate_failed", "it stopped");
    await tick(0);
    const failed = await notice(video);
    expect(within(failed).getByText("No se pudo traducir")).toBeVisible();
    expect(within(failed).getByText("it stopped")).toBeVisible();
    expect(within(failed).getByRole("button", { name: /^Elegir el idioma: / })).toBeVisible();
    await user.click(within(failed).getByRole("button", { name: /^Reintentar: / }));
    await tick(0);
    expect(started(app)[1]).toMatchObject({ language: "es", translateTo: "en" });
  });
});
