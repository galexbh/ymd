// The window of characters in the running app, with the gallery of the fake backend. There is no
// canvas here: what each one looks like is seen in e2e/characters.spec.ts.
import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { calls, renderApp, type Harness } from "../../../../app/__tests__/harness";
import es from "../../../../i18n/es.json";
import { CHARACTER_SEED } from "../../../../ipc/mock/characters";
import type { MockBackendOptions } from "../../../../ipc/mock";
import type { CharacterFault, CharacterPiece } from "../../../../ipc/types";
import { loadArt } from "../../../../ipc/mock/art";
import { useCharacters } from "../../../../store/characters";
import { useNav } from "../../../../store/nav";
import { useSinging } from "../../../../store/singing";

/** The addresses of drawings that are in memory. */
let made: string[] = [];
beforeAll(loadArt);
beforeEach(() => {
  let next = 0;
  made = [];
  URL.createObjectURL = vi.fn(() => {
    made.push(`blob:${next++}`);
    return made[made.length - 1];
  });
  URL.revokeObjectURL = vi.fn((url: string) => void (made = made.filter((one) => one !== url)));
});
afterEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

const press = (app: Harness, name: string | RegExp) =>
  app.user.click(screen.getByRole("button", { name }));
const pick = (name = "Ana") =>
  screen.getByRole("button", { name: new RegExp(`^Personaje de ${name}`) });
const win = (name = "Personajes") => screen.getByRole("dialog", { name });
const radios = () => within(win()).getAllByRole<HTMLInputElement>("radio");
const chosen = () => within(win()).getByRole("radio", { checked: true });
const names = () =>
  radios().map((one) => document.getElementById(one.getAttribute("aria-labelledby")!)!.textContent);

/** In «Antes de cantar», with Ana as the first one. */
async function before(ready: (app: Harness) => void = () => {}, options: MockBackendOptions = {}) {
  const app = await renderApp({ karaoke: "songs", route: "karaoke", ...options });
  ready(app);
  const { itemId } = app.be.snapshot().karaoke.songs[0];
  act(() => useNav.getState().openSong("before", itemId));
  await app.tick();
  await app.user.type(screen.getByRole("textbox", { name: /^Nombre de quien canta/ }), "Ana");
  return app;
}
async function open(ready?: (app: Harness) => void) {
  const app = await before(ready);
  await app.user.click(pick());
  return app;
}
async function gallery(ready?: (app: Harness) => void) {
  const app = await open(ready);
  await press(app, "Ver más");
  await app.tick(700);
  return app;
}
async function own(ready?: (app: Harness) => void) {
  const app = await open(ready);
  await press(app, "Crear el mío");
  return app;
}
const offer = (name: string) =>
  within(win("Galería"))
    .getAllByRole("listitem")
    .find((one) => within(one).queryByText(name))!;

describe("the characters that there are", () => {
  it("F1: two come with Karaoke, and nothing is asked of the internet for them", async () => {
    const app = await open((a) => a.be.karaoke.characters.setGalleryFails("gallery_unreachable"));
    expect(names().slice(0, 2)).toEqual(["Kiri", "Amate"]);
    expect(radios()[0]).toHaveAccessibleDescription("Viene con Karaoke");
    expect(screen.queryByRole("button", { name: "Ficha de Kiri" })).toBeNull();
    await app.user.click(radios()[1]);
    expect(pick()).toHaveAccessibleName("Personaje de Ana: Amate");
    expect(calls(app.be, "karaoke_gallery")).toHaveLength(0);
    expect(calls(app.be, "karaoke_character_get")).toHaveLength(0);
  });

  it("F1: they are there although the others can't be read", async () => {
    let fails = true;
    const app = await before((a) => {
      const { characters } = a.be.karaoke;
      const { handle } = characters;
      vi.spyOn(characters, "handle").mockImplementation((cmd, args) => {
        if (cmd !== "karaoke_characters" || !fails) return handle.call(characters, cmd, args);
        throw { code: "unknown", detail: "the folder can't be read" };
      });
    });
    await app.user.click(pick());
    expect(names()).toEqual(["Kiri", "Amate"]);
    fails = false;
    await press(app, "Reintentar");
    expect(screen.getByRole("heading", { name: "Personajes" }).firstChild).toHaveFocus();
    await app.tick();
    expect(names()).toEqual(["Kiri", "Amate", "Luna", "Bruno", "Brasa"]);
  });

  it("F2: each one chooses theirs in one click, and it comes back with their name", async () => {
    const app = await before();
    expect(pick()).toHaveAccessibleName("Personaje de Ana: Kiri");
    await app.user.click(pick());
    expect(win()).toHaveTextContent("Elige quién actúa por Ana.");
    expect(chosen()).toHaveAccessibleName("Kiri");
    expect(chosen()).toHaveFocus();
    await app.user.click(screen.getByRole("radio", { name: "Bruno" }));
    // Nothing closes by surprise.
    expect(chosen()).toHaveAccessibleName("Bruno");
    await press(app, "Listo");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(pick()).toHaveFocus();
    expect(pick()).toHaveAccessibleName("Personaje de Ana: Bruno");

    // The second one has their own.
    await press(app, "Agregar a alguien");
    await app.user.keyboard("Luis");
    await app.user.click(pick("Luis"));
    expect(win()).toHaveTextContent("Elige quién actúa por Luis.");
    expect(chosen()).toHaveAccessibleName("Kiri");
    await app.user.click(screen.getByRole("radio", { name: "Luna" }));
    await press(app, "Listo");
    await press(app, "Empezar");
    expect(useSinging.getState().looks).toEqual({ Ana: "bruno-7", Luis: "luna-3" });
  });

  it("F2: whoever had one that is gone gets one of ymd", async () => {
    const app = await open();
    await app.user.click(screen.getByRole("radio", { name: "Luna" }));
    await press(app, "Ficha de Luna");
    await press(app, "Quitar a Luna");
    await app.tick();
    expect(calls(app.be, "karaoke_character_remove")[0].args).toEqual({ id: "luna-3" });
    expect(names()).toEqual(["Kiri", "Amate", "Bruno", "Brasa"]);
    expect(chosen()).toHaveAccessibleName("Kiri");
    expect(pick()).toHaveAccessibleName("Personaje de Ana: Kiri");
  });

  it("F8: without the add-on nothing of this is asked for", async () => {
    const { be } = await renderApp({ route: "karaoke" });
    const asked = be.calls.filter(({ cmd }) => /^karaoke_(character|gallery)/.test(cmd));
    expect(asked).toEqual([]);
    expect(screen.queryByRole("button", { name: /^Personaje de/ })).toBeNull();
  });

  it("F8: with it, the ones that there are wait for somebody who is going to sing", async () => {
    const app = await renderApp({ karaoke: "songs", route: "karaoke" });
    expect(calls(app.be, "karaoke_characters")).toHaveLength(0);
    act(() => useNav.getState().openSong("before", app.be.snapshot().karaoke.songs[0].itemId));
    await app.tick();
    expect(calls(app.be, "karaoke_characters")).toHaveLength(1);
    expect(calls(app.be, "karaoke_gallery")).toHaveLength(0);
  });

  it("what others wrote is text and nothing else", async () => {
    const markup = "<img src=x onerror=alert(1)>";
    await gallery((app) =>
      app.be.karaoke.characters.setGallery([
        { ...CHARACTER_SEED[2], name: markup, author: "<b>Eva</b>" },
      ]),
    );
    const one = offer(markup);
    expect(one).toHaveTextContent("De <b>Eva</b>");
    expect(one.querySelector("img, b")).toBeNull();
  });

  it("one whose drawing can't be read is said, and it can be downloaded again", async () => {
    const app = await open();
    act(() => {
      app.be.karaoke.characters.damage("luna-3");
      const luna = useCharacters.getState().usable.find((one) => one.id === "luna-3")!;
      luna.drawing().catch(() => {});
    });
    await app.tick();
    const luna = screen.getByRole("radio", { name: "Luna" });
    expect(luna).toBeDisabled();
    expect(luna).toHaveAccessibleDescription("Su dibujo está dañado");
    await press(app, "Ver más");
    await app.tick(700);
    expect(offer("Luna")).toHaveTextContent("Descargar");
    await press(app, "Volver");
    await press(app, "Ficha de Luna");
    expect(win("Luna")).toHaveTextContent("Descárgalo otra vez para usarlo.");
    await press(app, "Descargar a Luna");
    await app.tick(600);
    await press(app, "Elegir a Luna");
    expect(pick()).toHaveAccessibleName("Personaje de Ana: Luna");
  });
});

describe("the gallery", () => {
  it("asks for the list, and each one can be downloaded, updated or chosen", async () => {
    const app = await open();
    await press(app, "Ver más");
    expect(within(win("Galería")).getByText("Buscando personajes")).toBeInTheDocument();
    await app.tick(700);
    expect(offer("Luna")).toHaveTextContent("De Ana · Ya lo tienes");
    expect(offer("Sol")).toHaveTextContent("De Eva · 333,9 KiB");
    // F4: the one that was withdrawn is not offered.
    expect(within(win("Galería")).queryByText("Brasa")).toBeNull();

    await press(app, "Descargar a Sol");
    expect(screen.getByRole("button", { name: "Descargar a Sol" })).toBeDisabled();
    await app.tick(600);
    expect(within(win("Galería")).getByText("Sol ya está en tu equipo.")).toBeInTheDocument();
    const choose = screen.getByRole("button", { name: "Elegir a Sol" });
    expect(choose).toHaveFocus();
    await app.user.click(choose);
    expect(screen.getByRole("button", { name: "Sol: elegido" })).toHaveTextContent("Elegido");
    expect(pick()).toHaveAccessibleName("Personaje de Ana: Sol");

    await press(app, "Actualizar a Bruno");
    await app.tick(600);
    expect(screen.getByRole("button", { name: "Elegir a Bruno" })).toBeInTheDocument();
    await press(app, "Volver");
    expect(screen.getByRole("button", { name: "Ver más" })).toHaveFocus();
    expect(names()).toContain("Sol");
  });

  it("one that left it since the last time stays with whoever has it", async () => {
    const app = await gallery((a) => {
      const { characters } = a.be.karaoke;
      characters.setGallery(
        CHARACTER_SEED.map((seed) => (seed.id === "luna-3" ? { ...seed, there: null } : seed)),
      );
    });
    expect(within(win("Galería")).queryByText("Luna")).toBeNull();
    await press(app, "Volver");
    const luna = screen.getByRole("radio", { name: "Luna" });
    expect(luna).toBeEnabled();
    expect(luna).toHaveAccessibleDescription("Ya no está en la galería");
  });

  it.each([
    ["gallery_unreachable", "No se pudo abrir la galería"],
    ["gallery_untrusted", "La galería no se pudo comprobar"],
  ] as const)("%s is said, and it can be tried again", async (code, title) => {
    const app = await gallery((a) => a.be.karaoke.characters.setGalleryFails(code));
    expect(win("Galería")).toHaveTextContent(title);
    expect(win("Galería")).toHaveTextContent("Lo que ya tienes sigue aquí.");
    app.be.karaoke.characters.setGalleryFails(null);
    await press(app, "Reintentar");
    await app.tick(700);
    expect(win("Galería")).not.toHaveTextContent(title);
    expect(offer("Sol")).toBeVisible();
  });

  it("with nobody in it, it says how to be the first one", async () => {
    const app = await gallery((a) => a.be.karaoke.characters.setGallery([]));
    expect(win("Galería")).toHaveTextContent("Todavía no hay personajes");
    await press(app, "Crear el mío");
    expect(win("Crear el mío")).toBeVisible();
    await press(app, "Volver");
    expect(screen.getByRole("button", { name: "Crear el mío" })).toHaveFocus();
  });

  it("a download that fails says whose it is", async () => {
    const app = await gallery((a) => a.be.karaoke.characters.setGetFails("gallery_unreachable"));
    await press(app, "Descargar a Nube");
    await app.tick(600);
    expect(screen.getByRole("alert")).toHaveTextContent("Nube");
    expect(screen.getByRole("alert")).toHaveTextContent("No se pudo abrir la galería");
    expect(screen.getByRole("button", { name: "Descargar a Nube" })).toHaveFocus();
  });
});

describe("the card of one", () => {
  it("F6: says who drew it and what its license allows, and can be reported", async () => {
    const app = await gallery();
    await press(app, "Ficha de Sol");
    const card = win("Sol");
    expect(screen.getByRole("heading", { name: "Sol" }).firstChild).toHaveFocus();
    const facts = within(card)
      .getAllByRole("term")
      .map((term) => term.parentElement!.textContent!.replace("\u00a0", " "));
    expect(facts).toEqual([
      "AutorEva",
      "LicenciaCC BY 4.0Se puede usar y cambiar si se nombra a su autor.",
      "Tamaño333,9 KiB",
    ]);
    // It is not here, so there is nothing to remove.
    expect(screen.queryByRole("button", { name: "Quitar a Sol" })).toBeNull();
    await press(app, "Reportar");
    await app.tick();
    expect(calls(app.be, "karaoke_character_report")[0].args).toEqual({ id: "sol-12" });
    expect(card).toHaveTextContent("Se abrió el formulario en tu navegador.");
    await press(app, "Volver");
    expect(screen.getByRole("button", { name: "Ficha de Sol" })).toHaveFocus();
  });

  it("one that can't come back is asked twice before it is removed", async () => {
    const app = await open();
    await press(app, "Ficha de Brasa");
    expect(win("Brasa")).toHaveTextContent("Puedes seguir usándolo.");
    await press(app, "Quitar a Brasa");
    expect(calls(app.be, "karaoke_character_remove")).toHaveLength(0);
    await press(app, "Conservar");
    expect(screen.getByRole("button", { name: "Quitar a Brasa" })).toHaveFocus();
    await press(app, "Quitar a Brasa");
    expect(screen.getByRole("button", { name: "Quitar" })).toHaveFocus();
    await press(app, "Quitar");
    await app.tick();
    expect(names()).not.toContain("Brasa");
  });
});

describe("drawing one", () => {
  const trial = async (app: Harness, name = "Probar mi carpeta") => {
    await press(app, name);
    await app.tick(500);
  };

  it("saves the template, tries the folder and sends it", async () => {
    const app = await own();
    const steps = within(win("Crear el mío")).getAllByRole("heading", { level: 3 });
    expect(steps.map((one) => one.textContent)).toEqual([
      "Guarda la plantilla",
      "Píntala",
      "Pruébala",
      "Envíala",
    ]);
    expect(win("Crear el mío")).toHaveTextContent(
      "Hace falta una cuenta de GitHub, y el dibujo será público con el nombre de su autor.",
    );
    expect(screen.getByRole("button", { name: "Enviar a la galería" })).toBeDisabled();
    await press(app, "Guardar plantilla");
    await app.tick();
    expect(win("Crear el mío")).toHaveTextContent(/Se guardó en: C:\\Users/);

    await trial(app);
    expect(win("Crear el mío")).toHaveTextContent("Mi personaje, de Ana");
    expect(screen.getByTestId("stage")).toBeInTheDocument();
    await press(app, "Enviar a la galería");
    await app.tick();
    expect(calls(app.be, "karaoke_character_send")).toHaveLength(1);
    expect(win("Crear el mío")).toHaveTextContent("Arrastra ahí la hoja");

    // It is one more to choose, and its card is this same view.
    await press(app, "Volver");
    const mine = screen.getByRole("radio", { name: "Mi personaje" });
    expect(mine).toHaveAccessibleDescription("De tu carpeta");
    await app.user.click(mine);
    expect(pick()).toHaveAccessibleName("Personaje de Ana: Mi personaje");
    await press(app, "Ficha de Mi personaje");
    expect(win("Crear el mío")).toBeVisible();
  });

  it("whoever closes the folder's window is where they were", async () => {
    const app = await own((a) => a.be.karaoke.characters.setFolderCancels(true));
    await press(app, "Guardar plantilla");
    await trial(app);
    expect(win("Crear el mío")).toHaveTextContent("Aquí cantará tu personaje.");
    expect(win("Crear el mío")).not.toHaveTextContent("Se guardó en:");
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("a wrong piece is named with how to fix it, and it sings once it is right", async () => {
    const app = await own((a) => a.be.karaoke.characters.setFault("edge", "armR"));
    await trial(app);
    const view = win("Crear el mío");
    expect(view).toHaveTextContent("El brazo del micrófono toca el borde de su casilla");
    expect(view).toHaveTextContent("Déjale un poco de aire.");
    expect(screen.queryByTestId("stage")).toBeNull();
    app.be.karaoke.characters.setFault(null);
    await trial(app, "Volver a leer");
    expect(calls(app.be, "karaoke_character_try").map((c) => c.args)).toEqual([
      { again: false },
      { again: true },
    ]);
    expect(view).not.toHaveTextContent("toca el borde");
    expect(screen.getByTestId("stage")).toBeInTheDocument();
  });

  it("what broke since it was tried is said when it is sent", async () => {
    const app = await own();
    await trial(app);
    app.be.karaoke.characters.setFault("empty", "head");
    await press(app, "Enviar a la galería");
    await app.tick(500);
    expect(win("Crear el mío")).toHaveTextContent("Falta la cabeza");
    expect(screen.queryByText("Algo falló con el personaje")).toBeNull();
  });

  const faults = Object.keys(es.karaoke.characters.fault) as CharacterFault[];
  it.each(faults)("the fault «%s» has words of its own", async (fault) => {
    const app = await own((a) => a.be.karaoke.characters.setFault(fault, "foreL"));
    await trial(app);
    const { title, body } = es.karaoke.characters.fault[fault];
    const said = title
      .replace("{{piece}}", "el antebrazo libre")
      .replace("{{Piece}}", "El antebrazo libre");
    const view = win("Crear el mío");
    expect(view).toHaveTextContent(said);
    expect(view).toHaveTextContent(body);
    expect(view).not.toHaveTextContent("{{");
  });

  it("every piece has a name", () => {
    const pieces: Record<CharacterPiece | "some", true> = {
      ...{ head: true, torso: true, armR: true, foreR: true, armL: true, foreL: true },
      ...{ legR: true, legL: true, some: true },
    };
    expect(Object.keys(es.karaoke.characters.piece).sort()).toEqual(Object.keys(pieces).sort());
  });
});

describe("the drawings", () => {
  const luna = () => useCharacters.getState().usable.find((one) => one.id === "luna-3")!;

  it("each one is read once, and let go when it is another one", async () => {
    const app = await open();
    const asked = () => calls(app.be, "karaoke_character_sheet").length;
    await act(async () => void (await luna().drawing()));
    const url = await luna().drawing();
    expect([asked(), made]).toEqual([1, [url]]);
    await act(() => useCharacters.getState().remove("luna-3"));
    await waitFor(() => expect(made).toEqual([]));
  });

  it("what is asked for twice at once is read once", async () => {
    const app = await open();
    await act(async () => void (await Promise.all([luna().drawing(), luna().drawing()])));
    expect(calls(app.be, "karaoke_character_sheet")).toHaveLength(1);
  });

  it("the one of the folder is read again each time", async () => {
    const app = await own();
    const mine = () => useCharacters.getState().usable.find((one) => one.id === "mine")!;
    await press(app, "Probar mi carpeta");
    await app.tick(500);
    const first = await mine().drawing();
    await press(app, "Volver a leer");
    await app.tick(500);
    const second = await mine().drawing();
    expect(second).not.toBe(first);
    expect(made).toEqual([second]);
  });
});
