// From «Cantar» in the Catálogo to a song that is ready: what is asked, the work, and how it ends.
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { calls, choose, openMore, renderApp } from "../../../app/__tests__/harness";
import { api } from "../../../ipc/commands";
import type { MockBackendOptions } from "../../../ipc/mock";
import type { DepId, ErrorCode } from "../../../ipc/types";
import { useKaraoke } from "../../../store/karaoke";

const TITLE = "Martes de Lluvia - Paraguas";

async function catalog(opts: MockBackendOptions = {}) {
  const app = await renderApp({ route: "catalog", karaoke: "songs", ...opts });
  const item = app.be.snapshot().history.find((h) => h.title === TITLE)!;
  await screen.findByTestId(`catalog-row-${item.id}`);
  return { ...app, item };
}
type App = Awaited<ReturnType<typeof catalog>>;

const row = ({ item }: App) => screen.getByTestId(`catalog-row-${item.id}`);
const notice = ({ item }: App) => screen.findByTestId(`catalog-karaoke-${item.id}`);
const requests = ({ be }: App) => calls(be, "karaoke_prepare").map((c) => c.args!.request);

async function ask(app: App) {
  await choose(app, TITLE, "Cantar");
  const dialog = await screen.findByRole("dialog", { name: "Preparar la canción" });
  return within(dialog);
}

/** Asks for it with what the dialog proposes. */
async function prepare(app: App) {
  const dialog = await ask(app);
  await app.tick(900);
  await app.user.click(dialog.getByRole("button", { name: /^(Preparar|Descargar y preparar)$/ }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await app.tick(1);
}

async function remove(...ids: DepId[]) {
  for (const id of ids) await act(() => api.depsRemove(id).then(() => {}));
}

const fail = (app: App, code: ErrorCode) =>
  act(async () => app.be.karaoke.fail(app.item.id, code, `it was ${code}`));

afterEach(() => void vi.restoreAllMocks());

describe("Cantar, in the menu of a song", () => {
  it("does not show without the add-on", async () => {
    const app = await renderApp({ route: "catalog", scenario: "ready" });
    const { title } = app.be.snapshot().history.find((h) => h.exists)!;
    const menu = await openMore(app, title);
    expect(within(menu).queryByRole("menuitem", { name: "Cantar" })).toBeNull();
  });

  it("opens a song that is ready, even without its file", async () => {
    const app = await catalog();
    await choose(app, "Lado B - Cinta azul", "Cantar");
    expect(await screen.findByTestId("before-singing")).toBeInTheDocument();
    expect(calls(app.be, "karaoke_options")).toHaveLength(0);
  });

  it("opens the lyrics first when nobody has looked at them", async () => {
    const app = await catalog();
    await choose(app, "Dos Manos - Grulla (video oficial)", "Cantar");
    expect(await screen.findByRole("heading", { name: "Revisar la letra" })).toHaveFocus();
  });
});

describe("the dialog", () => {
  it("proposes the lyrics that a person wrote, and says in what language", async () => {
    const app = await catalog();
    const dialog = await ask(app);
    expect(dialog.getByRole("status")).toHaveTextContent("Buscando si el sitio tiene la letra");
    expect(dialog.getByRole("button", { name: "Preparar" })).toBeDisabled();
    const written = dialog.getByRole("radio", { name: /^Buscar la letra/ });
    expect(written).not.toBeChecked();
    await app.tick(900);
    expect(written).toBeChecked();
    expect(dialog.queryByRole("textbox")).toBeNull();
    expect(dialog.getByRole("status")).toHaveTextContent("la escribió una persona, en español");
    expect(dialog.getByRole("radio", { name: /^Empezar con un borrador/ })).toBeEnabled();
    await app.user.click(dialog.getByRole("button", { name: "Preparar" }));
    expect(requests(app)).toEqual([{ itemId: app.item.id, lyrics: { kind: "written" } }]);
  });

  it("offers the draft at once with the Transcriptor, and nothing moves later", async () => {
    vi.spyOn(api, "karaokeOptions").mockReturnValue(new Promise(() => {}));
    const app = await catalog({ scenario: "complete" });
    const dialog = await ask(app);
    expect(dialog.getAllByRole("radio").map((way) => way.getAttribute("value"))).toEqual([
      "search",
      "pasted",
      "draft",
    ]);
    await app.user.click(dialog.getByRole("radio", { name: /^Empezar con un borrador/ }));
    await app.user.click(dialog.getByRole("button", { name: /^(Preparar|Descargar y preparar)$/ }));
    expect(requests(app)).toEqual([{ itemId: app.item.id, lyrics: { kind: "draft" } }]);
  });

  it("chooses nothing for whoever has a choice and no lyrics on the site", async () => {
    vi.spyOn(api, "karaokeOptions").mockResolvedValue({
      site: true,
      written: null,
      draft: true,
      prepared: false,
    });
    const dialog = await ask(await catalog());
    await waitFor(() =>
      expect(dialog.getByRole("status")).toHaveTextContent("El sitio de la canción no la tiene"),
    );
    const checked = dialog.getAllByRole("radio").filter((way) => (way as HTMLInputElement).checked);
    expect(checked).toEqual([]);
    expect(dialog.getByRole("radio", { name: /^Empezar con un borrador/ })).toBeEnabled();
    expect(dialog.getByRole("button", { name: "Preparar" })).toBeDisabled();
  });

  it("takes pasted lyrics while the site answers, and only if they fit", async () => {
    const app = await catalog();
    const dialog = await ask(app);
    await app.user.click(dialog.getByRole("radio", { name: /^Pegar la letra/ }));
    const field = dialog.getByRole("textbox", { name: "Letra de la canción" });
    expect(field).toHaveAccessibleDescription(/Una frase por línea/);
    const start = dialog.getByRole("button", { name: "Preparar" });
    expect(start).toBeDisabled();
    fireEvent.change(field, { target: { value: "é".repeat(20_001) } });
    expect(field).toBeInvalid();
    expect(field).toHaveAccessibleDescription(/tiene 20\.001 caracteres y caben 20\.000/);
    expect(start).toBeDisabled();
    // The answer of the site takes nothing away.
    await app.tick(900);
    expect(field).toHaveValue("é".repeat(20_001));
    fireEvent.change(field, { target: { value: "la la\nle le" } });
    await app.user.click(start);
    expect(requests(app)).toEqual([
      { itemId: app.item.id, lyrics: { kind: "pasted", text: "la la\nle le" } },
    ]);
  });

  it("says why there is no draft for a song of another site", async () => {
    vi.spyOn(api, "karaokeOptions").mockResolvedValue({
      site: true,
      written: null,
      draft: false,
      prepared: false,
    });
    const dialog = await ask(await catalog());
    expect(dialog.getByRole("radio", { name: /^Pegar la letra/ })).toBeEnabled();
    expect(dialog.getByRole("radio", { name: /^Buscar la letra/ })).toBeEnabled();
    const draft = dialog.getByRole("radio", { name: /^Empezar con un borrador/ });
    await waitFor(() => expect(draft).toBeDisabled());
    expect(draft.closest("label")).toHaveTextContent("hace falta el Transcriptor");
  });

  it("the lyrics can be pasted when the site can't be asked", async () => {
    vi.spyOn(api, "karaokeOptions").mockRejectedValue({ code: "network", detail: "no route" });
    const dialog = await ask(await catalog());
    expect(await dialog.findByText("Se perdió la conexión")).toBeInTheDocument();
    fireEvent.click(dialog.getByRole("radio", { name: /^Pegar la letra/ }));
    expect(dialog.getByRole("textbox")).toBeInTheDocument();
  });
});

describe("looking for the lyrics in LRCLIB", () => {
  const finds = ({ be }: App) => calls(be, "karaoke_find").map((c) => c.args);
  /** The dialog of a song whose site has none. */
  async function looking(app: App) {
    vi.spyOn(api, "karaokeOptions").mockResolvedValue({
      site: true,
      written: null,
      draft: true,
      prepared: false,
    });
    const dialog = await ask(app);
    await app.user.click(dialog.getByRole("radio", { name: /^Buscar la letra/ }));
    const words = dialog.getByRole("textbox", { name: "Título y artista" });
    const search = dialog.getByRole("button", { name: "Buscar" });
    return { dialog, words, search, start: dialog.getByRole("button", { name: "Preparar" }) };
  }
  const says = (dialog: Awaited<ReturnType<typeof ask>>, text: string | RegExp) =>
    waitFor(() => expect(dialog.getByText(text)).toBeInTheDocument());

  it("asks for nothing until somebody presses the button, and only with what they see", async () => {
    const app = await catalog();
    const { dialog, words, search, start } = await looking(app);
    expect(words).toHaveValue(TITLE);
    expect(words).toHaveAccessibleDescription(/solo le llega lo que escribas aquí/);
    await app.tick(5000);
    expect(finds(app)).toEqual([]);
    expect(start).toBeDisabled();
    fireEvent.change(words, { target: { value: "  " } });
    expect(search).toBeDisabled();
    fireEvent.change(words, { target: { value: "Paraguas" } });
    await app.user.click(search);
    expect(search).toBeDisabled();
    await app.tick(500);
    expect(finds(app)).toEqual([{ itemId: app.item.id, words: "Paraguas" }]);
    await says(dialog, "Se encontraron 3. Elige la de tu canción.");
  });

  it("proposes the one that lasts the same, and another one can be chosen", async () => {
    const app = await catalog();
    const { dialog, search, start } = await looking(app);
    await app.user.click(search);
    await app.tick(500);
    const first = await dialog.findByRole("radio", { name: /^Paraguas · Martes de Lluvia/ });
    expect(first).toBeChecked();
    expect(first).toHaveAccessibleName(/Dura lo mismo.*Esta noche el papel se despierta/);
    const live = dialog.getByRole("radio", { name: /en vivo/ });
    expect(live).toHaveAccessibleName(/Dura 0:41 más/);
    expect(dialog.getByRole("radio", { name: /Lado B/ })).toHaveAccessibleName(/Dura 0:08 menos/);
    await app.user.click(live);
    await app.user.click(start);
    expect(requests(app)).toEqual([{ itemId: app.item.id, lyrics: { kind: "found", id: 4101 } }]);
    // A person wrote them, and somebody saw that they are of this song.
    await app.tick(8000);
    expect(await screen.findByText("Lista para cantar")).toBeInTheDocument();
  });

  it("chooses nothing when all of them last something else", async () => {
    const app = await catalog();
    const { dialog, search, start } = await looking(app);
    vi.spyOn(api, "karaokeFind").mockResolvedValue([
      {
        id: 1,
        title: "Paraguas",
        artist: "",
        ms: 0,
        longer: -62_000,
        likely: false,
        preview: ["la la"],
      },
    ]);
    await app.user.click(search);
    const one = await dialog.findByRole("radio", { name: /^Paraguas.*No dice cuánto dura/ });
    expect(one).not.toBeChecked();
    expect(start).toBeDisabled();
    await app.user.click(one);
    expect(start).toBeEnabled();
  });

  it("says when there are none and why it could not look", async () => {
    const app = await catalog();
    const { dialog, words, search, start } = await looking(app);
    fireEvent.change(words, { target: { value: "zzz" } });
    await app.user.type(words, "{Enter}");
    await app.tick(500);
    await says(dialog, /LRCLIB no la tiene con esas palabras/);
    for (const [code, text] of [
      ["rate_limited", /LRCLIB está ocupado/],
      ["network", /LRCLIB no respondió/],
      ["file_changed", "El archivo cambió o ya no está"],
    ] as const) {
      app.be.karaoke.setFindFails(code);
      await app.user.click(search);
      await app.tick(500);
      await says(dialog, text);
      expect(start).toBeDisabled();
    }
    app.be.karaoke.setFindFails(null);
    fireEvent.change(words, { target: { value: "Paraguas" } });
    await app.user.click(search);
    await app.tick(500);
    await says(dialog, /Se encontraron 3/);
  });

  it("looks for others when the ones of the site are not good, and goes back", async () => {
    const app = await catalog();
    const dialog = await ask(app);
    await app.tick(900);
    await app.user.click(dialog.getByRole("button", { name: "Buscar otra" }));
    const start = dialog.getByRole("button", { name: "Preparar" });
    expect(start).toBeDisabled();
    expect(dialog.getByRole("textbox", { name: "Título y artista" })).toBeInTheDocument();
    await app.user.click(dialog.getByRole("button", { name: "Usar la del sitio" }));
    expect(dialog.queryByRole("textbox")).toBeNull();
    await app.user.click(start);
    expect(requests(app)).toEqual([{ itemId: app.item.id, lyrics: { kind: "written" } }]);
  });

  it("the answer of the site takes nothing away from who is looking", async () => {
    const app = await catalog();
    const dialog = await ask(app);
    await app.user.click(dialog.getByRole("radio", { name: /^Buscar la letra/ }));
    const words = dialog.getByRole("textbox", { name: "Título y artista" });
    fireEvent.change(words, { target: { value: "Paraguas" } });
    await app.tick(900);
    expect(words).toHaveValue("Paraguas");
    expect(dialog.getByRole("button", { name: "Usar la del sitio" })).toBeInTheDocument();
  });
});

describe("the preparation", () => {
  it("shows each step in the row and in Karaoke, and ends with a way to sing it", async () => {
    const app = await catalog();
    await prepare(app);
    expect(row(app)).toHaveTextContent("Buscando la letra");
    await app.tick(1000);
    expect(row(app)).toHaveTextContent("Separando la voz");
    await app.tick(1300);
    expect(row(app)).toHaveTextContent(/Separando la voz · 30\s%/);
    expect(row(app)).toHaveTextContent("Faltan 00:42");

    await app.user.click(screen.getByTestId("nav-karaoke"));
    const item = await screen.findByTestId(`karaoke-prep-${app.item.id}`);
    const bar = within(item).getByRole("progressbar", {
      name: `Avance de la preparación de ${TITLE}`,
    });
    expect(bar).toHaveAttribute("aria-valuenow", "30");
    await app.tick(5000);
    expect(await screen.findByText("Lista para cantar")).toBeInTheDocument();
    expect(screen.queryByTestId(`karaoke-prep-${app.item.id}`)).toBeNull();
    const songs = within(screen.getByTestId("karaoke-songs")).getAllByRole("listitem");
    expect(songs[0]).toHaveTextContent(TITLE);
    await app.user.click(screen.getByRole("button", { name: "Cantar" }));
    expect(screen.getByRole("region", { name: TITLE })).toBeInTheDocument();
    expect(screen.getByTestId("before-singing")).toBeInTheDocument();
  });

  it("asks to look at lyrics that nobody wrote for the song", async () => {
    const app = await catalog();
    const dialog = await ask(app);
    await app.tick(900);
    await app.user.click(dialog.getByRole("radio", { name: /^Empezar con un borrador/ }));
    await app.user.click(dialog.getByRole("button", { name: "Preparar" }));
    await app.tick(8000);
    expect(await screen.findByText("Falta revisar la letra")).toBeInTheDocument();
    await app.user.click(screen.getByRole("button", { name: "Revisar la letra" }));
    expect(screen.getByRole("heading", { name: "Revisar la letra" })).toBeInTheDocument();
  });

  it("can be canceled from the row, from its menu and from Karaoke", async () => {
    const app = await catalog();
    await prepare(app);
    await app.user.click(
      within(row(app)).getByRole("button", { name: `Cancelar la preparación de ${TITLE}` }),
    );
    await app.tick(0);
    expect(row(app)).not.toHaveTextContent("Buscando la letra");

    await prepare(app);
    await choose(app, TITLE, "Cancelar la preparación");
    await app.tick(0);
    expect(app.be.snapshot().karaoke.preps).toHaveLength(0);

    await prepare(app);
    await app.user.click(screen.getByTestId("nav-karaoke"));
    await app.user.click(
      await screen.findByRole("button", { name: `Cancelar la preparación de ${TITLE}` }),
    );
    await app.tick(0);
    expect(app.be.snapshot().karaoke.preps).toHaveLength(0);
    expect(screen.getByRole("button", { name: "Agregar canción" })).toHaveFocus();
    // Nothing was said about what was asked for.
    expect(screen.queryByText("Lista para cantar")).toBeNull();
  });

  it("downloads the Separador without asking twice, and goes on by itself", async () => {
    const app = await catalog();
    await remove("separator");
    const dialog = await ask(app);
    expect(dialog.getByText(/También hace falta el Separador/)).toBeInTheDocument();
    await app.tick(900);
    await app.user.click(dialog.getByRole("button", { name: "Descargar y preparar" }));
    await app.tick(200);
    expect(await notice(app)).toHaveTextContent("La canción seguirá sola");
    expect(within(await notice(app)).getByRole("progressbar")).toBeInTheDocument();
    await app.tick(30_000);
    expect(await screen.findByText("Lista para cantar")).toBeInTheDocument();
    expect(calls(app.be, "karaoke_install")).toHaveLength(1);
    expect(requests(app)).toHaveLength(2);
  });

  it("installs both add-ons when both are gone, and can be stopped in between", async () => {
    const app = await catalog();
    await prepare(app);
    await fail(app, "karaoke_failed");
    await remove("separator", "karaoke");
    await app.user.click(within(await notice(app)).getByRole("button", { name: /^Reintentar/ }));
    await app.tick(1);
    const box = within(await notice(app));
    expect(box.getByText("Falta el Separador")).toBeInTheDocument();
    await app.user.click(box.getByRole("button", { name: /^Instalar y seguir/ }));
    await app.tick(200);
    expect(app.be.snapshot().deps.deps.find((d) => d.id === "separator")!.state).toBe("installing");
    await app.user.click(box.getByRole("button", { name: /^Cancelar/ }));
    await app.tick(30_000);
    const states = app.be
      .snapshot()
      .deps.deps.filter((d) => ["separator", "karaoke"].includes(d.id));
    expect(states.map((d) => d.state)).toEqual(["missing", "missing"]);
    expect(requests(app)).toHaveLength(2);

    await app.user.click(
      within(await notice(app)).getByRole("button", { name: /^Instalar y seguir/ }),
    );
    await app.tick(60_000);
    expect(await screen.findByText("Lista para cantar")).toBeInTheDocument();
  });

  const failed = async (app: App, code: ErrorCode) => {
    await fail(app, code);
    return within(await notice(app));
  };

  it("a failure is retried with the same lyrics, or dismissed", async () => {
    const app = await catalog();
    await prepare(app);
    let box = await failed(app, "karaoke_failed");
    expect(box.getByText("it was karaoke_failed")).toBeInTheDocument();
    await app.user.click(box.getByRole("button", { name: /^Reintentar/ }));
    await app.tick(0);
    expect(requests(app)[1]).toEqual(requests(app)[0]);
    box = await failed(app, "karaoke_failed");
    await app.user.click(box.getByRole("button", { name: /^Descartar aviso/ }));
    await app.tick(0);
    expect(screen.queryByTestId(`catalog-karaoke-${app.item.id}`)).toBeNull();
  });

  it("a copy that is not the one of the room is deleted, and not tried again", async () => {
    const app = await catalog();
    await prepare(app);
    const box = await failed(app, "room_other_version");
    expect(box.getByText("Tu copia es otra versión de la canción")).toBeInTheDocument();
    expect(
      box.getByText("Bórrala del Catálogo y en la sala podrás descargar la de quien te invitó."),
    ).toBeInTheDocument();
    expect(box.queryByText("it was room_other_version")).toBeNull();
    expect(box.getAllByRole("button").map((one) => one.getAttribute("aria-label"))).toEqual([
      expect.stringMatching(/^Descartar aviso/),
    ]);
  });

  it("the Transcriptor is installed too when the draft needs it", async () => {
    const app = await renderApp({ route: "catalog", scenario: "complete" });
    const { history } = app.be.snapshot();
    const item = history.slice(0, 20).find((h) => h.exists && h.extractor !== "youtube")!;
    await screen.findByTestId(`catalog-row-${item.id}`);
    await choose(app, item.title, "Cantar");
    const dialog = within(await screen.findByRole("dialog", { name: "Preparar la canción" }));
    await app.tick(900);
    await app.user.click(dialog.getByRole("radio", { name: /^Empezar con un borrador/ }));
    // It goes while the dialog is open.
    await remove("transcriber");
    await app.user.click(dialog.getByRole("button", { name: "Preparar" }));
    // The site has to be asked first: it could have the words.
    await app.tick(700);
    const box = within(await notice({ ...app, item }));
    expect(box.getByText("Falta el Transcriptor")).toBeInTheDocument();
    await app.user.click(box.getByRole("button", { name: /^Instalar y seguir/ }));
    await app.tick(60_000);
    expect(await screen.findByText("Falta revisar la letra")).toBeInTheDocument();
  });

  it("without lyrics to sing it asks for others, with what was pasted", async () => {
    const app = await catalog();
    const dialog = await ask(app);
    await app.user.click(dialog.getByRole("radio", { name: /^Pegar la letra/ }));
    const field = dialog.getByRole("textbox");
    fireEvent.change(field, { target: { value: "♪ ♪" } });
    await app.user.click(dialog.getByRole("button", { name: "Preparar" }));
    // There was nothing to sing in it: it is said at once.
    expect(await dialog.findByText("No se encontró una letra que cantar")).toBeInTheDocument();
    fireEvent.change(field, { target: { value: "la la" } });
    await app.user.click(dialog.getByRole("button", { name: "Preparar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const box = await failed(app, "no_lyrics");
    expect(box.queryByRole("button", { name: /^Reintentar/ })).toBeNull();
    await app.user.click(box.getByRole("button", { name: /^Elegir otra letra/ }));
    const again = within(await screen.findByRole("dialog", { name: "Preparar la canción" }));
    expect(again.getByRole("textbox")).toHaveValue("la la");
  });

  it("without the original voice it asks for lyrics that say when they are sung", async () => {
    const app = await catalog();
    app.be.karaoke.setHasVoice(false);
    const dialog = await ask(app);
    await app.user.click(dialog.getByRole("radio", { name: /^Pegar la letra/ }));
    fireEvent.change(dialog.getByRole("textbox"), { target: { value: "la la" } });
    await app.user.click(dialog.getByRole("button", { name: "Preparar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await app.tick(10_000);
    const box = within(await notice(app));
    expect(box.getByText("Esta versión no trae la voz original")).toBeInTheDocument();
    expect(box.getByText(/Prueba con Buscar la letra/)).toBeInTheDocument();
    expect(box.queryByRole("button", { name: /^Reintentar/ })).toBeNull();
    await app.user.click(box.getByRole("button", { name: /^Elegir otra letra/ }));
    const again = within(await screen.findByRole("dialog", { name: "Preparar la canción" }));
    await app.tick(900);
    await app.user.click(again.getByRole("radio", { name: /^Buscar la letra/ }));
    await app.user.click(again.getByRole("button", { name: "Preparar" }));
    await app.tick(10_000);
    expect(await screen.findByText("Lista para cantar")).toBeInTheDocument();
    const song = app.be.snapshot().karaoke.songs.find((one) => one.itemId === app.item.id);
    expect(song).toMatchObject({ hasVoice: false, marks: "lines", source: "written" });
  });

  it("a failure is told outside, and leads to Karaoke", async () => {
    const app = await catalog();
    await prepare(app);
    await app.user.click(screen.getByTestId("nav-queue"));
    await fail(app, "no_audio");
    expect(await screen.findByText(`No se pudo preparar «${TITLE}»`)).toBeInTheDocument();
    await app.user.click(screen.getByRole("button", { name: "Abrir Karaoke" }));
    expect(screen.getByText("El archivo no tiene sonido")).toBeInTheDocument();
  });

  it("the add-on can't be removed meanwhile, nor the Separador", async () => {
    const app = await catalog();
    await prepare(app);
    await app.user.click(screen.getByTestId("nav-addons"));
    await app.user.click(await screen.findByTestId("addon-karaoke"));
    expect(screen.getByTestId("addon-remove-karaoke")).toBeDisabled();
    expect(screen.getByText(/mientras prepara una canción/)).toBeInTheDocument();
    await app.user.keyboard("{Escape}");
    await app.user.click(screen.getByTestId("addon-separator"));
    expect(screen.getByTestId("addon-remove-separator")).toBeDisabled();
  });

  it("what was asked for is forgotten once it ends", async () => {
    const app = await catalog();
    await prepare(app);
    expect(useKaraoke.getState().asked[app.item.id]).toBeDefined();
    await app.tick(8000);
    expect(useKaraoke.getState().asked).toEqual({});
  });
});
