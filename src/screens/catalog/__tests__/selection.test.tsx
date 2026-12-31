// Several files of the Catálogo at once: what is selected, what becomes of it and where the focus is
// left.
import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls, choose, more, renderApp } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import type { MockBackendOptions } from "../../../ipc/mock";
import { useHistory } from "../../../store/history";
import { useNav } from "../../../store/nav";
import { useSelection } from "../../../store/selection";
import { useToasts } from "../../../ui";

const BREAD = "Cómo hacer pan de masa madre en casa";
const BALEADAS = "Receta: baleadas hondureñas auténticas";
const VOLCANOES = "Volcanes de Centroamérica desde el aire";
const LOFI = "Rainy Lo-Fi Beats to Study To";

async function catalog(opts: MockBackendOptions = {}) {
  const app = await renderApp({ albums: "some", ...opts });
  act(() => useNav.getState().navigate("catalog"));
  await screen.findByTestId("catalog-ledger");
  await waitFor(() => expect(newAlbum()).toBeVisible());
  return app;
}
type App = Awaited<ReturnType<typeof catalog>>;

const newAlbum = () => screen.getByRole("button", { name: "Nuevo álbum" });
const select = () => screen.getByRole("button", { name: "Seleccionar" });
const box = (title: string) => screen.getByRole("checkbox", { name: `Seleccionar ${title}` });
const boxes = () => screen.queryAllByRole("checkbox", { name: /^Seleccionar / });
const rows = () => screen.queryAllByTestId(/^catalog-row-/);
const bar = () => within(screen.getByRole("group", { name: "Selección" }));
const inBar = (name: string) => bar().getByRole("button", { name });
const count = () => bar().getByRole("status").textContent;
const isOver = () => {
  expect(screen.queryByRole("group", { name: "Selección" })).toBeNull();
  expect(boxes()).toEqual([]);
  expect(select()).toHaveAttribute("aria-pressed", "false");
};
const heading = (name: string) => screen.getByRole("heading", { level: 1, name });
const told = () => useToasts.getState().toasts.map(({ title }) => title);
const changes = (app: App) => calls(app.be, "album_items_change").map((c) => c.args);
const albums = (app: App) => app.be.snapshot().albums.map(({ name, count: n }) => [name, n]);
const ids = (app: App, ...titles: string[]) =>
  titles.map((title) => app.be.snapshot().history.find((h) => h.title === title)!.id);

async function open(app: App, name: string) {
  const strip = within(screen.getByRole("group", { name: "Álbumes" }));
  await app.user.click(strip.getByRole("button", { name: new RegExp(`^${name}`) }));
  await screen.findByRole("heading", { level: 1, name });
}
async function pick(app: App, ...titles: string[]) {
  if (select().getAttribute("aria-pressed") === "false") await app.user.click(select());
  for (const title of titles) await app.user.click(box(title));
}
async function dialog(app: App) {
  await app.user.click(inBar("Agregar a un álbum"));
  const asked = within(await screen.findByRole("dialog", { name: "Agregar a un álbum" }));
  const one = (name: string) => asked.getByRole<HTMLInputElement>("checkbox", { name });
  const state = (name: string) =>
    one(name).indeterminate ? "some" : one(name).checked ? "all" : "none";
  const save = () => app.user.click(asked.getByRole("button", { name: "Guardar" }));
  return { ...asked, one, state, save };
}

afterEach(() => void vi.restoreAllMocks());

describe("selecting files", () => {
  it("puts a box in each row, and a bar that says how many", async () => {
    const app = await catalog();
    isOver();
    await app.user.click(select());
    expect(select()).toHaveAttribute("aria-pressed", "true");
    expect(boxes()).toHaveLength(20);
    expect(count()).toBe("0 seleccionados");
    expect(inBar("Agregar a un álbum")).toBeDisabled();
    await pick(app, BREAD);
    expect(count()).toBe("1 seleccionado");
    box(LOFI).focus();
    await app.user.keyboard(" ");
    expect(box(LOFI)).toBeChecked();
    expect(count()).toBe("2 seleccionados");
    expect(inBar("Agregar a un álbum")).toBeEnabled();
    // It is only of the open album.
    expect(bar().queryByRole("button", { name: "Quitar de este álbum" })).toBeNull();
    await pick(app, BREAD);
    expect(count()).toBe("1 seleccionado");
  });

  it("goes on over the pages, the search, the type, the albums and the sections", async () => {
    const app = await catalog();
    await pick(app, BREAD, LOFI);
    await app.user.click(screen.getByRole("button", { name: "Página siguiente" }));
    await waitFor(() => expect(screen.queryByText(BREAD)).toBeNull());
    await app.user.click(boxes()[0]);
    expect(count()).toBe("3 seleccionados");
    await app.user.type(screen.getByRole("searchbox"), "volcanes");
    await waitFor(() => expect(rows()).toHaveLength(1));
    await pick(app, VOLCANOES);
    await app.user.click(screen.getByRole("radio", { name: "Audio" }));
    await screen.findByText("Sin resultados");
    expect(count()).toBe("4 seleccionados");
    await app.user.click(screen.getByRole("radio", { name: "Todo" }));
    await app.user.clear(screen.getByRole("searchbox"));
    await open(app, "Curso de cocina");
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(box(BREAD)).toBeChecked();
    expect(box(BALEADAS)).not.toBeChecked();
    act(() => useNav.getState().navigate("settings"));
    act(() => useNav.getState().navigate("catalog"));
    await app.user.click(screen.getByRole("button", { name: "Todo el catálogo" }));
    await waitFor(() => expect(rows()).toHaveLength(20));
    expect(count()).toBe("4 seleccionados");
    for (const title of [BREAD, LOFI, VOLCANOES]) expect(box(title)).toBeChecked();
  });

  it("is left with Escape, with «Cancelar» and with its button, and the focus stays near", async () => {
    const app = await catalog();
    await pick(app, BREAD);
    await app.user.keyboard("{Escape}");
    isOver();
    expect(select()).toHaveFocus();
    await pick(app, LOFI);
    expect(count()).toBe("1 seleccionado");
    await app.user.click(inBar("Cancelar"));
    isOver();
    expect(select()).toHaveFocus();
    await app.user.click(select());
    await app.user.click(select());
    isOver();
    // The focus does not move if it had a place.
    await app.user.click(select());
    more(BREAD).focus();
    await app.user.keyboard("{Escape}");
    isOver();
    expect(more(BREAD)).toHaveFocus();
  });

  it("Escape closes first what is over it", async () => {
    const app = await catalog();
    await pick(app, BREAD);
    await app.user.click(more(BREAD));
    await app.user.keyboard("{Escape}");
    expect(count()).toBe("1 seleccionado");
    await dialog(app);
    await app.user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(count()).toBe("1 seleccionado");
    expect(inBar("Agregar a un álbum")).toHaveFocus();
    // Pressing on its text takes the focus out of it, and it is still over the list.
    await dialog(app);
    act(() => (document.activeElement as HTMLElement).blur());
    await app.user.keyboard("{Escape}");
    expect(count()).toBe("1 seleccionado");
    await app.user.click(
      within(screen.getByRole("dialog")).getByRole("button", { name: "Cancelar" }),
    );
    // The browser clears the search with it.
    await app.user.type(screen.getByRole("searchbox"), "pan{Escape}");
    expect(count()).toBe("1 seleccionado");
    await app.user.clear(screen.getByRole("searchbox"));
    await app.user.keyboard("{Escape}");
    isOver();
  });

  it("has room for 500", async () => {
    const app = await catalog();
    await pick(app, BREAD);
    const [id] = ids(app, BREAD);
    const many = Array.from({ length: 498 }, (_, n): [number, number[]] => [10_000 + n, []]);
    act(() => useSelection.setState({ items: new Map([[id, []], ...many]) }));
    expect(count()).toBe("499 seleccionados");
    expect(box(LOFI)).toBeEnabled();
    await pick(app, LOFI);
    expect(count()).toBe("500 seleccionados. No caben más.");
    expect(boxes().filter((one) => !(one as HTMLInputElement).disabled)).toEqual([
      box(BREAD),
      box(LOFI),
    ]);
    act(() => useSelection.getState().put({ id: 1, albums: [] }, true));
    expect(useSelection.getState().items?.size).toBe(500);
    // One that leaves makes room.
    await pick(app, BREAD);
    expect(count()).toBe("499 seleccionados");
    expect(box(VOLCANOES)).toBeEnabled();
  });

  it("is off where there is nothing to select", async () => {
    const app = await catalog();
    await open(app, "Familia");
    await screen.findByText("Este álbum está vacío");
    expect(select()).toBeDisabled();
  });
});

describe("the albums of what is selected", () => {
  it("say if all of it is there, or some, and only what is touched changes", async () => {
    const app = await catalog();
    await pick(app, BREAD, BALEADAS, VOLCANOES);
    const asked = await dialog(app);
    expect(asked.getByText("3 archivos")).toBeVisible();
    expect(asked.getByText("Los archivos no se mueven de su carpeta.")).toBeVisible();
    const names = ["Curso de cocina", "Documentales", "Familia", "Para cantar"];
    expect(names.map(asked.state)).toEqual(["some", "some", "none", "none"]);
    await app.user.click(asked.one("Familia"));
    await app.user.click(asked.one("Documentales"));
    expect(names.map(asked.state)).toEqual(["some", "all", "all", "none"]);
    await asked.save();
    await waitFor(isOver);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(select()).toHaveFocus();
    const itemIds = ids(app, BREAD, BALEADAS, VOLCANOES);
    // «Curso de cocina» is not said: each one is there, or not, as it was.
    expect(changes(app)).toEqual([{ change: { itemIds, add: [2, 4], remove: [] } }]);
    expect(albums(app)).toEqual([
      ["Curso de cocina", 2],
      ["Documentales", 7],
      ["Familia", 3],
      ["Para cantar", 6],
    ]);
    expect(told()).toEqual(["Álbumes de 3 archivos guardados"]);
  });

  it("can be left as they were with a third press, and then nothing is saved", async () => {
    const app = await catalog();
    await pick(app, BREAD, VOLCANOES);
    const asked = await dialog(app);
    const states: string[] = [];
    for (let n = 0; n < 4; n++) {
      states.push(asked.state("Documentales"));
      await app.user.click(asked.one("Documentales"));
    }
    expect(states).toEqual(["some", "all", "none", "some"]);
    await app.user.click(asked.one("Documentales"));
    await app.user.click(asked.one("Documentales"));
    expect(asked.state("Documentales")).toBe("some");
    await asked.save();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(changes(app)).toEqual([]);
    expect(count()).toBe("2 seleccionados");
    expect(told()).toEqual([]);
  });

  it("can be taken away from all of it at once", async () => {
    const app = await catalog();
    await pick(app, BREAD, VOLCANOES);
    const asked = await dialog(app);
    await app.user.click(asked.one("Documentales"));
    await app.user.click(asked.one("Documentales"));
    await asked.save();
    await waitFor(isOver);
    const itemIds = ids(app, BREAD, VOLCANOES);
    expect(changes(app)).toEqual([{ change: { itemIds, add: [], remove: [2] } }]);
  });

  it("can be a new one, for all of it", async () => {
    const app = await catalog({ albums: "none" });
    await pick(app, BREAD, LOFI);
    const asked = await dialog(app);
    await app.user.type(asked.getByRole("textbox", { name: "Nuevo álbum" }), "Mezcla");
    await asked.save();
    await waitFor(isOver);
    expect(albums(app)).toEqual([["Mezcla", 2]]);
  });

  it("keep the selection when one was deleted meanwhile", async () => {
    const app = await catalog();
    await pick(app, BREAD, LOFI);
    const asked = await dialog(app);
    await app.user.click(asked.one("Familia"));
    await api.albumDelete(4);
    await asked.save();
    expect(await asked.findByText("Ese álbum ya no existe")).toBeVisible();
    await waitFor(() => expect(asked.queryByRole("checkbox", { name: "Familia" })).toBeNull());
    await app.user.click(asked.getByRole("button", { name: "Cancelar" }));
    expect(count()).toBe("2 seleccionados");
  });
});

describe("taking what is selected out of the open album", () => {
  const OUT = "Quitar de este álbum";

  it("is for what is in it, and it is over when it is done", async () => {
    const app = await catalog();
    await pick(app, LOFI);
    await open(app, "Documentales");
    await waitFor(() => expect(rows()).toHaveLength(5));
    // «Rainy Lo-Fi…» is not in it.
    expect(inBar(OUT)).toBeDisabled();
    await pick(app, VOLCANOES);
    expect(count()).toBe("2 seleccionados");
    await app.user.click(inBar(OUT));
    await waitFor(isOver);
    expect(select()).toHaveFocus();
    expect(rows()).toHaveLength(4);
    const itemIds = ids(app, VOLCANOES);
    expect(changes(app)).toEqual([{ change: { itemIds, add: [], remove: [2] } }]);
    expect(told()).toEqual(["1 archivo quitado de «Documentales»"]);
  });

  it("leaves the focus in the title when the album is empty", async () => {
    const app = await catalog();
    await open(app, "Curso de cocina");
    await waitFor(() => expect(rows()).toHaveLength(2));
    await pick(app, BREAD, BALEADAS);
    await app.user.click(inBar(OUT));
    expect(await screen.findByText("Este álbum está vacío")).toBeVisible();
    await waitFor(isOver);
    expect(select()).toBeDisabled();
    expect(heading("Curso de cocina")).toHaveFocus();
  });

  it("one by one, they are still selected", async () => {
    const app = await catalog();
    await open(app, "Curso de cocina");
    await waitFor(() => expect(rows()).toHaveLength(2));
    await pick(app, BREAD, BALEADAS);
    await choose(app, BREAD, OUT);
    await waitFor(() => expect(rows()).toHaveLength(1));
    expect(inBar(OUT)).toBeEnabled();
    await choose(app, BALEADAS, OUT);
    expect(await screen.findByText("Este álbum está vacío")).toBeVisible();
    await waitFor(() => expect(inBar(OUT)).toBeDisabled());
    // They are in the catalog, and another album can be for them.
    expect(count()).toBe("2 seleccionados");
    const asked = await dialog(app);
    expect(asked.state("Curso de cocina")).toBe("none");
  });

  it("says why when it can't, and what was selected stays", async () => {
    const app = await catalog();
    await open(app, "Documentales");
    await pick(app, VOLCANOES);
    vi.spyOn(api, "albumItemsChange").mockRejectedValueOnce({ code: "disk_full", detail: "" });
    await app.user.click(inBar(OUT));
    await waitFor(() => expect(told()).toEqual(["No queda espacio en el disco"]));
    expect(count()).toBe("1 seleccionado");
    expect(inBar(OUT)).toBeEnabled();
  });
});

describe("what is selected and goes away", () => {
  it("is not selected any more when it is deleted or cleaned", async () => {
    const app = await catalog();
    const gone = app.be.snapshot().history.find((h) => !h.exists)!.title;
    await pick(app, BREAD, LOFI, gone);
    await choose(app, BREAD, "Borrar del catálogo");
    await waitFor(() => expect(count()).toBe("2 seleccionados"));
    await app.user.click(screen.getByRole("button", { name: /^Limpiar faltantes/ }));
    const asked = within(await screen.findByRole("dialog"));
    await app.user.click(asked.getByRole("button", { name: "Limpiar" }));
    await waitFor(() => expect(count()).toBe("1 seleccionado"));
    expect(box(LOFI)).toBeChecked();
  });

  it("is over with the last entry of the catalog", async () => {
    const app = await catalog();
    await pick(app, BREAD);
    await app.user.click(screen.getByRole("button", { name: "Vaciar catálogo" }));
    const asked = within(await screen.findByRole("dialog"));
    await app.user.click(asked.getByRole("button", { name: "Vaciar catálogo" }));
    await screen.findByText("El catálogo está vacío");
    await waitFor(isOver);
    expect(useSelection.getState().items).toBeNull();
    await waitFor(() => expect(heading("Catálogo")).toHaveFocus());
  });

  it("leaves the selection when another download takes its place", async () => {
    const app = await catalog({ albums: "none" });
    const download = async () => {
      await api.enqueue({
        url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        presetId: "best",
        playlistItems: null,
        outputDir: null,
        videoPassword: null,
        twofactor: null,
        title: "Una",
        thumbnail: null,
        clip: null,
        album: null,
      });
      await app.tick(120_000);
    };
    // From the second one on they have the same name.
    await download();
    await download();
    const [old] = app.be.snapshot().history;
    await waitFor(() => expect(rows()[0]).toHaveAttribute("data-testid", `catalog-row-${old.id}`));
    await pick(app, LOFI);
    await app.user.click(boxes()[0]);
    expect(count()).toBe("2 seleccionados");
    expect(boxes()[0]).toHaveFocus();
    await download();
    await waitFor(() => expect(count()).toBe("1 seleccionado"));
    const [now] = app.be.snapshot().history;
    expect(now.filepath).toBe(old.filepath);
    expect(rows()[0]).toHaveAttribute("data-testid", `catalog-row-${now.id}`);
    expect(boxes()[0]).not.toBeChecked();
    // Its row went with the focus.
    expect(document.activeElement).not.toBe(document.body);
  });

  it("is asked for only when something could change it", async () => {
    const app = await catalog();
    const asked = () => calls(app.be, "albums_of").length;
    await app.user.click(select());
    await choose(app, VOLCANOES, "Borrar del catálogo");
    await waitFor(() => expect(screen.queryByText(VOLCANOES)).toBeNull());
    expect(asked()).toBe(0);
    await pick(app, BREAD);
    await app.user.type(screen.getByRole("searchbox"), "pan");
    await waitFor(() => expect(rows()).toHaveLength(1));
    await open(app, "Curso de cocina");
    expect(asked()).toBe(0);
    await choose(app, BREAD, "Quitar de este álbum");
    await waitFor(() => expect(asked()).toBe(1));
    expect(calls(app.be, "albums_of")[0].args).toEqual({ itemIds: ids(app, BREAD) });
  });

  it("does not take with it what is selected while it asks", async () => {
    const app = await catalog();
    const [bread, lofi, volcanoes] = ids(app, BREAD, LOFI, VOLCANOES);
    await pick(app, BREAD, LOFI);
    let answer = (_: { id: number; albums: number[] }[]) => {};
    const slow = new Promise<{ id: number; albums: number[] }[]>((ok) => (answer = ok));
    vi.spyOn(api, "albumsOf").mockReturnValueOnce(slow);
    const check = useSelection.getState().check();
    await pick(app, VOLCANOES);
    await act(async () => {
      answer([{ id: lofi, albums: [4] }]);
      await check;
    });
    const items = useSelection.getState().items!;
    expect([...items.keys()]).toEqual([lofi, volcanoes]);
    expect(items.get(lofi)).toEqual([4]);
    expect(items.has(bread)).toBe(false);
    // Neither does it begin again what is over.
    vi.spyOn(api, "albumsOf").mockResolvedValueOnce([]);
    const late = useSelection.getState().check();
    act(() => useSelection.getState().end());
    await late;
    expect(useSelection.getState().items).toBeNull();
    expect(useHistory.getState().status).toBe("ready");
  });
});
