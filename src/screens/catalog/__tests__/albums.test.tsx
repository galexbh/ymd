// The albums of the Catálogo: the line, the open one, what goes in each and where the focus is left.
import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls, choose, more, openMore, renderApp } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import type { MockBackendOptions } from "../../../ipc/mock";
import { useNav } from "../../../store/nav";
import { useHistory } from "../../../store/history";
import { useToasts } from "../../../ui";

const BREAD = "Cómo hacer pan de masa madre en casa";
const VOLCANOES = "Volcanes de Centroamérica desde el aire";

async function catalog(opts: MockBackendOptions = {}) {
  const app = await renderApp({ albums: "some", ...opts });
  act(() => useNav.getState().navigate("catalog"));
  await screen.findByTestId("catalog-ledger");
  if (opts.albums !== "none") await screen.findByTestId("album-strip");
  return app;
}
type App = Awaited<ReturnType<typeof catalog>>;

const group = () => screen.getByRole("group", { name: "Álbumes" });
const tile = (name: string | RegExp) => within(group()).getByRole("button", { name });
const tiles = () =>
  within(group())
    .getAllByRole("button")
    // Without the cover, that nobody hears.
    .map((button) => button.lastElementChild!.textContent);
const rows = () => screen.queryAllByTestId(/^catalog-row-/);
const heading = (name: string) => screen.getByRole("heading", { level: 1, name });
const newAlbum = () => screen.getByRole("button", { name: "Nuevo álbum" });
const dialog = async (name: string) => within(await screen.findByRole("dialog", { name }));
const closed = () => waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
const albums = (app: App) => app.be.snapshot().albums.map(({ name, count }) => [name, count]);

async function open(app: App, name: string) {
  await app.user.click(tile(new RegExp(`^${name}`)));
  await screen.findByRole("heading", { level: 1, name });
}

/** Gives the page a width: jsdom has no layout. A tile takes 100, and the buttons at the end 50. */
function layout(width: number) {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(width);
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (
    this: HTMLElement,
  ) {
    return this.tagName === "SPAN" ? 100 : 50;
  });
}

afterEach(() => void vi.restoreAllMocks());

describe("the albums of the catalog", () => {
  it("are in one line in alphabetical order, with how many files each one has", async () => {
    await catalog();
    expect(tiles()).toEqual([
      "Curso de cocina 2 archivos",
      "Documentales 5 archivos",
      "Familia 0 archivos",
      "Para cantar 6 archivos",
    ]);
    expect(screen.queryByRole("button", { name: "Ver todos los álbumes" })).toBeNull();
  });

  it("without any there is no line: «Nuevo álbum» is next to the search", async () => {
    const app = await catalog({ albums: "none" });
    expect(screen.queryByTestId("album-strip")).toBeNull();
    await app.user.click(newAlbum());
    const asked = await dialog("Nuevo álbum");
    await app.user.type(asked.getByRole("textbox", { name: "Nombre" }), "  Familia {Enter}");
    await closed();
    expect(tiles()).toEqual(["Familia 0 archivos"]);
    expect(screen.getByText("Álbum creado: Familia")).toBeInTheDocument();
    // It is in another place now, and the focus went with it.
    expect(newAlbum()).toHaveFocus();
  });

  it("an open one shows only what it has, and the search and the type go on", async () => {
    const app = await catalog();
    await open(app, "Documentales");
    expect(tile(/^Documentales/)).toHaveAttribute("aria-pressed", "true");
    expect(tile(/^Familia/)).toHaveAttribute("aria-pressed", "false");
    expect(screen.getByText("5 archivos. Siguen en su carpeta.")).toBeInTheDocument();
    await waitFor(() => expect(rows()).toHaveLength(5));
    await app.user.type(screen.getByRole("searchbox"), "volcanes");
    await waitFor(() => expect(rows()).toHaveLength(1));
    await app.user.click(screen.getByRole("radio", { name: "Audio" }));
    expect(await screen.findByText("Sin resultados")).toBeInTheDocument();
    const { query } = calls(app.be, "history_query").pop()!.args as { query: object };
    expect(query).toMatchObject({ search: "volcanes", kind: "audio", album: 2 });
  });

  it("is left by pressing it again or by the arrow, and the focus has a place", async () => {
    const app = await catalog();
    await open(app, "Documentales");
    expect(tile(/^Documentales/)).toHaveFocus();
    await app.user.click(tile(/^Documentales/));
    expect(heading("Catálogo")).toBeInTheDocument();
    expect(tile(/^Documentales/)).toHaveFocus();
    await open(app, "Para cantar");
    await app.user.click(screen.getByRole("button", { name: "Todo el catálogo" }));
    expect(heading("Catálogo")).toHaveFocus();
    await waitFor(() => expect(rows()).toHaveLength(20));
  });

  it("has nothing that empties the catalog while one is open", async () => {
    const app = await catalog();
    const ofAll = [/^Limpiar faltantes/, "Vaciar catálogo", "Agregar archivos"];
    ofAll.forEach((name) => screen.getByRole("button", { name }));
    await open(app, "Documentales");
    for (const name of ofAll) expect(screen.queryByRole("button", { name })).toBeNull();
  });

  it("says what to do with one that is empty", async () => {
    const app = await catalog();
    await open(app, "Familia");
    const empty = await screen.findByText("Este álbum está vacío");
    expect(empty).toBeInTheDocument();
    expect(screen.queryByText("El catálogo está vacío")).toBeNull();
    const back = screen.getAllByRole("button", { name: "Todo el catálogo" });
    await app.user.click(back[1]);
    expect(heading("Catálogo")).toHaveFocus();
  });

  it("is not asked for in each letter, and it is when something is deleted", async () => {
    const app = await catalog();
    const asked = () => calls(app.be, "albums_list").length;
    expect(asked()).toBe(1);
    await app.user.type(screen.getByRole("searchbox"), "pan");
    await waitFor(() => expect(rows()).toHaveLength(1));
    await open(app, "Curso de cocina");
    expect(asked()).toBe(1);
    await choose(app, BREAD, "Borrar del catálogo");
    await waitFor(() => expect(tiles()[0]).toBe("Curso de cocina 1 archivo"));
    expect(asked()).toBe(2);
  });

  // They do not go into it yet, so it can't look as if they did.
  it("is left for the files that are dropped on the window", async () => {
    const app = await catalog();
    await open(app, "Documentales");
    await act(async () => app.be.dropFiles([{ name: "Ensayo.mp3" }]));
    expect(await screen.findByRole("heading", { level: 1, name: "Catálogo" })).toBeVisible();
    await waitFor(() => expect(rows()[0]).toHaveTextContent("Ensayo"));
    expect(albums(app)).toContainEqual(["Documentales", 5]);
  });

  it("stays open when nothing of what is dropped can be added", async () => {
    const app = await catalog();
    await open(app, "Documentales");
    await act(async () => app.be.dropFiles([{ name: "foto.jpg", refused: "not_media" }]));
    expect(await screen.findByText("foto.jpg no es un audio ni un video.")).toBeVisible();
    expect(heading("Documentales")).toBeVisible();
    expect(rows()).toHaveLength(5);
  });

  it("goes back to the catalog when the open one is gone", async () => {
    await catalog();
    act(() => useHistory.getState().setAlbum(99));
    await waitFor(() => expect(useHistory.getState().album).toBeNull());
    await waitFor(() => expect(rows()).toHaveLength(20));
  });
});

describe("the line of albums when they do not fit", () => {
  const all = () => screen.getByRole("button", { name: "Ver todos los álbumes" });
  const covers = () => [...document.querySelectorAll('[data-testid="album-strip"] img')];

  it("shows the first ones, and always the open one", async () => {
    layout(450);
    const app = await catalog({ albums: "many" });
    expect(tiles().map((text) => text?.replace(/ \d+ archivos$/, ""))).toEqual([
      "Árboles y jardín",
      "Boda de Ana y Luis",
      "Charlas",
    ]);
    await app.user.click(all());
    await app.user.type(screen.getByRole("combobox", { name: "Buscar un álbum" }), "cantar{Enter}");
    // The list closes, and what was chosen is in the line with the focus.
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(heading("Para cantar")).toBeInTheDocument();
    expect(tiles()).toHaveLength(3);
    expect(tile(/^Para cantar/)).toHaveFocus();
    // Out of the line again: the focus goes to where it is.
    await app.user.click(tile(/^Para cantar/));
    expect(tile(/^Charlas/)).toBeInTheDocument();
    expect(all()).toHaveFocus();
  });

  it("only_the_albums_on_show_ask_for_a_cover", async () => {
    layout(250);
    const app = await catalog();
    // «Curso de cocina», and nobody else.
    expect(tiles()).toHaveLength(1);
    expect(covers()).toHaveLength(1);
    await app.user.click(all());
    expect(screen.getAllByRole("option")).toHaveLength(4);
    // «Familia» has none.
    expect(covers()).toHaveLength(4);
    await app.user.keyboard("{Escape}");
    expect(covers()).toHaveLength(1);
    expect(all()).toHaveFocus();
  });

  it("the arrows go over the list, and it closes when the focus leaves", async () => {
    layout(250);
    const app = await catalog();
    await app.user.click(all());
    const search = screen.getByRole("combobox", { name: "Buscar un álbum" });
    expect(search).toHaveFocus();
    await app.user.keyboard("{ArrowUp}");
    const options = screen.getAllByRole("option");
    expect(search).toHaveAttribute("aria-activedescendant", options[3].id);
    await app.user.keyboard("{ArrowDown}");
    expect(search).toHaveAttribute("aria-activedescendant", options[0].id);
    await app.user.type(search, "zzz");
    expect(screen.getByText("Ningún álbum coincide.")).toBeInTheDocument();
    await app.user.keyboard("{Enter}");
    expect(useHistory.getState().album).toBeNull();
    await app.user.tab();
    expect(screen.queryByRole("combobox")).toBeNull();
    expect(newAlbum()).toHaveFocus();
  });
});

describe("the name of an album", () => {
  it("changes, and a repeated one is said next to the field", async () => {
    const app = await catalog();
    await open(app, "Familia");
    const rename = screen.getByRole("button", { name: "Cambiar nombre" });
    await app.user.click(rename);
    const asked = await dialog("Cambiar nombre");
    const field = asked.getByRole("textbox", { name: "Nombre" });
    expect(field).toHaveValue("Familia");
    expect(field).toHaveAttribute("maxlength", "60");
    // What is there is selected.
    await app.user.keyboard("documentales{Enter}");
    await waitFor(() => expect(field).toBeInvalid());
    expect(field).toHaveAccessibleDescription("Ya hay un álbum con ese nombre");
    await app.user.type(field, " viejos");
    expect(field).toBeValid();
    await app.user.click(asked.getByRole("button", { name: "Guardar" }));
    await closed();
    expect(heading("documentales viejos")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cambiar nombre" })).toHaveFocus();
    expect(useToasts.getState().toasts).toEqual([]);
  });

  it("has something to read", async () => {
    const app = await catalog();
    await app.user.click(newAlbum());
    const asked = await dialog("Nuevo álbum");
    await app.user.click(asked.getByRole("button", { name: "Crear" }));
    const field = asked.getByRole("textbox", { name: "Nombre" });
    await waitFor(() => expect(field).toHaveAccessibleDescription("Escribe un nombre"));
    await app.user.click(asked.getByRole("button", { name: "Cancelar" }));
    await closed();
    expect(newAlbum()).toHaveFocus();
  });
});

describe("deleting an album", () => {
  it("asks first, and keeps its files", async () => {
    const app = await catalog();
    const total = app.be.snapshot().history.length;
    await open(app, "Documentales");
    await app.user.click(screen.getByRole("button", { name: "Borrar álbum" }));
    let asked = await dialog("¿Borrar «Documentales»?");
    expect(
      asked.getByText("Sus archivos se quedan en el catálogo y en tus carpetas."),
    ).toBeInTheDocument();
    await app.user.click(asked.getByRole("button", { name: "Cancelar" }));
    await closed();
    expect(albums(app)).toHaveLength(4);
    await app.user.click(screen.getByRole("button", { name: "Borrar álbum" }));
    asked = await dialog("¿Borrar «Documentales»?");
    await app.user.click(asked.getByRole("button", { name: "Borrar álbum" }));
    await closed();
    expect(heading("Catálogo")).toHaveFocus();
    await waitFor(() => expect(tiles()).toHaveLength(3));
    expect(app.be.snapshot().history).toHaveLength(total);
  });
});

describe("the albums of an entry", () => {
  it("are ticked in its dialog, and only what changes is saved", async () => {
    const app = await catalog();
    await choose(app, BREAD, "Agregar a un álbum");
    const asked = await dialog("Agregar a un álbum");
    expect(asked.getByText(BREAD)).toBeInTheDocument();
    expect(asked.getByText("El archivo no se mueve de su carpeta.")).toBeInTheDocument();
    const boxes = asked.getAllByRole("checkbox");
    expect(boxes.map((box) => (box as HTMLInputElement).checked)).toEqual([
      true,
      false,
      false,
      false,
    ]);
    expect(boxes[0]).toHaveFocus();
    await app.user.click(asked.getByRole("checkbox", { name: "Curso de cocina" }));
    await app.user.click(asked.getByRole("checkbox", { name: "Familia" }));
    await app.user.click(asked.getByRole("button", { name: "Guardar" }));
    await closed();
    expect(more(BREAD)).toHaveFocus();
    const { id } = app.be.snapshot().history.find((h) => h.title === BREAD)!;
    expect(calls(app.be, "album_items_change").map((c) => c.args)).toEqual([
      { change: { itemIds: [id], add: [4], remove: [3] } },
    ]);
    await waitFor(() => expect(tiles()[2]).toBe("Familia 1 archivo"));
    // The next time it is as it was left.
    await choose(app, BREAD, "Agregar a un álbum");
    const again = await dialog("Agregar a un álbum");
    expect(again.getByRole("checkbox", { name: "Familia" })).toBeChecked();
    await app.user.click(again.getByRole("button", { name: "Guardar" }));
    await closed();
    expect(calls(app.be, "album_items_change")).toHaveLength(1);
  });

  it("can be a new one, made right there", async () => {
    const app = await catalog({ albums: "none" });
    await choose(app, BREAD, "Agregar a un álbum");
    const asked = await dialog("Agregar a un álbum");
    const field = asked.getByRole("textbox", { name: "Nuevo álbum" });
    expect(field).toHaveFocus();
    await app.user.type(field, "Cocina{Enter}");
    expect(await asked.findByRole("checkbox", { name: "Cocina" })).toBeChecked();
    expect(field).toHaveValue("");
    await app.user.type(field, "cocina");
    await app.user.click(asked.getByRole("button", { name: "Crear" }));
    await waitFor(() =>
      expect(field).toHaveAccessibleDescription("Ya hay un álbum con ese nombre"),
    );
    // A name that is left there counts.
    await app.user.type(field, " fácil");
    await app.user.click(asked.getByRole("button", { name: "Guardar" }));
    await closed();
    expect(albums(app)).toEqual([
      ["Cocina", 1],
      ["cocina fácil", 1],
    ]);
  });

  it("says that one was deleted, without saving the rest", async () => {
    const app = await catalog();
    await choose(app, BREAD, "Agregar a un álbum");
    const asked = await dialog("Agregar a un álbum");
    await app.user.click(asked.getByRole("checkbox", { name: "Familia" }));
    vi.spyOn(api, "albumItemsChange").mockRejectedValueOnce({ code: "album_gone", detail: "" });
    await app.user.click(asked.getByRole("button", { name: "Guardar" }));
    expect(await asked.findByText("Ese álbum ya no existe")).toBeInTheDocument();
    expect(albums(app)).toContainEqual(["Curso de cocina", 2]);
  });

  it("takes it out of the open one, and the focus goes to the next row", async () => {
    const app = await catalog();
    const names = async () => {
      const menu = await openMore(app, VOLCANOES);
      const items = within(menu).getAllByRole("menuitem");
      const found = items.map((item) => item.textContent);
      await app.user.keyboard("{Escape}");
      return found;
    };
    expect(await names()).not.toContain("Quitar de este álbum");
    await open(app, "Curso de cocina");
    await waitFor(() => expect(rows()).toHaveLength(2));
    const [first, second] = [BREAD, "Receta: baleadas hondureñas auténticas"];
    await choose(app, first, "Quitar de este álbum");
    await waitFor(() => expect(rows()).toHaveLength(1));
    expect(more(second)).toHaveFocus();
    await choose(app, second, "Quitar de este álbum");
    expect(await screen.findByText("Este álbum está vacío")).toBeInTheDocument();
    expect(heading("Curso de cocina")).toHaveFocus();
    expect(albums(app)).toContainEqual(["Curso de cocina", 0]);
  });

  it("leaves the open one from its dialog too", async () => {
    const app = await catalog();
    await open(app, "Curso de cocina");
    await waitFor(() => expect(rows()).toHaveLength(2));
    await choose(app, BREAD, "Agregar a un álbum");
    const asked = await dialog("Agregar a un álbum");
    await app.user.click(asked.getByRole("checkbox", { name: "Curso de cocina" }));
    await app.user.click(asked.getByRole("button", { name: "Guardar" }));
    await waitFor(() => expect(rows()).toHaveLength(1));
    expect(more("Receta: baleadas hondureñas auténticas")).toHaveFocus();
  });
});
