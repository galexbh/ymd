import { describe, expect, it } from "vitest";
import { INCLUDED } from "../../../../store/characters";
import { castOf, type Character, type Point } from "../characters";
import { REST, type Pose } from "../gestures";
import { assemble, turned, type Placed } from "../skeleton";

const piece = (placed: Placed[], name: Placed["piece"]) => placed.find((p) => p.piece === name)!;
const far = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y);

/** Where the microphone ends. */
function micOf(who: Character, placed: Placed[]): Point {
  const forearm = piece(placed, "foreR");
  const mic = turned(who.mic, forearm.turn);
  return { x: forearm.x + mic.x, y: forearm.y + mic.y };
}
function mouthOf({ face }: Character, placed: Placed[]): Point {
  const head = piece(placed, "head");
  const mouth = turned({ x: face.mouth.x * face.scale, y: face.mouth.y * face.scale }, head.turn);
  return { x: head.x + mouth.x, y: head.y + mouth.y };
}
const pose = (changes: Partial<Pose>): Pose => ({ ...REST, ...changes });

describe.each(INCLUDED)("$id", ({ data }) => {
  it("sings with the microphone near the mouth, wherever the body goes", () => {
    for (const changes of [{}, { lean: 6, head: -7 }, { lean: -6, y: -20 }, { x: 12, headY: 8 }]) {
      const placed = assemble(data, pose(changes));
      expect(far(micOf(data, placed), mouthOf(data, placed))).toBeLessThan(110);
    }
  });

  it("never comes apart", () => {
    for (const changes of [
      {},
      { rest: 1 },
      { arm: 168, forearm: 8 },
      { micY: -210 },
      { lean: 24 },
    ]) {
      const placed = assemble(data, pose(changes));
      expect(placed).toHaveLength(8);
      for (const side of ["L", "R"] as const) {
        const elbow = far(piece(placed, `arm${side}`), piece(placed, `fore${side}`));
        expect(elbow).toBeCloseTo(data.arm);
      }
    }
  });

  it("listens with the face in sight", () => {
    const placed = assemble(data, pose({ rest: 1 }));
    const face = mouthOf(data, placed).y;
    expect(piece(placed, "foreR").y).toBeGreaterThan(face);
    expect(micOf(data, placed).y).toBeGreaterThan(face);
  });

  it("raises the free arm in front of the body", () => {
    const order = (arm: number) => assemble(data, pose({ arm })).map((p) => p.piece);
    expect(order(14).indexOf("armL")).toBeLessThan(order(14).indexOf("torso"));
    expect(order(150).indexOf("armL")).toBeGreaterThan(order(150).indexOf("torso"));
  });
});

it("without a choice, those who sing together don't look alike", () => {
  const ids = (...chosen: (string | null | undefined)[]) => castOf(chosen).map((one) => one.id);
  expect(ids(null, null, null, undefined)).toEqual(["kiri", "amate", "kiri", "amate"]);
  // Neither from each other nor from those who did choose.
  expect(ids("amate", null)).toEqual(["amate", "kiri"]);
  expect(ids(null, "kiri", "one that is gone")).toEqual(["amate", "kiri", "kiri"]);
  // Two can want the same one.
  expect(ids("amate", "amate")).toEqual(["amate", "amate"]);
});
