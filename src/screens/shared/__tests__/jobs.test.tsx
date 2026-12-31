// The download card in each of the eight stages: the word, the bar, the figures and the actions.
import { act } from "react";
import { screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import * as native from "../../../app/native";
import { renderApp } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import type { Job, JobStage } from "../../../ipc/types";
import { useJobs } from "../../../store/jobs";

const MiB = 1024 * 1024;

async function card(stage: JobStage, extra: Partial<Job> = {}) {
  const { tick } = await renderApp({ settings: { language: "es" } });
  await api.enqueue({
    url: "https://www.youtube.com/watch?v=abcdef12345",
    presetId: "best",
    playlistItems: null,
    outputDir: null,
    videoPassword: null,
    twofactor: null,
    clip: null,
    album: null,
    title: "Preludio",
    thumbnail: null,
  });
  await tick(0);
  const [job] = Object.values(useJobs.getState().jobs);
  act(() => useJobs.getState().upsert({ ...job, title: "Preludio", stage, ...extra }));
  const el = screen.getByTestId(`queue-item-${job.id}`);
  const actions = within(el)
    .getAllByRole("button")
    .map((b) => b.getAttribute("aria-label"));
  return { el, actions };
}

const CASES: { stage: JobStage; word: string; active: boolean; extra?: Partial<Job> }[] = [
  { stage: "queued", word: "En cola", active: false, extra: { downloadedBytes: null } },
  { stage: "downloading", word: "Descargando", active: true },
  { stage: "merging", word: "Uniendo", active: true },
  { stage: "postprocessing", word: "Procesando", active: true },
  { stage: "paused", word: "En pausa", active: false, extra: { downloadedBytes: null } },
  { stage: "done", word: "Archivado", active: false, extra: { filepath: "C:\\v\\Preludio.mp4" } },
  {
    stage: "error",
    word: "Fallido",
    active: false,
    extra: { error: { code: "unknown", detail: "ERROR: x" } },
  },
  { stage: "canceled", word: "Anulado", active: false },
];

describe("download card", () => {
  it.each(CASES)("$stage says it in words and an icon", async ({ stage, word, active, extra }) => {
    const { el, actions } = await card(stage, extra);
    expect(el).toHaveAttribute("data-stage", stage);
    const chip = within(el).getByText(word).parentElement!;
    expect(chip.querySelector("svg")).not.toBeNull();
    // only work that has started has a bar
    expect(within(el).queryAllByRole("progressbar")).toHaveLength(active ? 1 : 0);

    const has = (verb: string) => actions.some((a) => a?.startsWith(verb));
    const over = stage === "done" || stage === "error" || stage === "canceled";
    expect(has("Cancelar")).toBe(!over);
    expect(has("Pausar")).toBe(active || stage === "queued");
    expect(has("Reanudar")).toBe(stage === "paused");
    expect(has("Reintentar")).toBe(stage === "error" || stage === "canceled");
    expect(has("Quitar")).toBe(over);
    expect(has("Abrir")).toBe(stage === "done");
  });

  it("while downloading, reads the share, the sizes, the speed and the time left", async () => {
    const { el } = await card("downloading", {
      downloadedBytes: 25 * MiB,
      totalBytes: 100 * MiB,
      speed: 5 * MiB,
      eta: 15,
    });
    const bar = within(el).getByRole("progressbar");
    expect(bar.firstElementChild).toHaveStyle({ width: "25%" });
    const text = el.textContent!.replace(/\s+/g, " ");
    expect(text).toContain("25 %");
    // one unit for both sizes when they share it
    expect(text).toContain("25,0 de 100,0 MiB");
    expect(text).toContain("5,0 MiB/s");
    expect(text).toMatch(/Resta 0?0:15/);
  });

  it.each(["paused", "queued"] as const)("%s keeps what it had: a still bar", async (stage) => {
    const { el } = await card(stage, {
      progress: 0.25,
      downloadedBytes: 25 * MiB,
      totalBytes: 100 * MiB,
    });
    const bar = within(el).getByRole("progressbar");
    expect(bar.firstElementChild).toHaveStyle({ width: "25%" });
    expect(bar.className).toMatch(/still/);
    const text = el.textContent!.replace(/\s+/g, " ");
    expect(text).toContain("25 %");
    expect(text).toContain("25,0 de 100,0 MiB");
    expect(text).not.toMatch(/MiB\/s|Resta/);
  });

  it.each([
    ["watch?v=abcdef12345", "El archivo se descargó, pero no está en el Catálogo"],
    [
      "playlist?list=PLabc123",
      "Al menos un archivo de la lista se descargó, pero no está en el Catálogo",
    ],
  ])("says that a file of %s is not in the Catalog", async (link, words) => {
    const { be, tick } = await renderApp({ route: "queue" });
    const download = async () => {
      const { id } = await api.enqueue({
        url: `https://www.youtube.com/${link}`,
        presetId: "best",
        playlistItems: link.startsWith("playlist") ? [1, 2] : null,
        outputDir: null,
        videoPassword: null,
        twofactor: null,
        clip: null,
        album: null,
        title: null,
        thumbnail: null,
      });
      await tick(120_000);
      return screen.getByTestId(`queue-item-${id}`);
    };
    const filed = await download();
    be.setCatalogFull(true);
    const lost = await download();
    // It is no failure: the file is there, and can be opened.
    for (const el of [filed, lost]) expect(el).toHaveAttribute("data-stage", "done");
    expect(within(lost).getByRole("status")).toHaveTextContent(words);
    expect(within(lost).getByRole("button", { name: /^Abrir/ })).toBeInTheDocument();
    expect(within(filed).queryByRole("status")).toBeNull();
  });

  it("says that there was no room for its album", async () => {
    const { el } = await card("done", { noAlbum: true });
    expect(within(el).getByRole("status")).toHaveTextContent(
      "No caben más álbumes: la descarga está en el Catálogo, sin álbum",
    );
  });

  it.each([
    ["best", "Mejor calidad"],
    ["other-mp3-320", "MP3 320 kbps"],
    ["fit-480", "MP4 480p"],
    ["other-gone", "Video"],
  ])("names the format of %s, also when the bot asked for it", async (presetId, name) => {
    const { el } = await card("downloading", { presetId });
    expect(within(el).getByText(name)).toBeInTheDocument();
  });

  it("shows a failure with its fix, which folds away", async () => {
    const { el } = await card("error", { error: { code: "unknown", detail: "ERROR: roto" } });
    expect(within(el).getByText("ERROR: roto")).toBeInTheDocument();
    const fold = within(el).getByRole("button", { expanded: true });
    act(() => fold.click());
    expect(within(el).queryByText("ERROR: roto")).toBeNull();
    expect(within(el).getByRole("button", { expanded: false })).toBeInTheDocument();
  });

  it("opens the link of a download that the site limited", async () => {
    const open = vi.spyOn(native, "openExternal").mockResolvedValue();
    const { el } = await card("error", { error: { code: "rate_limited", detail: "ERROR: 429" } });
    act(() => within(el).getByRole("button", { name: "Abrir en el navegador" }).click());
    expect(open).toHaveBeenCalledExactlyOnceWith("https://www.youtube.com/watch?v=abcdef12345");
  });
});
