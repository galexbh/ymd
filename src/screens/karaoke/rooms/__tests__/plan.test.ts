import { describe, expect, it } from "vitest";
import { INCLUDED } from "../../../../store/characters";
import { LAMPS, QUIET, doorOf, lookOf, middleOf, planOf, type Scene, type Standing } from "../plan";

// What is left for the wings in each window: 880×560, 1180×760, 1920×1080, and in one that is wider.
const SIZES = [
  [600, 176],
  [832, 230],
  [1000, 430],
  [1740, 750],
  [3400, 1300],
];
// Once it is full there is nobody to invite, and nothing to press.
const ROOMS = [0, 1, 2, 5, 6, 7, 8].flatMap((people) =>
  people < 8 ? [true, false].map((ticket) => ({ people, ticket })) : [{ people, ticket: false }],
);
const cases = SIZES.flatMap(([w, h]) => ROOMS.map((room) => ({ w, h, ...room })));

describe.each(cases)("wings of $w×$h with $people people (ticket: $ticket)", (at) => {
  const plan = planOf(at.w, at.h, at.people, at.ticket);

  it("has a place for everybody, between the stage and the door", () => {
    expect(plan.opening + plan.slots * plan.column + plan.door).toBeCloseTo(at.w);
    expect(plan.slots).toBeGreaterThanOrEqual(Math.max(1, at.people));
    expect(middleOf(plan, 0)).toBeGreaterThan(plan.opening);
    expect(middleOf(plan, plan.slots - 1)).toBeLessThan(at.w - plan.door);
  });

  it("leaves room for what there is to press", () => {
    if (at.ticket) expect(plan.door).toBeGreaterThanOrEqual(190);
    if (at.w >= 832) expect(plan.column).toBeGreaterThanOrEqual(78);
  });

  it("has a whole door, but for a crowd", () => {
    const { middle, wide, high } = doorOf(plan);
    expect(high).toBeLessThan(at.h);
    if (at.people <= 5 || at.ticket || at.w > 1700)
      expect(middle + wide / 2).toBeLessThanOrEqual(at.w - 8);
  });
});

it("leaves more room for what is said when the letters are larger", () => {
  const [usual, large] = [1, 1.5].map((letters) => planOf(840, 230, 4, true, letters));
  expect(large.door).toBeGreaterThan(usual.door * 1.3);
  expect(usual.brief).toBe(false);
  expect(large.brief).toBe(true);
  for (const people of [1, 4, 7]) {
    const { opening, slots, column, door } = planOf(840, 230, people, true, 1.5);
    expect(opening + slots * column + door).toBeCloseTo(840);
    expect(column).toBeGreaterThan(60);
  }
});

it("gives a wide place to each one while they are few", () => {
  // Under it go their number, their name, who is «you» and the way to their menu.
  for (const w of [773, 940, 1180, 1740]) {
    for (const ticket of [true, false]) {
      expect(planOf(w, 330, 2, ticket).column).toBeGreaterThanOrEqual(176);
    }
  }
  expect(planOf(940, 330, 2, true, 1.5).column).toBeGreaterThan(150);
});

it("marks no more places than people fit in a room", () => {
  expect(planOf(3400, 1300, 1, false).slots).toBe(8);
});

describe("what is drawn", () => {
  const [kiri, amate] = INCLUDED;
  const ana: Standing = { id: 0, who: kiri, lit: true, bright: true, away: false };
  const luis: Standing = { ...ana, id: 1, who: amate };
  const scene: Scene = { ...QUIET, people: [ana, luis] };
  const plan = planOf(1000, 430, 2, false);
  const look = lookOf(scene, plan);

  it("is the same while nothing changes", () => {
    expect(lookOf({ ...scene, people: [{ ...ana }, { ...luis }] }, { ...plan })).toBe(look);
  });

  it.each<[string, Partial<Scene>]>([
    ["who goes first", { people: [luis, ana] }],
    ["somebody who is not ready", { people: [ana, { ...luis, lit: false }] }],
    ["somebody in the shade", { people: [ana, { ...luis, bright: false }] }],
    ["somebody who lost the connection", { people: [ana, { ...luis, away: true }] }],
    ["another character", { people: [ana, { ...luis, who: kiri }] }],
    ["somebody at the door", { caller: amate }],
    ["the door", { door: "open" }],
    ["the curtain", { curtain: "open" }],
    ["the lamps", { lamps: LAMPS }],
    ["the street", { view: "outside" }],
    ["a light in the street", { outside: { lamp: true, who: null } }],
    ["somebody in the street", { outside: { lamp: false, who: kiri } }],
  ])("is another one with %s", (_, change) => {
    expect(lookOf({ ...scene, ...change }, plan)).not.toBe(look);
  });

  it("is another one with another size", () => {
    expect(lookOf(scene, planOf(1001, 430, 2, false))).not.toBe(look);
  });
});
