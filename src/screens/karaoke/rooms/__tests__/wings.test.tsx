// The wings on a canvas. There is none here, so there is one that only takes note.
import { act, render, screen } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { INCLUDED, resetCharactersStore } from "../../../../store/characters";
import { loadArt } from "../../../../ipc/mock/art";
import { installMockBackend } from "../../../../ipc/mock";
import { extentOf, fitOf } from "../../stage/extent";
import { REST } from "../../stage/gestures";
import { around } from "../paint";
import { middleOf, planOf, type Scene, type Standing } from "../plan";
import { QUIET, Wings } from "../Wings";

const [kiri, amate] = INCLUDED;
const ana: Standing = { id: 0, who: kiri, lit: true, bright: true, away: false };
const luis: Standing = { ...ana, id: 1, who: amate };
const SCENE: Scene = { ...QUIET, people: [ana, luis] };
const SIZE = { w: 1000, h: 430 };

/** The pictures that were drawn, and where somebody was put. */
const drawn = { pictures: 0, at: [] as number[] };
let still = false;

beforeAll(loadArt);
beforeEach(() => {
  Object.assign(drawn, { pictures: 0, at: [] });
  still = false;
  installMockBackend({ scenario: "complete", clock: "manual" });
  const paints = (canvas: HTMLCanvasElement) =>
    new Proxy({} as Record<string, unknown>, {
      get: (kept, name: string) => {
        if (name in kept) return kept[name];
        if (name === "canvas") return canvas;
        if (name.startsWith("create")) return () => ({ addColorStop: () => {} });
        return (...values: number[]) => {
          if (name === "drawImage") drawn.pictures++;
          if (name === "translate") drawn.at.push(values[0]);
        };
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
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(SIZE.w);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(SIZE.h);
  HTMLImageElement.prototype.decode = () => Promise.resolve();
  vi.spyOn(HTMLImageElement.prototype, "width", "get").mockReturnValue(480);
  vi.spyOn(HTMLImageElement.prototype, "height", "get").mockReturnValue(540);
  const media = window.matchMedia;
  vi.spyOn(window, "matchMedia").mockImplementation((query) => ({
    ...media(query),
    matches: still && query.includes("reduced-motion"),
  }));
  vi.useFakeTimers();
});
afterEach(() => {
  vi.restoreAllMocks();
  resetCharactersStore();
  delete (HTMLImageElement.prototype as Partial<HTMLImageElement>).decode;
});

const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms).then(() => {}));
const during = async (ms: number) => {
  const before = drawn.pictures;
  await wait(ms);
  return drawn.pictures - before;
};
async function open(scene: Scene) {
  const { rerender } = render(<Wings scene={scene} />);
  await wait(500);
  expect(drawn.pictures).toBeGreaterThan(0);
  return (next: Scene) => {
    drawn.at = [];
    rerender(<Wings scene={next} />);
  };
}

describe("the wings", () => {
  it("are still while nothing changes, though somebody else draws the screen again", async () => {
    const show = await open(SCENE);
    expect(vi.getTimerCount()).toBe(0);
    const before = drawn.pictures;
    show({ ...SCENE, people: [{ ...ana }, { ...luis }] });
    expect(await during(1000)).toBe(0);
    expect(drawn.pictures).toBe(before);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("get from one picture to the next in a moment, and rest", async () => {
    const show = await open(SCENE);
    show({ ...SCENE, people: [ana, { ...luis, lit: false, bright: false }] });
    expect(await during(200)).toBeGreaterThan(30);
    await wait(200);
    expect(await during(1000)).toBe(0);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("change at once for who asked for less motion", async () => {
    still = true;
    const show = await open(SCENE);
    const before = drawn.pictures;
    show({ ...SCENE, people: [luis, ana] });
    expect(drawn.pictures).toBeGreaterThan(before);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("bring whoever comes in from the door", async () => {
    const show = await open({ ...SCENE, people: [ana] });
    const plan = planOf(SIZE.w, SIZE.h, 2, false);
    const door = plan.w - plan.door / 2;
    show(SCENE);
    // Until their drawing is here there is nobody to see.
    await wait(0);
    expect(drawn.at).toContain(door);
    await wait(500);
    show({ ...SCENE, door: "open" });
    await wait(500);
    expect(drawn.at).not.toContain(door);
    expect(drawn.at).toContain(middleOf(plan, 1));
  });

  it("say where their columns are, for what goes under each one", async () => {
    render(<Wings scene={SCENE}>{(plan) => <p>{`${plan.slots} places`}</p>}</Wings>);
    await wait(0);
    expect(screen.getByText(/^\d places$/)).toBeInTheDocument();
    expect(screen.getByTestId("wings").style.getPropertyValue("--column")).toMatch(/px$/);
    expect(screen.getByTestId("wings").querySelector("canvas")).toHaveAttribute("aria-hidden");
  });
});

it.each(INCLUDED)("$id is whole in the shade", ({ data }) => {
  const { left, right, up } = extentOf(data, [{ ...REST, rest: 1 }]);
  const place = around(0, 0, 1);
  expect(-place.x).toBeGreaterThan(Math.max(left, right) * fitOf(data));
  expect(-place.y).toBeGreaterThan(up * fitOf(data));
});
