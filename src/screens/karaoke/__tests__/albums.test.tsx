// The albums of the catalog in Karaoke: which songs are seen, and which one comes next.
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls, choose, renderApp, type Harness } from "../../../app/__tests__/harness";
import type { MockBackendOptions } from "../../../ipc/mock";
import { api } from "../../../ipc/commands";
import { nextAfter, useKaraoke } from "../../../store/karaoke";
import { useNav } from "../../../store/nav";
import { useSinging } from "../../../store/singing";

const DRAFT = "Dos Manos - Grulla (video oficial)";
const PAPER = "Taller Kirie - Noche de papel";
const KITE = "Los de Abril - Cometa roja";
const CAT = "Gato en Casa - Ventana al sur";
const GONE = "Lado B - Cinta azul";
const LIVE = "Kilómetro Nueve - Camino a la sierra (en vivo en el Teatro de la Estación)";
const ALL = [DRAFT, PAPER, KITE, CAT, GONE, LIVE];

const EVERYTHING = { search: null, kind: null, album: null, limit: 100, offset: 0 };

afterEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

async function open(opts: MockBackendOptions = {}) {
  const app = await renderApp({ karaoke: "songs", albums: "some", route: "karaoke", ...opts });
  await screen.findByTestId("karaoke-songs");
  return app;
}
const pick = () => screen.findByRole<HTMLSelectElement>("combobox", { name: "Álbum" });
const names = () =>
  within(screen.getByTestId("karaoke-songs"))
    .getAllByRole("button", { name: /^(?!Más acciones|Cancelar)/ })
    .map((one) => one.querySelector("[title]")!.textContent);
const chosen = async () => {
  const select = await pick();
  return select.selectedOptions[0].textContent;
};
const idOf = (title: string) =>
  useKaraoke.getState().songs!.find((song) => song.title === title)!.itemId;
const albumOf = async (name: string) =>
  (await api.albumsList()).find((album) => album.name === name)!.id;
const quietly = (work: Promise<unknown>) => act(() => work.then(() => {}));

describe("the album of the list", () => {
  it("is not asked for when no song is in one", async () => {
    await open({ albums: undefined });
    expect(names()).toEqual(ALL);
    expect(screen.queryByRole("combobox")).toBeNull();
    // An album of other things says nothing here.
    const { id } = await api.albumCreate("Documentales");
    const [other] = (await api.historyQuery({ ...EVERYTHING, search: "Roatán" })).items;
    await quietly(api.albumItemsChange({ itemIds: [other.id], add: [id], remove: [] }));
    act(() => useNav.getState().navigate("catalog"));
    act(() => useNav.getState().navigate("karaoke"));
    await act(async () => {});
    expect(screen.queryByRole("combobox")).toBeNull();
  });

  it("shows only its songs, in the same order", async () => {
    const { user } = await open();
    const select = await pick();
    // Those that have no song are not there.
    expect([...select.options].map((one) => one.textContent)).toEqual([
      "Todas las canciones",
      "Familia",
      "Para cantar",
    ]);
    expect(names()).toEqual(ALL);
    await user.selectOptions(select, "Para cantar");
    expect(names()).toEqual([PAPER, KITE, GONE, LIVE]);
    // It is still chosen on the way back from a song.
    await user.click(screen.getByRole("button", { name: /^Los de Abril/ }));
    await user.click(screen.getByRole("button", { name: "Volver a Karaoke" }));
    expect(await chosen()).toBe("Para cantar");
    expect(names()).toEqual([PAPER, KITE, GONE, LIVE]);
    await user.selectOptions(await pick(), "Todas las canciones");
    expect(names()).toEqual(ALL);
  });

  it("follows what is changed in the Catálogo", async () => {
    const { user } = await open();
    await user.selectOptions(await pick(), "Para cantar");
    act(() => useNav.getState().navigate("catalog"));
    const [sing, itemIds] = [await albumOf("Para cantar"), [idOf(CAT)]];
    await quietly(api.albumItemsChange({ itemIds, add: [sing], remove: [] }));
    act(() => useNav.getState().navigate("karaoke"));
    expect(names()).toEqual([PAPER, KITE, CAT, GONE, LIVE]);
  });

  it("goes back to all of them when it is deleted", async () => {
    const { user } = await open();
    await user.selectOptions(await pick(), "Para cantar");
    await quietly(api.albumDelete(await albumOf("Para cantar")));
    expect(names()).toEqual(ALL);
    expect(useKaraoke.getState().album).toBeNull();
    expect(await chosen()).toBe("Todas las canciones");
  });

  it("goes back to all of them without its last song, and does not come back with it", async () => {
    const app = await open();
    await app.user.selectOptions(await pick(), "Familia");
    expect(names()).toEqual([CAT]);
    const family = await albumOf("Familia");
    const itemIds = [idOf(CAT)];
    await quietly(api.albumItemsChange({ itemIds, add: [], remove: [family] }));
    expect(names()).toEqual(ALL);
    await quietly(api.albumItemsChange({ itemIds, add: [family], remove: [] }));
    expect(names()).toEqual(ALL);

    // Also when the song leaves Karaoke.
    await app.user.selectOptions(await pick(), "Familia");
    await choose(app, CAT, "Quitar de Karaoke");
    await app.user.click(
      within(screen.getByRole("dialog")).getByRole("button", { name: "Quitar" }),
    );
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(names()).toEqual(ALL.filter((title) => title !== CAT));
    expect(screen.getByRole("button", { name: "Agregar canción" })).toHaveFocus();
  });

  it("does not hide what is being prepared", async () => {
    const { user } = await open();
    const { items } = await api.historyQuery({ ...EVERYTHING, search: "Martes de Lluvia" });
    await user.selectOptions(await pick(), "Familia");
    const lyrics = { kind: "pasted", text: "Una línea\nOtra" } as const;
    await quietly(api.karaokePrepare({ itemId: items[0].id, lyrics }));
    const cancel = `Cancelar la preparación de ${items[0].title}`;
    expect(await screen.findByRole("button", { name: cancel })).toBeInTheDocument();
    expect(names()).toEqual([CAT]);
  });
});

describe("the next song", () => {
  const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms).then(() => {}));
  const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
  const next = () => screen.queryByRole("button", { name: /^Siguiente/ });
  const sung = (be: Harness["be"]) => calls(be, "karaoke_sing").length;
  /** How many times «Antes de cantar» opened a microphone. */
  const listens = (be: Harness["be"]) => calls(be, "karaoke_check").length;
  /** Until the count ends. */
  const OPENS = 300 + 3 * 600 + 50;

  async function toTheEnd(be: Harness["be"]) {
    const { runId } = be.snapshot().karaoke.sing!;
    await act(() => api.karaokeOrder(runId, { do: "seek", ms: 60_000 }).then(() => {}));
    await wait(2200);
  }

  /** Sings `title` to the end of the first turn, with that album. */
  async function sing(title: string, album: string | null, cast: string[] | null = ["Ana"]) {
    const { be } = await open({ clock: "real" });
    await pick();
    if (album) fireEvent.change(await pick(), { target: { value: await albumOf(album) } });
    act(() => {
      if (cast) useSinging.setState({ cast });
      else useSinging.getState().choose({ scored: false });
    });
    vi.useFakeTimers();
    act(() => useNav.getState().openSong("before", idOf(title)));
    await wait(0);
    press("Empezar");
    await wait(OPENS);
    await toTheEnd(be);
    return be;
  }

  it("the_next_song_is_only_offered", async () => {
    const be = await sing(PAPER, "Para cantar", ["Ana", "Luis"]);
    // First, the turns of this one.
    expect(screen.getByRole("group", { name: "Le toca a Luis" })).toBeInTheDocument();
    expect(next()).toBeNull();
    press("Empezar");
    await wait(OPENS);
    await toTheEnd(be);

    const results = screen.getByRole("group", { name: "Resultados" });
    const answers = within(results).getAllByRole("button");
    expect(answers.map((one) => one.textContent)).toEqual([
      `Siguiente: ${KITE}`,
      "Otra vez",
      "Otra canción",
    ]);
    expect(next()).toHaveFocus();
    const [opened, listened] = [sung(be), listens(be)];
    await wait(60_000);
    expect(screen.getByRole("group", { name: "Resultados" })).toBeInTheDocument();
    expect([sung(be), listens(be)]).toEqual([opened, listened]);

    fireEvent.click(next()!);
    await wait(60_000);
    expect(screen.getByRole("heading", { name: "Antes de cantar" })).toHaveFocus();
    expect(screen.getByRole("region", { name: KITE })).toBeInTheDocument();
    expect(screen.queryByTestId("sing")).toBeNull();
    // The microphone shows its level there, as always, and nothing is sung.
    expect([sung(be), listens(be)]).toEqual([opened, listened + 1]);
    // The same people go on.
    expect(useSinging.getState().cast).toEqual(["Ana", "Luis"]);
  });

  it("after_the_last_there_is_no_next", async () => {
    await sing(LIVE, "Para cantar");
    expect(screen.getByRole("group", { name: "Resultados" })).toBeInTheDocument();
    expect(next()).toBeNull();
    expect(screen.getByRole("button", { name: "Otra vez" })).toHaveFocus();
  });

  it("is not offered without an album, nor after a song of another one", async () => {
    await sing(PAPER, null);
    expect(next()).toBeNull();
    const family = await albumOf("Familia");
    act(() => useKaraoke.getState().setAlbum(family));
    expect(next()).toBeNull();
    expect(screen.getByRole("button", { name: "Otra vez" })).toBeInTheDocument();
  });

  it("is offered without a microphone too", async () => {
    await sing(PAPER, "Para cantar", null);
    const over = screen.getByRole("group", { name: "Se acabó la canción" });
    const answers = within(over).getAllByRole("button");
    expect(answers.map((one) => one.textContent)).toEqual([
      `Siguiente: ${KITE}`,
      "Otra canción",
      "Otra vez",
    ]);
    expect(next()).toHaveFocus();
  });

  it("leaves out those that are being prepared again", async () => {
    const { be } = await open();
    const album = await albumOf("Para cantar");
    act(() => useKaraoke.getState().setAlbum(album));
    const after = (title: string) => nextAfter(idOf(title))(useKaraoke.getState())?.title;
    expect(after(PAPER)).toBe(KITE);
    // Its original file is gone, and it can be sung all the same.
    expect(after(KITE)).toBe(GONE);
    expect(after(GONE)).toBe(LIVE);
    expect(after(LIVE)).toBeUndefined();
    expect(after(CAT)).toBeUndefined();
    const lyrics = { kind: "pasted", text: "Una línea\nOtra" } as const;
    await quietly(api.karaokePrepare({ itemId: idOf(LIVE), lyrics }));
    expect(after(GONE)).toBeUndefined();
    await quietly(api.karaokeCancel(be.snapshot().karaoke.preps[0].runId));
    expect(after(GONE)).toBe(LIVE);
  });
});
