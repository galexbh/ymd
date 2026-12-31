// The lyrics under review: hearing a line, correcting it, and pasting others.
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls, choose, renderApp } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import type { SingOrder } from "../../../ipc/types";
import { useNav } from "../../../store/nav";

const DRAFT = "Dos Manos - Grulla (video oficial)";
const WRITTEN = "Taller Kirie - Noche de papel";

async function review(title = DRAFT) {
  const app = await renderApp({ route: "karaoke", karaoke: "songs" });
  await screen.findByTestId("karaoke-songs");
  await choose(app, title, "Revisar la letra");
  await screen.findByRole("list", { name: "Letra" });
  const orders = () => calls(app.be, "karaoke_order").map((c) => c.args!.order as SingOrder);
  return { ...app, orders };
}

const line = (n: number) =>
  screen.getByRole<HTMLTextAreaElement>("textbox", { name: `Línea ${n}` });
const lines = () => screen.getAllByRole<HTMLTextAreaElement>("textbox").map((one) => one.value);
const row = (n: number) => line(n).closest("li")!;
const saved = (be: Awaited<ReturnType<typeof review>>["be"]) =>
  calls(be, "karaoke_save_lyrics")[0].args!.lines as { text: string; start: number | null }[];

afterEach(() => void vi.restoreAllMocks());

describe("Revisar la letra", () => {
  it("opens with the lines, their times and what to look at", async () => {
    const { user } = await review();
    expect(screen.getByRole("heading", { name: "Revisar la letra" })).toHaveFocus();
    expect(lines()).toHaveLength(12);
    expect(line(1)).toHaveValue("Esta noche el papel se despierta");
    expect(row(1)).toHaveTextContent("0:04");
    expect(row(7)).toHaveTextContent("Se oye poco claro");
    expect(screen.getByRole("status")).toHaveTextContent("1 línea por revisar de 12");
    expect(screen.getByText(/Esto es un borrador/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Volver a Karaoke" }));
    expect(screen.getByRole("heading", { name: "Karaoke" })).toHaveFocus();
  });

  it("a line is heard alone, with its voice, and stops at its end", async () => {
    const { be, user, tick, orders } = await review();
    // Nothing is open until a line is heard.
    expect(calls(be, "karaoke_sing")).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "Escuchar la línea 7" }));
    // It was heard: whoever listens decides.
    expect(row(7)).not.toHaveTextContent("Se oye poco claro");
    expect(screen.queryByText(/por revisar/)).toBeNull();
    expect(calls(be, "karaoke_sing")[0].args!.request).toMatchObject({
      music: 0.3,
      voice: 1,
      turn: null,
    });
    await tick(400);
    expect(orders().map((order) => order.do)).toEqual(["seek", "play"]);
    await user.click(screen.getByRole("button", { name: "Detener la línea 7" }));
    await tick(100);
    expect(orders().slice(-1)).toEqual([{ do: "pause" }]);
    expect(screen.getByRole("button", { name: "Escuchar la línea 7" })).toBeInTheDocument();

    // Another one does not open the song again.
    await user.click(screen.getByRole("button", { name: "Escuchar la línea 2" }));
    await tick(0);
    expect(calls(be, "karaoke_sing")).toHaveLength(1);
    act(() => useNav.getState().navigate("catalog"));
    await tick(0);
    expect(be.snapshot().karaoke.sing).toBeNull();
  });

  it("says what is wrong when it can't be heard", async () => {
    const { be, user, tick } = await review();
    be.karaoke.setSingFails("karaoke_failed");
    await user.click(screen.getByRole("button", { name: "Escuchar la línea 1" }));
    await tick(0);
    expect(screen.getByText("Karaoke se detuvo por un error")).toBeInTheDocument();
    be.karaoke.setSingFails(null);
    await user.click(screen.getByRole("button", { name: "Escuchar la línea 1" }));
    await tick(400);
    expect(screen.queryByText("Karaoke se detuvo por un error")).toBeNull();
    act(() => be.karaoke.interrupt("output"));
    expect(screen.getByText(/^No hay salida de sonido/)).toBeInTheDocument();
  });

  it("a line that is stopped while the song opens is not heard later", async () => {
    const { be, user, tick, orders } = await review();
    await user.click(screen.getByRole("button", { name: "Escuchar la línea 7" }));
    await user.click(screen.getByRole("button", { name: "Detener la línea 7" }));
    await tick(1000);
    expect(orders().map((order) => order.do)).not.toContain("play");
    expect(screen.getByRole("button", { name: "Escuchar la línea 7" })).toBeInTheDocument();
    expect(calls(be, "karaoke_sing")).toHaveLength(1);
  });

  it("of two lines asked for while the song opens, the last one is heard", async () => {
    const { be, user, tick, orders } = await review();
    const { start } = (
      await api.karaokeLyrics(
        be.snapshot().karaoke.songs.find((song) => song.title === DRAFT)!.itemId,
      )
    ).lines[1];
    await user.click(screen.getByRole("button", { name: "Escuchar la línea 7" }));
    await tick(100);
    await user.click(screen.getByRole("button", { name: "Escuchar la línea 2" }));
    await tick(1000);
    expect(orders()).toEqual([
      { do: "seek", ms: start - 150 },
      { do: "play", microphone: false },
    ]);
    expect(screen.getByRole("button", { name: "Detener la línea 2" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Escuchar la línea 7" })).toBeInTheDocument();
  });

  it("whoever leaves while it is saved is not brought back", async () => {
    const { user, tick } = await review();
    fireEvent.change(line(1), { target: { value: "Otra cosa" } });
    await user.click(screen.getByRole("button", { name: "Guardar y cantar" }));
    await user.click(screen.getByTestId("nav-queue"));
    await tick(2000);
    expect(useNav.getState().route).toBe("queue");
    expect(screen.queryByTestId("sing")).toBeNull();
  });

  it("if it can't be saved, whoever left is told", async () => {
    const { user, tick } = await review();
    let fail = (_: unknown) => {};
    vi.spyOn(api, "karaokeSaveLyrics").mockReturnValue(new Promise((_, no) => (fail = no)));
    fireEvent.change(line(1), { target: { value: "Otra cosa" } });
    await user.click(screen.getByRole("button", { name: "Guardar y cantar" }));
    await user.click(screen.getByTestId("nav-queue"));
    fail({ code: "disk_full", detail: "" });
    await tick(0);
    expect(await screen.findByText(DRAFT)).toBeInTheDocument();
  });

  it("Enter splits a line, Backspace takes an empty one away, and the focus follows", async () => {
    const { user } = await review();
    const field = line(1);
    await user.click(field);
    field.setSelectionRange("Esta noche".length, "Esta noche".length);
    await user.keyboard("{Enter}");
    expect(lines().slice(0, 3)).toEqual([
      "Esta noche",
      "el papel se despierta",
      "y la luna nos viene a escuchar",
    ]);
    expect(line(2)).toHaveFocus();
    expect(line(2).selectionStart).toBe(0);
    // A new line has no time yet, so there is nothing to hear.
    expect(within(row(2)).queryByRole("button")).toBeNull();
    await user.clear(line(2));
    await user.keyboard("{Backspace}");
    expect(lines()).toHaveLength(12);
    expect(line(1)).toHaveFocus();
    expect(line(1).selectionStart).toBe("Esta noche".length);
  });

  it("several lines pasted in one become lines", async () => {
    await review();
    fireEvent.change(line(2), { target: { value: "uno\r\ndos\ntres" } });
    expect(lines().slice(1, 4)).toEqual(["uno", "dos", "tres"]);
    expect(lines()).toHaveLength(14);
    expect(line(4)).toHaveFocus();
  });

  it("saves what changed, without the empty ones, and opens the song", async () => {
    const { be, user, tick } = await review();
    const song = be.snapshot().karaoke.songs.find((s) => s.title === DRAFT)!;
    const before = (await api.karaokeLyrics(song.itemId)).lines;
    fireEvent.change(line(1), { target: { value: "  Otra cosa  " } });
    fireEvent.change(line(3), { target: { value: "" } });
    await user.click(screen.getByRole("button", { name: "Guardar y cantar" }));
    expect(screen.getByRole("button", { name: /Poniendo la letra a tiempo/ })).toBeInTheDocument();
    expect(line(1)).toBeDisabled();
    expect(saved(be)).toHaveLength(11);
    expect(saved(be)[0]).toEqual({ text: "Otra cosa", start: before[0].start });
    // What nobody touched goes back as it came: that is what keeps its times.
    expect(saved(be)[1]).toEqual({
      text: before[1].words.map((word) => word.text).join(" "),
      start: before[1].start,
    });
    await tick(900);
    expect(await screen.findByTestId("before-singing")).toBeInTheDocument();
    expect(be.snapshot().karaoke.songs.find((s) => s.title === DRAFT)!.reviewed).toBe(true);
  });

  it("what was changed waits for whoever leaves without saving", async () => {
    const app = await review();
    fireEvent.change(line(1), { target: { value: "Otra cosa" } });
    await app.user.click(screen.getByTestId("nav-queue"));
    await app.user.click(screen.getByTestId("nav-karaoke"));
    await choose(app, DRAFT, "Revisar la letra");
    await waitFor(() => expect(line(1)).toHaveValue("Otra cosa"));
  });

  it("a failure keeps what was written", async () => {
    const { user } = await review();
    vi.spyOn(api, "karaokeSaveLyrics").mockRejectedValue({ code: "karaoke_failed", detail: "x" });
    fireEvent.change(line(1), { target: { value: "Otra cosa" } });
    await user.click(screen.getByRole("button", { name: "Guardar y cantar" }));
    expect(await screen.findByText("Karaoke se detuvo por un error")).toBeInTheDocument();
    expect(line(1)).toHaveValue("Otra cosa");
    expect(line(1)).toBeEnabled();
  });

  it("lyrics that are right are sung without saving them again", async () => {
    const { be, user } = await review("Gato en Casa - Ventana al sur");
    expect(screen.queryByText(/por revisar/)).toBeNull();
    await user.click(screen.getByRole("button", { name: "Cantar" }));
    expect(await screen.findByTestId("before-singing")).toBeInTheDocument();
    expect(calls(be, "karaoke_save_lyrics")).toHaveLength(0);
  });

  it("other lyrics replace them whole", async () => {
    const { user, tick } = await review(WRITTEN);
    fireEvent.change(line(1), { target: { value: "Otra cosa" } });
    await user.click(screen.getByRole("button", { name: "Pegar otra letra" }));
    const dialog = within(screen.getByRole("dialog", { name: "Pegar otra letra" }));
    expect(dialog.getByRole("button", { name: "Reemplazar la letra" })).toBeDisabled();
    fireEvent.change(dialog.getByRole("textbox"), { target: { value: "uno\n\ndos\ntres" } });
    await user.click(dialog.getByRole("button", { name: "Reemplazar la letra" }));
    await tick(900);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(lines()).toEqual(["uno", "dos", "tres"]);
    expect(screen.getByText(/Es la letra que pegaste/)).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("1 línea por revisar de 3");
  });

  it("lyrics with no words in them are said in the dialog", async () => {
    const { user } = await review();
    vi.spyOn(api, "karaokePasteLyrics").mockRejectedValue({ code: "no_lyrics", detail: "" });
    await user.click(screen.getByRole("button", { name: "Pegar otra letra" }));
    const dialog = within(screen.getByRole("dialog", { name: "Pegar otra letra" }));
    fireEvent.change(dialog.getByRole("textbox"), { target: { value: "♪" } });
    await user.click(dialog.getByRole("button", { name: "Reemplazar la letra" }));
    expect(await dialog.findByText("No se encontró una letra que cantar")).toBeInTheDocument();
    expect(dialog.getByRole("textbox")).toHaveValue("♪");
  });

  it("without the original voice a line is all that sounds, and other words have no place", async () => {
    const { be, user, tick } = await review("Gato en Casa - Ventana al sur");
    await user.click(screen.getByRole("button", { name: "Escuchar la línea 2" }));
    const heard = calls(be, "karaoke_sing")[0].args!.request;
    expect(heard).toMatchObject({ music: 1, voice: 1, turn: null });
    await user.click(screen.getByRole("button", { name: "Pegar otra letra" }));
    const dialog = within(screen.getByRole("dialog", { name: "Pegar otra letra" }));
    fireEvent.change(dialog.getByRole("textbox"), { target: { value: "otra letra" } });
    await user.click(dialog.getByRole("button", { name: "Reemplazar la letra" }));
    await tick(900);
    expect(await dialog.findByText("Esta versión no trae la voz original")).toBeInTheDocument();
    expect(dialog.getByRole("textbox")).toHaveValue("otra letra");
  });

  it("can be read again when it could not be read", async () => {
    const read = vi.spyOn(api, "karaokeLyrics");
    read.mockRejectedValueOnce({ code: "song_damaged", detail: "bad" });
    const app = await renderApp({ route: "karaoke", karaoke: "songs" });
    await screen.findByTestId("karaoke-songs");
    await choose(app, DRAFT, "Revisar la letra");
    expect(await screen.findByText("No se puede abrir la canción preparada")).toBeInTheDocument();
    await app.user.click(screen.getByRole("button", { name: "Reintentar" }));
    expect(await screen.findByRole("list", { name: "Letra" })).toBeInTheDocument();
  });
});
