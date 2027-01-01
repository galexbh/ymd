// The window of stages in the running app, with the gallery of the fake backend. There is no canvas
// here, so there is one that only counts: what each stage looks like is seen in e2e/venues.spec.ts.
import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { calls, renderApp, type Harness } from "../../../../app/__tests__/harness";
import es from "../../../../i18n/es.json";
import { loadArt } from "../../../../ipc/mock/art";
import { VENUE_SEED } from "../../../../ipc/mock/venues";
import type { VenueFault, VenuePiece } from "../../../../ipc/types";
import { useNav } from "../../../../store/nav";
import { useSinging } from "../../../../store/singing";
import { forgetSeen, smallOf, useVenues } from "../../../../store/venues";

let drawn = 0;
/** Everything is in sight from the beginning. */
class InSight {
  constructor(private readonly tell: (seen: { isIntersecting: boolean }[]) => void) {}
  observe = () => this.tell([{ isIntersecting: true }]);
  disconnect = () => {};
}
beforeAll(loadArt);
beforeEach(() => {
  drawn = 0;
  const gradient = { addColorStop: () => {} };
  const brush = new Proxy({} as Record<string, unknown>, {
    get: (kept, name: string) => {
      if (name in kept) return kept[name];
      if (name.startsWith("create")) return () => gradient;
      if (name === "getImageData") return () => ({ data: new Uint8ClampedArray(4) });
      return () => void (name === "drawImage" && drawn++);
    },
    set: (kept, name: string, value) => {
      kept[name] = value;
      return true;
    },
  });
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(brush as never);
  vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockReturnValue("data:image/png;base64,AAAA");
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue(
    new DOMRect(0, 0, 320, 160),
  );
  vi.stubGlobal("IntersectionObserver", InSight);
  HTMLImageElement.prototype.decode = () => Promise.resolve();
  URL.createObjectURL = vi.fn(() => "blob:sheet");
  URL.revokeObjectURL = vi.fn();
});
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  delete (HTMLImageElement.prototype as Partial<HTMLImageElement>).decode;
  localStorage.clear();
});

const card = () => screen.getByRole("button", { name: /^Escenario: / });
const win = (name = "Escenarios") => screen.getByRole("dialog", { name });
const radio = (name: string) => within(win()).getByRole<HTMLInputElement>("radio", { name });
const names = () =>
  within(win())
    .getAllByRole<HTMLInputElement>("radio")
    .map((one) => document.getElementById(one.getAttribute("aria-labelledby")!)!.textContent);
const press = (app: Harness, name: string | RegExp) =>
  app.user.click(screen.getByRole("button", { name }));
const offer = (name: string) =>
  within(win("Más escenarios"))
    .getAllByRole("listitem")
    .find((one) => within(one).queryByText(name))!;

/** In «Antes de cantar», with the window of stages open. */
async function open(ready: (app: Harness) => void = () => {}, venue: string | null = null) {
  const app = await renderApp({ karaoke: "songs", route: "karaoke" });
  ready(app);
  const { itemId } = app.be.snapshot().karaoke.songs[0];
  act(() => {
    useSinging.setState({ stage: true, venue });
    useNav.getState().openSong("before", itemId);
  });
  await app.tick();
  await app.user.click(card());
  await app.tick();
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

describe("the stages that there are", () => {
  it("F1: three come with Karaoke, and nothing is asked of the internet for them", async () => {
    const { be } = await open();
    expect(names().slice(0, 3)).toEqual(["Teatro de papel", "Patio nocturno", "Terraza de piedra"]);
    expect(names().slice(3)).toEqual(["Muelle", "Invernadero", "Duna", "Sin escenario"]);
    expect(radio("Teatro de papel")).toBeChecked();
    expect(radio("Patio nocturno")).toHaveAccessibleDescription("Viene con Karaoke");
    expect(radio("Muelle")).toHaveAccessibleDescription("De Ana");
    expect(radio("Duna")).toHaveAccessibleDescription("Ya no está en la galería");
    expect(calls(be, "karaoke_venue_gallery")).toHaveLength(0);
    expect(calls(be, "karaoke_venue_small")).toHaveLength(0);
  });

  it("the one that is chosen is where they sing", async () => {
    const { user, tick } = await open();
    await user.click(radio("Patio nocturno"));
    expect(radio("Patio nocturno")).toBeChecked();
    await user.click(within(win()).getByRole("button", { name: "Listo" }));
    expect(card()).toHaveAccessibleName("Escenario: Patio nocturno. Cambiarlo");
    expect(card()).toHaveFocus();
    await user.click(screen.getByRole("button", { name: "Empezar" }));
    await tick(300);
    expect(screen.getByTestId("stage")).toHaveAttribute("data-venue", "patio");
  });

  it("the one that there was waits while they sing without one", async () => {
    const { user } = await open(undefined, "terrace");
    await user.click(radio("Sin escenario"));
    expect(radio("Terraza de piedra")).not.toBeChecked();
    expect(useSinging.getState()).toMatchObject({ stage: false, venue: "terrace" });
    await user.click(radio("Terraza de piedra"));
    expect(useSinging.getState()).toMatchObject({ stage: true, venue: "terrace" });
  });

  it("F2: one that is not there gives way to the theater", async () => {
    await open(undefined, "gone-7");
    expect(radio("Teatro de papel")).toBeChecked();
  });

  it("F10: one that can't be read gives way to the theater, and can be downloaded again", async () => {
    const app = await open((a) => a.be.karaoke.venues.damage("muelle-31"), "muelle-31");
    expect(radio("Muelle")).toBeDisabled();
    expect(radio("Muelle")).toHaveAccessibleDescription("Su dibujo está dañado");
    expect(radio("Teatro de papel")).toBeChecked();
    await press(app, "Ficha de Muelle");
    expect(win("Muelle")).toHaveTextContent("Descárgalo otra vez para usarlo.");
    await press(app, "Descargar Muelle");
    await app.tick(600);
    await press(app, "Volver");
    // It is still the one that was chosen.
    expect(radio("Muelle")).toBeChecked();
  });

  it("F10: one that can't come back can only be removed", async () => {
    const app = await open((a) => a.be.karaoke.venues.damage("duna-30"));
    await press(app, "Ficha de Duna");
    expect(screen.queryByRole("button", { name: /^(Descargar|Elegir) Duna/ })).toBeNull();
    await press(app, "Quitar Duna");
    expect(win("Duna")).toHaveTextContent("¿Quitar Duna? No podrás descargarlo otra vez.");
    await press(app, "Quitar");
    await app.tick();
    expect(names()).not.toContain("Duna");
  });
});

describe("the gallery", () => {
  it("F3: each one can be downloaded, updated or chosen", async () => {
    const app = await gallery();
    expect(offer("Muelle")).toHaveTextContent("De Ana · Ya lo tienes");
    expect(offer("Faro")).toHaveTextContent("De Eva · 242,5 KiB");
    // F4: the one that was withdrawn is not offered.
    expect(within(win("Más escenarios")).queryByText("Duna")).toBeNull();

    await press(app, "Descargar Faro");
    await app.tick(600);
    await press(app, "Elegir Faro");
    expect(screen.getByRole("button", { name: "Faro: elegido" })).toBeInTheDocument();
    expect(card()).toHaveAccessibleName("Escenario: Faro. Cambiarlo");
    await press(app, "Actualizar Invernadero");
    await app.tick(600);
    expect(screen.getByRole("button", { name: "Elegir Invernadero" })).toBeInTheDocument();
    await press(app, "Volver");
    expect(names()).toContain("Faro");
  });

  it("F3: an update that fails leaves the one that there was", async () => {
    const app = await gallery((a) => a.be.karaoke.venues.setGetFails("gallery_unreachable"));
    await press(app, "Actualizar Invernadero");
    await app.tick(600);
    expect(screen.getByRole("alert")).toHaveTextContent("Invernadero");
    await press(app, "Volver");
    expect(radio("Invernadero")).toBeEnabled();
    expect(useVenues.getState().mine!.find((one) => one.data.name === "Invernadero")!.version).toBe(
      1,
    );
  });

  it("F6: the card says who drew it and under what license, and can be reported", async () => {
    const app = await gallery();
    await press(app, "Ficha de Faro");
    expect(win("Faro")).toHaveTextContent("AutorEva");
    expect(win("Faro")).toHaveTextContent("CC BY 4.0");
    await press(app, "Reportar");
    await app.tick();
    expect(calls(app.be, "karaoke_venue_report")[0].args).toEqual({ id: "faro-35" });
  });

  it("with none in it, it says how to be the first one", async () => {
    await gallery((a) => a.be.karaoke.venues.setGallery([]));
    expect(win("Más escenarios")).toHaveTextContent("Todavía no hay escenarios");
  });

  it("what others wrote is text and nothing else", async () => {
    const markup = "<img src=x onerror=alert(1)>";
    await gallery((a) => a.be.karaoke.venues.setGallery([{ ...VENUE_SEED[2], name: markup }]));
    expect(offer(markup).querySelector("img")).toBeNull();
  });
});

describe("what stays in memory", () => {
  it("once the window is closed, only the stage that was chosen", async () => {
    const app = await open(undefined, "muelle-31");
    const asked = (id: string) =>
      calls(app.be, "karaoke_venue_sheet").filter(({ args }) => args?.id === id).length;
    expect([asked("muelle-31"), asked("invernadero-32")]).toEqual([1, 1]);
    await press(app, "Listo");
    await app.user.click(card());
    await app.tick();
    expect([asked("muelle-31"), asked("invernadero-32")]).toEqual([1, 2]);
  });
});

describe("the small pictures of the gallery", () => {
  it("P5: four at once at most, each one once, and none after the window is closed", async () => {
    const seeds = Array.from({ length: 9 }, (_, i) => ({ ...VENUE_SEED[2], id: `uno-${i}` }));
    const app = await gallery((a) => a.be.karaoke.venues.setGallery(seeds));
    const asked = () => calls(app.be, "karaoke_venue_small").length;
    expect(asked()).toBe(9);
    const { one } = useVenues.getState().gallery![0];
    await act(async () => void (await smallOf(one)));
    expect(asked()).toBe(9);

    const waiting: (() => void)[] = [];
    const sheet = new ArrayBuffer(4);
    vi.spyOn(app.be.karaoke.venues, "handle").mockImplementation(
      () => new Promise((done) => waiting.push(() => done(sheet))),
    );
    act(() => forgetSeen(null));
    const all = useVenues.getState().gallery!.map((it) => smallOf(it.one).catch(() => null));
    await app.tick();
    expect(waiting).toHaveLength(4);
    act(() => waiting[0]());
    await app.tick();
    expect(waiting).toHaveLength(5);
    act(() => forgetSeen(null));
    act(() => waiting.forEach((done) => done()));
    await act(async () => void (await Promise.all(all)));
    // The four that were still waiting are not asked for.
    expect(waiting).toHaveLength(5);
  });
});

describe("drawing one", () => {
  const trial = async (app: Harness, name = "Probar mi carpeta") => {
    await press(app, name);
    await app.tick(500);
  };

  it("saves the template, tries the folder on its stage and sends it", async () => {
    const app = await own();
    const view = win("Crear el mío");
    expect(screen.getByRole("button", { name: "Enviar a la galería" })).toBeDisabled();
    await press(app, "Guardar plantilla");
    await app.tick();
    expect(view).toHaveTextContent(/Se guardó en: C:\\Users/);
    await trial(app);
    expect(view).toHaveTextContent("Mi escenario, de Ana");
    expect(screen.getByTestId("stage")).toHaveAttribute("data-venue", "mine");
    await press(app, "Enviar a la galería");
    await app.tick();
    expect(calls(app.be, "karaoke_venue_send")).toHaveLength(1);
    await press(app, "Volver");
    expect(radio("Mi escenario")).toHaveAccessibleDescription("De tu carpeta");
    await app.user.click(radio("Mi escenario"));
    expect(card()).toHaveAccessibleName("Escenario: Mi escenario. Cambiarlo");
  });

  const faults = Object.keys(es.karaoke.venues.fault) as VenueFault[];
  it("F5: there are nine faults", () => {
    const all: Record<VenueFault, true> = {
      ...{ missing: true, format: true, size: true, empty: true, edge: true, outside: true },
      ...{ data: true, text: true, gap: true },
    };
    expect([...faults].sort()).toEqual(Object.keys(all).sort());
  });
  it.each(faults)("F5: the fault «%s» has words of its own", async (fault) => {
    const app = await own((a) => a.be.karaoke.venues.setFault(fault, "valance"));
    await trial(app);
    const { title, body } = es.karaoke.venues.fault[fault];
    const view = win("Crear el mío");
    expect(view).toHaveTextContent(
      title.replace("{{piece}}", "la cenefa").replace("{{Piece}}", "La cenefa"),
    );
    expect(view).toHaveTextContent(body);
    expect(view).not.toHaveTextContent("{{");
    expect(screen.queryByTestId("stage")).toBeNull();
  });

  it("every piece has a name", () => {
    const pieces: Record<VenuePiece | "some", true> = {
      ...{ sky: true, curtain: true, side: true, valance: true, floor: true, bloom: true },
      ...{ branch: true, lampA: true, lampB: true, petalA: true, petalB: true, some: true },
    };
    expect(Object.keys(es.karaoke.venues.piece).sort()).toEqual(Object.keys(pieces).sort());
  });
});

describe("the pictures", () => {
  const during = async (ms: number) => {
    const before = drawn;
    await act(() => vi.advanceTimersByTimeAsync(ms).then(() => {}));
    return drawn - before;
  };
  /** The card of a stage, and time that only goes when it is told to. */
  const looking = async () => {
    await open(undefined, "patio");
    vi.useFakeTimers();
    act(() => (document.activeElement as HTMLElement).blur());
    return radio("Terraza de piedra").closest(".card")!;
  };
  afterEach(() => void vi.useRealTimers());

  it("only move while somebody looks at them, and not for long", async () => {
    const terrace = await looking();
    await during(100);
    expect(await during(500)).toBe(0);
    fireEvent.pointerEnter(terrace);
    expect(await during(500)).toBeGreaterThan(100);
    fireEvent.pointerLeave(terrace);
    await during(100);
    expect(await during(500)).toBe(0);
    fireEvent.pointerEnter(terrace);
    await during(5000);
    expect(await during(500)).toBe(0);
  });

  it("are still for who asked for less motion", async () => {
    const terrace = await looking();
    vi.spyOn(window, "matchMedia").mockReturnValue({ matches: true } as MediaQueryList);
    fireEvent.pointerEnter(terrace);
    await during(100);
    expect(await during(500)).toBe(0);
  });
});
