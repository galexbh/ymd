// The window of stages in the running app. There is no canvas here, so there is one that only counts:
// what each stage looks like is seen in e2e/venues.spec.ts.
import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderApp } from "../../../../app/__tests__/harness";
import { useNav } from "../../../../store/nav";
import { useSinging } from "../../../../store/singing";

let drawn = 0;
beforeEach(() => {
  drawn = 0;
  const gradient = { addColorStop: () => {} };
  const brush = new Proxy({} as Record<string, unknown>, {
    get: (kept, name: string) => {
      if (name in kept) return kept[name];
      if (name.startsWith("create")) return () => gradient;
      return () => void (name === "drawImage" && drawn++);
    },
    set: (kept, name: string, value) => {
      kept[name] = value;
      return true;
    },
  });
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(brush as never);
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue(
    new DOMRect(0, 0, 320, 160),
  );
  HTMLImageElement.prototype.decode = () => Promise.resolve();
});
afterEach(() => {
  vi.restoreAllMocks();
  delete (HTMLImageElement.prototype as Partial<HTMLImageElement>).decode;
  localStorage.clear();
});

const card = () => screen.getByRole("button", { name: /^Escenario: / });
const win = () => screen.getByRole("dialog", { name: "Escenarios" });
const radio = (name: string) => within(win()).getByRole<HTMLInputElement>("radio", { name });

/** In «Antes de cantar», with the window of stages open. */
async function open(choices: Partial<ReturnType<typeof useSinging.getState>> = {}) {
  const app = await renderApp({ karaoke: "songs", route: "karaoke" });
  const { itemId } = app.be.snapshot().karaoke.songs[0];
  act(() => {
    useSinging.setState({ stage: true, venue: null, ...choices });
    useNav.getState().openSong("before", itemId);
  });
  await app.tick();
  await app.user.click(card());
  await app.tick();
  return app;
}

describe("the stages", () => {
  it("are three, and singing without one is another choice", async () => {
    await open();
    const all = within(win()).getAllByRole<HTMLInputElement>("radio");
    expect(all.map((one) => one.labels![0].title)).toEqual([
      "Teatro de papel · Viene con ymd",
      "Patio nocturno · Viene con ymd",
      "Terraza de piedra · Viene con ymd",
      "Sin escenario · Solo la letra, las notas y los puntos",
    ]);
    expect(radio("Teatro de papel")).toBeChecked();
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
    const { user } = await open({ venue: "terrace" });
    await user.click(radio("Sin escenario"));
    expect(radio("Terraza de piedra")).not.toBeChecked();
    expect(useSinging.getState()).toMatchObject({ stage: false, venue: "terrace" });
    await user.click(radio("Terraza de piedra"));
    expect(useSinging.getState()).toMatchObject({ stage: true, venue: "terrace" });
  });

  it("one that is not there gives way to the theater", async () => {
    await open({ venue: "gone-7" });
    expect(radio("Teatro de papel")).toBeChecked();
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
    await open({ venue: "patio" });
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
