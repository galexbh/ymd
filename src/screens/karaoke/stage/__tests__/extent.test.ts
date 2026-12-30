// Nobody gets to the notes, however they were drawn (F7).
import { describe, expect, it } from "vitest";
import { INCLUDED } from "../../../../store/characters";
import type { Character, Piece, PieceName } from "../characters";
import { drawCharacter, sizeOf } from "../drawing";
import { acting, extentOf, fitOf } from "../extent";
import { REST } from "../gestures";
import { layoutOf } from "../layout";
import { Puppet } from "../puppet";

const [kiri, amate] = INCLUDED.map(({ data }) => data);

/** The cells of the sheet that is painted: how wide each one is, and where it joins the body. */
const CELLS: Record<PieceName, [w: number, x: number, y: number]> = {
  head: [640, 320, 540],
  torso: [512, 256, 500],
  legR: [448, 200, 90],
  legL: [448, 248, 90],
  armR: [400, 200, 90],
  armL: [400, 200, 90],
  foreR: [400, 200, 550],
  foreL: [400, 200, 90],
};
/** A piece that fills all of its cell: a pixel of the sheet measures two units. */
const whole = (name: PieceName): Piece => {
  const [w, x, y] = CELLS[name];
  return { x: 0, y: 0, w: w / 2, h: 320, scale: 2, pivot: { x: x / 2, y: y / 2 } };
};
/** Kiri, with some pieces as big as they can be. */
const big = (...names: PieceName[]): Character => ({
  ...kiri,
  pieces: { ...kiri.pieces, ...Object.fromEntries(names.map((name) => [name, whole(name)])) },
});
const HEAD = big("head");
/** As tall as that, and narrow. */
const HAT: Character = {
  ...kiri,
  pieces: { ...kiri.pieces, head: { ...whole("head"), w: 160, pivot: { x: 80, y: 270 } } },
};
const ALL = big(...(Object.keys(CELLS) as PieceName[]));

it("measures up to the corners of each piece, also turned and in a mirror", () => {
  const { up, right } = extentOf(HEAD, [REST]);
  const { neck } = kiri.joints;
  const hip = kiri.leg * Math.cos((REST.spread * Math.PI) / 180);
  expect(up * kiri.tall).toBeCloseTo(hip - neck.y + 540);
  expect(right * kiri.tall).toBeCloseTo(neck.x + 320);
  const turned = extentOf(HEAD, [{ ...REST, head: 20 }]);
  expect(turned.right).toBeGreaterThan(right);
  const { foreL } = kiri.pieces;
  const mirror = { ...kiri, pieces: { ...kiri.pieces, foreL: { ...foreL, flip: true } } };
  const wider = (2 * foreL.pivot.x - foreL.w) * foreL.scale;
  const [there, here] = [mirror, kiri].map((who) => extentOf(who, [REST]).left * kiri.tall);
  expect(Math.abs(there - here)).toBeGreaterThan(0.8 * Math.abs(wider));
});

it("those of ymd are as big as the layout says, to the last pixel", () => {
  for (const who of [kiri, amate]) {
    expect(fitOf(who)).toBe(1);
    expect(sizeOf(who, 354.75)).toBe((354.75 / who.tall) * who.pieces.torso.scale);
  }
  // So is whoever takes less room than them.
  const { head } = kiri.pieces;
  const small = { ...kiri, pieces: { ...kiri.pieces, head: { ...head, scale: 1.2 } } };
  expect(fitOf(small)).toBe(1);
});

it("one with a big head is only a bit smaller", () => {
  expect(fitOf(HEAD)).toBeLessThan(1);
  expect(fitOf(HEAD)).toBeGreaterThan(0.8);
  expect(fitOf(ALL)).toBeLessThan(fitOf(HEAD));
  expect(fitOf(ALL)).toBeGreaterThan(0.5);
});

it("one that is only big with the arms up is smaller too", () => {
  const long = { ...whole("foreL"), w: 60, h: 260, pivot: { x: 30, y: 45 } };
  const who = { ...kiri, pieces: { ...kiri.pieces, foreL: long } };
  const [still, hers] = [who, kiri].map((one) => extentOf(one, [REST]));
  expect(still.right).toBe(hers.right);
  expect(still.up).toBe(hers.up);
  expect(fitOf(who)).toBeLessThan(0.95);
});

it("is drawn at the size that fits", () => {
  const drawnAt = (who: Character) => {
    const scales: number[] = [];
    const x = new Proxy({} as Record<string, unknown>, {
      get: (_, name) => (name === "scale" ? (by: number) => scales.push(by) : () => {}),
      set: () => true,
    });
    const sheet = { image: new Image(), scale: 1 };
    drawCharacter(x as never, sheet, who, REST, { x: 0, y: 0 }, 300, "");
    return scales[0];
  };
  expect(drawnAt(kiri)).toBe(300 / kiri.tall);
  expect(drawnAt(HEAD)).toBeCloseTo((300 / HEAD.tall) * fitOf(HEAD));
  // And its picture is made for that size.
  expect(sizeOf(HEAD, 300)).toBeCloseTo(drawnAt(HEAD) * HEAD.pieces.torso.scale);
});

// What is left for the theater in each window: 880×560, 1180×760, 1920×1080, and with large text.
const SIZES = [
  [880, 245],
  [1180, 473],
  [1920, 707],
  [880, 150],
  [3840, 1500],
];
describe.each([
  ["Kiri", kiri],
  ["Amate", amate],
  ["one with a big head", HEAD],
  ["one with a tall hat", HAT],
  ["one with a big sleeve", big("armR")],
  ["one that fills every cell", ALL],
])("%s", (_, who) => {
  const fit = fitOf(who);
  const singing = extentOf(who, acting());
  const waits = new Puppet(0, false);
  const listening = [0, 1].flatMap((drop) =>
    [-1, 1].map((side) => {
      waits.update(1, { groove: { drop, side, power: 1 }, voice: 0, pitch: 0 });
      return waits.pose;
    }),
  );
  const quiet = extentOf(who, [{ ...REST, rest: 1 }, ...listening]);

  it("takes no more room than those of ymd", () => {
    const [one, other] = [kiri, amate].map((it) => extentOf(it, acting()));
    for (const side of ["left", "right", "up"] as const) {
      expect(singing[side] * fit).toBeLessThanOrEqual(Math.max(one[side], other[side]) + 1e-9);
    }
  });

  it.each(SIZES)("never gets to the notes at %i×%i, whatever it does", (w, h) => {
    for (const waiting of [0, 1, 2, 3]) {
      const { lead, notes, waiting: others } = layoutOf(w, h, waiting);
      expect(lead.x + singing.right * fit * lead.h).toBeLessThanOrEqual(notes.x);
      expect(lead.y - singing.up * fit * lead.h).toBeGreaterThanOrEqual(0);
      for (const spot of others) {
        const under = spot.y - quiet.up * fit * spot.h >= notes.y + notes.h;
        const beside = spot.x + quiet.right * fit * spot.h <= notes.x;
        expect(under || beside).toBe(true);
      }
    }
  });
});
