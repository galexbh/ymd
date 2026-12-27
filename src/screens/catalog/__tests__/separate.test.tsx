// Separating the voice from the Catálogo: the dialog, the row while it works, and how it ends.
import { act, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { calls, choose, more, openMore, renderApp } from "../../../app/__tests__/harness";
import type { HistoryItem } from "../../../ipc/types";
import type { MockBackendOptions } from "../../../ipc/mock";
import { useDeps } from "../../../store/deps";

const row = (item: HistoryItem) => screen.getByTestId(`catalog-row-${item.id}`);
const notice = (item: HistoryItem) => screen.findByTestId(`catalog-separation-${item.id}`);
const noNotice = (item: HistoryItem) =>
  expect(screen.queryByTestId(`catalog-separation-${item.id}`)).toBeNull();

async function catalog(opts: MockBackendOptions = {}) {
  const app = await renderApp({ route: "catalog", scenario: "complete", ...opts });
  const { history } = app.be.snapshot();
  const pick = (which: (h: HistoryItem) => boolean) => history.slice(0, 20).find(which)!;
  await screen.findByTestId(`catalog-row-${history[0].id}`);
  return {
    ...app,
    video: pick((h) => h.exists && h.kind === "video"),
    song: pick((h) => h.exists && h.kind === "audio"),
    other: history.slice(0, 20).filter((h) => h.exists && h.kind === "audio")[1],
    gone: pick((h) => !h.exists),
  };
}

type App = Awaited<ReturnType<typeof catalog>>;

async function ask(app: App, item: HistoryItem) {
  await choose(app, item.title, "Separar voz");
  const dialog = await screen.findByRole("dialog", { name: "Separar voz" });
  // It asks the graphics card.
  await act(async () => {});
  return dialog;
}

/** From the menu to the start. The dialog remembers the last choice, so it is always set. */
async function separate(
  app: App,
  item: HistoryItem,
  { outputs = [/^Instrumental/], best = false }: { outputs?: RegExp[]; best?: boolean } = {},
) {
  const { user, tick } = app;
  const dialog = within(await ask(app, item));
  for (const box of dialog.getAllByRole("checkbox") as HTMLInputElement[]) {
    const name = box.closest("label")?.textContent ?? "";
    if (box.checked !== outputs.some((o) => o.test(name))) await user.click(box);
  }
  await user.click(dialog.getByRole("radio", { name: best ? "Mejor" : "Rápida" }));
  await user.click(dialog.getByRole("button", { name: /^(Separar|Descargar y separar)$/ }));
  await tick(1);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
}

const started = ({ be }: App) => calls(be, "separation_start").map((c) => c.args!.req);

describe("Separar voz", () => {
  for (const [why, scenario] of [
    ["without the add-on", "ready"],
    ["for a file that is gone", "complete"],
  ] as const) {
    it(`nothing of it shows ${why}`, async () => {
      const app = await catalog({ scenario });
      const item = scenario === "ready" ? app.song : app.gone;
      const menu = await openMore(app, item.title);
      expect(within(menu).getByRole("menuitem", { name: "Volver a descargar" })).toBeVisible();
      expect(within(menu).queryByRole("menuitem", { name: "Separar voz" })).toBeNull();
    });
  }

  it("asks what to save and how, and needs something to save", async () => {
    const app = await catalog();
    const { user, song, video } = app;
    let dialog = within(await ask(app, song));
    expect(screen.getByRole("dialog")).toHaveAccessibleDescription(
      expect.stringContaining("junto al original, sin tocarlo"),
    );
    expect(dialog.getAllByRole("checkbox")).toHaveLength(2);
    const instrumental = dialog.getByRole("checkbox", { name: /^Instrumental/ });
    expect(instrumental).toBeChecked();
    expect(instrumental).toHaveFocus();
    const start = dialog.getByRole("button", { name: "Separar" });
    await user.click(instrumental);
    expect(start).toBeDisabled();
    await user.click(instrumental);
    expect(start).toBeEnabled();
    await user.click(dialog.getByRole("button", { name: "Cancelar" }));
    expect(more(song.title)).toHaveFocus();
    expect(started(app)).toEqual([]);

    // Only a video has a karaoke.
    dialog = within(await ask(app, video));
    expect(dialog.getByRole("checkbox", { name: /^Video de karaoke/ })).not.toBeChecked();
  });

  it("shows how far it is and how long is left, and ends in a notice that opens it", async () => {
    const app = await catalog();
    const { be, user, tick, video } = app;
    await separate(app, video, { outputs: [/^Solo la voz/, /^Video de karaoke/] });
    expect(started(app)).toEqual([
      { itemId: video.id, outputs: ["vocals", "karaoke"], quality: "fast" },
    ]);
    const status = () => within(row(video)).getByRole("status");
    expect(status()).toHaveTextContent(`${video.title}: Preparando el audio`);
    expect(more(video.title)).toHaveFocus();
    await tick(1700);
    expect(status()).toHaveTextContent(/: Separando$/);
    const name = `Avance de la separación de ${video.title}`;
    const bar = within(row(video)).getByRole("progressbar", { name });
    expect(bar).toHaveAttribute("aria-valuenow", "30");
    expect(within(row(video)).getByText(/^Faltan /)).toBeVisible();

    await tick(4000);
    expect(within(row(video)).queryByRole("status")).toBeNull();
    expect(screen.getByText("Separación guardada")).toBeInTheDocument();
    const target = { kind: "separation", id: video.id, output: "vocals" };
    await user.click(screen.getByRole("button", { name: "Abrir" }));
    expect(calls(be, "open_item").slice(-1)[0].args!.target).toEqual({ ...target, folder: false });

    // The dialog remembers the choice, and shows what the file has already.
    const dialog = within(await ask(app, video));
    const made = dialog.getByRole("checkbox", { name: /^Solo la voz/ });
    expect(made).toBeChecked();
    expect(made).toHaveAccessibleName(/Ya está guardado/);
    expect(dialog.getByRole("checkbox", { name: /^Instrumental/ })).not.toHaveAccessibleName(
      /Ya está guardado/,
    );
    await user.click(dialog.getByRole("button", { name: "Abrir Video de karaoke" }));
    expect(calls(be, "open_item").slice(-1)[0].args!.target).toMatchObject({ output: "karaoke" });
  });

  it("asks once before replacing, and only then works", async () => {
    const app = await catalog();
    const { user, tick, song } = app;
    const both = { outputs: [/^Instrumental/, /^Solo la voz/] };
    await separate(app, song, both);
    await tick(6000);
    await separate(app, song, both);
    let question = within(await notice(song));
    expect(question.getByText("Ya hay archivos con esos nombres")).toBeVisible();
    expect(question.getByText(/ \(instrumental\)\.\w+$/)).toBeVisible();
    expect(question.getByText(/ \(voz\)\.\w+$/)).toBeVisible();
    await user.click(question.getByRole("button", { name: /^Descartar: / }));
    await tick(1);
    noNotice(song);
    expect(more(song.title)).toHaveFocus();

    await separate(app, song, both);
    question = within(await notice(song));
    await user.click(question.getByRole("button", { name: /^Reemplazar: / }));
    await tick(1);
    noNotice(song);
    expect(within(row(song)).getByRole("status")).toHaveTextContent("Preparando el audio");
    await tick(6000);
    expect(screen.getAllByText("Separación guardada").length).toBeGreaterThan(0);
  });

  it("one at a time with the transcripts, and any of them can be canceled", async () => {
    const app = await catalog();
    const { user, tick, song, other } = app;
    await separate(app, song);
    await choose(app, other.title, "Transcribir");
    const dialog = await screen.findByRole("dialog", { name: "Transcribir" });
    await user.click(within(dialog).getByRole("button", { name: "Transcribir" }));
    await tick(1);
    await separate(app, other);
    // Both of the second file wait, and the menu has the two.
    const waiting = within(row(other)).getAllByRole("status");
    expect(waiting.map((w) => w.textContent)).toEqual([
      `${other.title}: En cola para transcribir`,
      `${other.title}: En cola para separar`,
    ]);
    await choose(app, other.title, "Cancelar la transcripción");
    await tick(1);
    expect(within(row(other)).getByRole("status")).toHaveTextContent("En cola para separar");

    const cancel = `Cancelar la separación de ${song.title}`;
    await user.click(within(row(song)).getByRole("button", { name: cancel }));
    await tick(1);
    expect(within(row(song)).queryByRole("status")).toBeNull();
    expect(more(song.title)).toHaveFocus();
    expect(within(row(other)).getByRole("status")).toHaveTextContent("Preparando el audio");
  });

  it("Mejor says how large it is, downloads it on the click and goes on", async () => {
    const app = await catalog();
    const { be, user, tick, song } = app;
    const dialog = within(await ask(app, song));
    await user.click(dialog.getByRole("radio", { name: "Mejor" }));
    expect(dialog.getByText("La primera vez se descargan 240,0 MiB.")).toBeVisible();
    expect(calls(be, "separator_install")).toHaveLength(0);
    await user.click(dialog.getByRole("button", { name: "Descargar y separar" }));
    await tick(600);
    const working = within(await notice(song));
    expect(working.getByText(/^Preparando el Separador/)).toBeVisible();
    expect(working.getByRole("progressbar")).toHaveAccessibleName("Descargando Separador");
    expect(more(song.title)).toHaveFocus();
    // Nothing failed: nobody is told that it did.
    expect(screen.queryByText(/^No se pudo separar «/)).toBeNull();
    await tick(2000);
    expect(calls(be, "separator_install")).toHaveLength(1);
    noNotice(song);
    expect(started(app)).toHaveLength(2);
    await tick(15_000);
    expect(screen.getByText("Separación guardada")).toBeInTheDocument();

    // From now on it is there.
    const again = within(await ask(app, song));
    expect(again.getByRole("radio", { name: "Mejor" })).toBeChecked();
    expect(again.queryByText(/La primera vez/)).toBeNull();
    expect(again.getByRole("button", { name: "Separar" })).toBeEnabled();
  });

  it("the download can be given up, fail, and be tried again", async () => {
    const app = await catalog();
    const { be, user, tick, song, other } = app;
    await separate(app, song, { best: true });
    await tick(300);
    await user.click(within(await notice(song)).getByRole("button", { name: /^Cancelar: / }));
    await tick(1);
    expect(calls(be, "deps_cancel")[0].args).toEqual({ id: "separator" });
    const offer = within(await notice(song));
    expect(offer.getByText("Falta descargar el modelo de Mejor")).toBeVisible();
    expect(offer.getByText(/Se descargan 240,0 MiB, una sola vez/)).toBeVisible();

    be.setDepFails("separator", true);
    await user.click(offer.getByRole("button", { name: /^Instalar y seguir: / }));
    await tick(2500);
    const failed = within(await notice(song));
    expect(failed.getByText("No se pudo instalar Separador")).toBeVisible();
    be.setDepFails("separator", false);

    // Another file brings it: this one learns that it is there.
    await separate(app, other, { best: true });
    await tick(2500);
    const ready = within(await notice(song));
    expect(ready.getByText("Ya está todo para separar")).toBeVisible();
    await user.click(ready.getByRole("button", { name: /^Separar: / }));
    await tick(1);
    expect(within(row(song)).getByRole("status")).toHaveTextContent("En cola para separar");
  });

  it("stopped from its card, the download leaves the file as it was", async () => {
    const app = await catalog();
    await separate(app, app.song, { best: true });
    await app.tick(300);
    await useDeps.getState().cancel("separator");
    await app.tick(2500);
    expect(started(app)).toHaveLength(1);
    expect(screen.queryByText(/^No se pudo separar «/)).toBeNull();
    const offer = within(await notice(app.song));
    expect(offer.getByText("Falta descargar el modelo de Mejor")).toBeVisible();
  });

  it("without a graphics card there is only Rápida, and it says why", async () => {
    const app = await catalog({ noGraphics: true });
    const dialog = within(await ask(app, app.song));
    expect(dialog.getByRole("radio", { name: "Mejor" })).toBeDisabled();
    expect(dialog.getByRole("radio", { name: "Rápida" })).toBeChecked();
    expect(dialog.getByText(/necesita una tarjeta gráfica compatible/)).toBeVisible();
    await app.user.click(dialog.getByRole("button", { name: "Separar" }));
    await app.tick(1);
    expect(started(app)).toMatchObject([{ quality: "fast" }]);
  });

  it("offers what fixes each failure", async () => {
    const app = await catalog();
    const { be, user, tick, song } = app;
    const names = async () =>
      within(await notice(song))
        .getAllByRole("button")
        .map((b) => b.getAttribute("aria-label") ?? b.textContent)
        .map((name) => name!.split(":")[0]);
    await separate(app, song);
    const fail = (...args: [Parameters<typeof be.failSeparation>[1], string?]) =>
      act(() => be.failSeparation(song.id, ...args));

    fail("no_audio");
    expect(within(await notice(song)).getByText("No hay nada que separar.")).toBeVisible();
    expect(await names()).toEqual(["Descartar aviso"]);
    fail("disk_full");
    expect(await names()).toEqual(["Abrir carpeta", "Reintentar", "Descartar aviso"]);
    fail("ffmpeg_missing");
    expect((await names())[0]).toBe("Instalar ffmpeg");
    fail("separate_failed", "stopped (code 1)");
    expect(await names()).toEqual(expect.arrayContaining(["Reintentar", "Descartar aviso"]));
    expect(await names()).not.toContain("Usar Rápida");
    await user.click(within(await notice(song)).getByRole("button", { name: /^Descartar aviso/ }));
    await tick(1);
    noNotice(song);

    // Mejor has a way out that doesn't need the graphics card.
    await separate(app, song, { best: true });
    await tick(2500);
    fail("separate_failed", "the graphics card stopped answering");
    const best = within(await notice(song));
    expect(best.getByText(/usa Rápida, que no necesita la tarjeta/)).toBeVisible();
    await user.click(best.getByRole("button", { name: /^Usar Rápida: / }));
    await tick(1);
    noNotice(song);
    expect(started(app).slice(-1)).toMatchObject([{ quality: "fast" }]);
    fail("unknown", "?");
    await user.click(within(await notice(song)).getByRole("button", { name: /^Reintentar: / }));
    await tick(1);
    expect(within(row(song)).getByRole("status")).toBeInTheDocument();
  });

  it("without the add-on, a run left behind offers to install all of it", async () => {
    const app = await catalog();
    const { be, tick, song } = app;
    await separate(app, song);
    act(() => be.failSeparation(song.id, "separator_missing"));
    await act(() => useDeps.getState().remove("separator"));
    await tick(1);
    expect(within(await notice(song)).getByText("Falta el Separador")).toBeVisible();
  });

  it("keeps the dialog open when it can't even start", async () => {
    const app = await catalog();
    const { be, user, tick, song } = app;
    const dialog = within(await ask(app, song));
    // Another window emptied the catalog.
    await be.invoke("history_clear");
    await user.click(dialog.getByRole("button", { name: "Separar" }));
    await tick(1);
    expect(dialog.getByText("El archivo cambió o ya no está")).toBeVisible();
    expect(dialog.getByRole("button", { name: "Separar" })).toBeEnabled();
  });
});
