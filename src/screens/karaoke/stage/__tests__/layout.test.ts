import { describe, expect, it } from "vitest";
import { INCLUDED } from "../../../../store/characters";
import { REST } from "../gestures";
import { REACH, aloneIn, evenIn, layoutOf, type Box, type Spot } from "../layout";
import { assemble } from "../skeleton";

// What is left for the theater in each window: 880×560, 1180×760, 1920×1080, and with large text.
const SIZES = [
  [880, 245],
  [1180, 473],
  [1920, 707],
  [880, 150],
  [3840, 1500],
];
const CASTS = [0, 1, 2, 3];
const cases = SIZES.flatMap(([w, h]) => CASTS.map((waiting) => ({ w, h, waiting })));

const inside = ({ x, y, w, h }: Box, { w: wide, h: high }: { w: number; h: number }) =>
  x >= 0 && y >= 0 && x + w <= wide && y + h <= high;
const right = ({ x, h }: Spot) => x + REACH.right * h;

describe.each(cases)("a stage of $w×$h with $waiting who wait", ({ w, h, waiting }) => {
  const layout = layoutOf(w, h, waiting);
  const { notes, lead, poster } = layout;

  it("nobody is over the notes", () => {
    expect(right(lead)).toBeLessThanOrEqual(notes.x);
    for (const spot of layout.waiting) {
      const under = spot.y - spot.h >= notes.y + notes.h;
      expect(under || right(spot) <= notes.x).toBe(true);
    }
    if (poster) expect(poster.y).toBeGreaterThanOrEqual(notes.y + notes.h);
  });

  it("everything is in it, and who sings has a column of 30 %", () => {
    expect(inside(notes, layout)).toBe(true);
    expect(lead.x - REACH.left * lead.h).toBeGreaterThanOrEqual(0);
    expect(lead.y - lead.h).toBeGreaterThanOrEqual(0);
    expect((REACH.left + REACH.right) * lead.h).toBeLessThanOrEqual(0.3 * w + 0.01);
  });

  it("everybody has a place of their own", () => {
    expect(layout.waiting).toHaveLength(waiting);
    expect(layout.others).toHaveLength(waiting);
    const across = [lead, ...layout.waiting].map((spot) => spot.x).sort((a, b) => a - b);
    const gaps = across.slice(1).map((x, i) => x - across[i]);
    expect(Math.min(...gaps, w)).toBeGreaterThan(0.05 * w);
  });
});

describe.each(SIZES)("those who are even, in a stage of %i×%i", (w, h) => {
  it.each([2, 3, 4])("%i fit one after the other, in the half that the results leave", (count) => {
    const { front, behind } = evenIn(layoutOf(w, h, 3), count);
    expect([front.length, behind.length]).toEqual([count, 4 - count]);
    expect(new Set(front.map((spot) => `${spot.y} ${spot.h}`)).size).toBe(1);
    expect(front[0].x - REACH.left * front[0].h).toBeGreaterThanOrEqual(0);
    expect(Math.max(...[...front, ...behind].map(right))).toBeLessThanOrEqual(0.49 * w);
    front.slice(1).forEach((spot, i) => {
      expect(spot.x - REACH.left * spot.h).toBeGreaterThanOrEqual(right(front[i]) - 0.01);
    });
    for (const spot of behind) expect(spot.h).toBeLessThan(front[0].h);
  });
});

it("who sings is the one that shrinks when there is little room", () => {
  const heights = [900, 500, 300, 160].map((h) => layoutOf(1200, h, 0));
  const tall = heights.map(({ lead }) => lead.h);
  expect(tall).toEqual([...tall].sort((a, b) => b - a));
  expect(new Set(heights.map(({ notes }) => notes.w)).size).toBe(1);
});

it.each([
  [364, 336],
  [406, 512],
  [560, 224],
])("whoever is alone in %i×%i is in the middle, whole and big", (w, h) => {
  const { lead, waiting } = aloneIn(w, h);
  expect(lead.x).toBe(w / 2);
  expect(lead.x - REACH.left * lead.h).toBeGreaterThanOrEqual(0);
  expect(lead.y - lead.h).toBeGreaterThanOrEqual(0);
  expect(lead.y).toBeLessThanOrEqual(h);
  expect(lead.h).toBeGreaterThanOrEqual(Math.min(0.7 * h, (0.45 * w) / REACH.left));
  expect(waiting).toEqual([]);
});

it.each(INCLUDED)("$id fits in the room that the layout gives", ({ data }) => {
  const placed = assemble(data, REST);
  const reach = placed.map(({ piece, x }) => {
    const { w, scale } = data.pieces[piece];
    return { left: x - (w * scale) / 2, right: x + (w * scale) / 2 };
  });
  expect(Math.min(...reach.map(({ left }) => left))).toBeGreaterThan(-REACH.left * data.tall);
  expect(Math.max(...reach.map(({ right }) => right))).toBeLessThan(REACH.right * data.tall);
});
