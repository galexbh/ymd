// The stage in the running app. There is no canvas here, so there is one that only counts.
import { act, cleanup, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { calls, renderApp, type Harness } from "../../../../app/__tests__/harness";
import { loadArt } from "../../../../ipc/mock/art";
import { api } from "../../../../ipc/commands";
import type { SingOrder } from "../../../../ipc/types";
import { useSinging } from "../../../../store/singing";
import { VENUES } from "../../../../store/venues";
import { Singer } from "../../singer";
import { Show } from "../show";

const drawn = { pictures: 0 };
/** How many frames of the screen are lost for each one that is seen. */
let lost = 0;
/** The screen shows 120 frames a second. */
let fast = false;

beforeAll(loadArt);
beforeEach(() => {
  drawn.pictures = 0;
  lost = 0;
  fast = false;
  const paints = (canvas: HTMLCanvasElement) =>
    new Proxy({} as Record<string, unknown>, {
      get: (kept, name: string) => {
        if (name in kept) return kept[name];
        if (name === "canvas") return canvas;
        if (name.startsWith("create")) return () => ({ addColorStop: () => {} });
        return () => void (name === "drawImage" && drawn.pictures++);
      },
      set: (kept, name: string, value) => {
        kept[name] = value;
        return true;
      },
    });
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(function (
    this: HTMLCanvasElement,
  ) {
    return paints(this) as never;
  });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue(
    new DOMRect(0, 0, 1180, 473),
  );
  HTMLImageElement.prototype.decode = () => Promise.resolve();
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  delete (HTMLImageElement.prototype as Partial<HTMLImageElement>).decode;
  localStorage.clear();
});

const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms).then(() => {}));
const theater = () => screen.queryByTestId("stage");
const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const points = () => screen.getByTestId("sing-points").firstElementChild!.textContent;

async function sing(cast: string[], choices: { stage?: boolean; venue?: string | null } = {}) {
  const { be } = await renderApp({ clock: "real", karaoke: "songs", route: "karaoke" });
  act(() => useSinging.setState({ cast, stage: true, venue: null, ...choices }));
  const song = await screen.findByRole("button", { name: /^Taller Kirie/ });
  vi.useFakeTimers();
  const next = window.requestAnimationFrame;
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((frame) => {
    if (fast) return setTimeout(() => frame(performance.now()), 1000 / 120) as never;
    let left = lost;
    const skip = (now: number): unknown => (left-- > 0 ? next(skip) : frame(now));
    return next(skip);
  });
  fireEvent.click(song);
  await wait(0);
  press("Empezar");
  await wait(300 + 3 * 600 + 50);
  return be;
}
async function toTheEnd(be: Harness["be"]) {
  const { runId } = be.snapshot().karaoke.sing!;
  await act(() => api.karaokeOrder(runId, { do: "seek", ms: 60_000 }).then(() => {}));
  await wait(2200);
}

describe("the stage", () => {
  it("is drawn while they sing, and goes with the turns", async () => {
    const be = await sing(["Ana", "Luis"]);
    expect(theater()).toHaveAttribute("data-scene", "song");
    const before = drawn.pictures;
    await wait(500);
    expect(drawn.pictures).toBeGreaterThan(before + 100);
    await toTheEnd(be);
    expect(theater()).toHaveAttribute("data-scene", "turn");
    press("Saltar turno");
    await wait(0);
    expect(theater()).toHaveAttribute("data-scene", "results");
    expect(screen.getAllByRole("img", { name: /de 5 estrellas$/ }).length).toBeGreaterThan(1);
  });

  it("gives the same place to those who are even", async () => {
    const goes = vi.spyOn(Show.prototype, "go");
    const be = await sing(["Ana", "Luis"]);
    await toTheEnd(be);
    press("Empezar");
    await wait(300 + 3 * 600 + 50);
    await toTheEnd(be);
    expect(screen.getByRole("group", { name: "Resultados" })).toHaveTextContent("Hay empate");
    expect(goes).toHaveBeenLastCalledWith({ at: "results", first: [0, 1], record: true });
  });

  it("goes on by itself between two turns, and then it rests", async () => {
    const be = await sing(["Ana", "Luis"]);
    await toTheEnd(be);
    const during = async (ms: number) => {
      const before = drawn.pictures;
      await wait(ms);
      return drawn.pictures - before;
    };
    // The goodbye, the curtain, and the one who comes in front of it.
    for (let second = 0; second < 5; second++) expect(await during(1000)).toBeGreaterThan(100);
    await wait(15_000);
    expect(await during(1000)).toBe(0);
  });

  it("draws nothing once a pause has settled", async () => {
    await sing(["Ana"]);
    fireEvent.click(screen.getByTestId("sing-pause"));
    await wait(2500);
    const before = drawn.pictures;
    await wait(2000);
    expect(drawn.pictures).toBe(before);
  });

  it("is not there if they don't want it, and the rest is", async () => {
    await sing(["Ana"], { stage: false });
    expect(theater()).toBeNull();
    expect(screen.getByTestId("notes")).toBeInTheDocument();
    expect(screen.getByTestId("sing-line")).toBeInTheDocument();
    expect(points()).toBe("0");
  });

  it("goes on where it was after a long pause", async () => {
    await sing(["Ana"]);
    const streak = () => screen.getByRole("img", { name: /^Racha de/ });
    await wait(14_000);
    const before = streak().getAttribute("aria-label");
    expect(before).not.toBe("Racha de 0 líneas");
    fireEvent.click(screen.getByTestId("sing-pause"));
    // So long that ymd closes the song, and opens it again to go on.
    await wait(31_000);
    press("Seguir");
    await wait(300);
    expect(streak()).toHaveAttribute("aria-label", before);
  });

  it("does not wait for the cover of the song", async () => {
    HTMLImageElement.prototype.decode = function () {
      return this.src.startsWith("blob:") ? Promise.resolve() : new Promise(() => {});
    };
    await sing(["Ana"]);
    expect(drawn.pictures).toBeGreaterThan(100);
  });

  it("draws nothing when there is no room, and the song goes on", async () => {
    vi.mocked(HTMLElement.prototype.getBoundingClientRect).mockReturnValue(
      new DOMRect(0, 0, 1180, 2),
    );
    await sing(["Ana"]);
    expect(screen.getByTestId("sing").dataset.phase).toBe("playing");
    // Only the portrait from before the song.
    expect(drawn.pictures).toBe(2);
  });

  it("does not ask for a pulse that nobody would follow", async () => {
    const be = await sing(["Ana"], { stage: false });
    expect(calls(be, "karaoke_pulse")).toHaveLength(0);
  });

  it("does not stop the song if its pulse can't be read", async () => {
    vi.spyOn(api, "karaokePulse").mockRejectedValue(new Error("damaged"));
    await sing(["Ana"]);
    expect(screen.getByTestId("sing").dataset.phase).toBe("playing");
    expect(theater()).toBeInTheDocument();
  });

  it("does not stop the song if Karaoke can't leave its drawings", async () => {
    HTMLImageElement.prototype.decode = () => Promise.reject(new Error("damaged"));
    await sing(["Ana"]);
    expect(screen.getByTestId("sing").dataset.phase).toBe("playing");
    expect(screen.getByTestId("notes")).toBeInTheDocument();
    expect(drawn.pictures).toBe(0);
  });
});

describe("a computer that can't keep up", () => {
  it("loses the scenery first and then the characters, is told, and gets them back later", async () => {
    const be = await sing(["Ana", "Luis"]);
    lost = 2;
    expect(theater()).toHaveAttribute("data-decor", "true");
    await wait(3500);
    expect(theater()).toHaveAttribute("data-decor", "false");
    expect(screen.getByText(/^Se apagó el decorado/)).toHaveAttribute("role", "status");
    await wait(3500);
    expect(theater()).toBeNull();
    expect(screen.getByText(/^Se apagó el escenario/)).toBeInTheDocument();
    expect(screen.getByTestId("notes")).toBeInTheDocument();

    // It does not come back in the same song, though now it could.
    lost = 0;
    await wait(9000);
    expect(screen.queryByText(/^Se apagó/)).toBeNull();
    await toTheEnd(be);
    press("Empezar");
    await wait(2500);
    expect(theater()).toBeNull();
    // What was chosen is as it was: the next song has a stage.
    expect(useSinging.getState().stage).toBe(true);
  });
});

it("a screen that shows 120 frames a second is not twice the work", async () => {
  const heard = vi.spyOn(Singer.prototype, "heard");
  const during = async (ms: number) => {
    heard.mockClear();
    await wait(ms);
    return heard.mock.calls.length;
  };
  await sing(["Ana"]);
  const usual = await during(2000);
  fast = true;
  await wait(100);
  expect(usual).toBeGreaterThan(100);
  expect(Math.abs((await during(2000)) / usual - 1)).toBeLessThan(0.15);
});

it("a screen that shows few frames keeps its stage", async () => {
  lost = 1;
  await sing(["Ana"]);
  await wait(8000);
  expect(theater()).toHaveAttribute("data-decor", "true");
});

it("how a line went is not said again when the stage goes away", async () => {
  await sing(["Ana"]);
  const verdict = () => screen.queryByTestId("verdict");
  lost = 2;
  while (theater()?.dataset.decor !== "false") await wait(100);
  while (theater()) {
    lost = verdict() ? 2 : 0;
    await wait(100);
  }
  expect(verdict()).toBeNull();
  // And the next one is.
  lost = 0;
  await wait(9000);
  expect(verdict()).toBeInTheDocument();
});

describe("the show never changes the score", () => {
  it("the same song has the same points and the same orders in any stage, and without it", async () => {
    const play = async (stage: boolean, venue: string | null = null) => {
      const be = await sing(["Ana"], { stage, venue });
      await wait(9000);
      const seen = points();
      const orders = calls(be, "karaoke_order").map((c) => (c.args!.order as SingOrder).do);
      const told = calls(be, "karaoke_sing").map((c) => c.args!.request);
      cleanup();
      vi.mocked(window.requestAnimationFrame).mockRestore();
      vi.useRealTimers();
      return { seen, orders, told };
    };
    const withIt = await play(true);
    expect(withIt.seen).not.toBe("0");
    for (const { id } of VENUES) expect(await play(true, id), id).toEqual(withIt);
    expect(await play(false)).toEqual(withIt);
  });

  it("nothing of the stage can give an order", () => {
    const sources = import.meta.glob<string>("../*.{ts,tsx}", {
      query: "?raw",
      import: "default",
      eager: true,
    });
    expect(Object.keys(sources).length).toBeGreaterThan(10);
    for (const [name, source] of Object.entries(sources)) {
      expect(source, name).not.toMatch(/ipc\/(?!types")|\.order\(|store\/karaoke/);
    }
  });
});
