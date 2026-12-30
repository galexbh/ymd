import { describe, expect, it } from "vitest";
import { STILL, flashes, glowAt, grooveAt, idle } from "../pulse";

const beats = [1000, 1500, 2000, 2500];

describe("with a clear beat", () => {
  const at = (ms: number) => grooveAt({ beats, loudness: [] }, ms);

  it("the body goes down on it, and up until the next one", () => {
    expect(at(1500).drop).toBe(1);
    expect(at(1700).drop).toBeLessThan(at(1600).drop);
    expect(at(1999).drop).toBeCloseTo(0);
  });

  it("goes to a side with each one, without a jump", () => {
    expect(at(1250).side).toBeCloseTo(1);
    expect(at(1750).side).toBeCloseTo(-1);
    expect(Math.abs(at(1499).side - at(1500).side)).toBeLessThan(0.02);
  });

  it("is still before the first, and rests after the last", () => {
    expect(at(999)).toBe(STILL);
    expect(at(60_000).drop).toBe(0);
  });
});

describe("without one", () => {
  const loudness = Array.from({ length: 100 }, (_, i) => (i === 50 ? 1 : 0.2));

  it("the body follows the volume of the music", () => {
    const at = (ms: number) => grooveAt({ beats: null, loudness }, ms).drop;
    expect(at(5000)).toBeGreaterThan(2 * at(2000));
    expect(grooveAt({ beats: null, loudness: [] }, 5000)).toEqual({ drop: 0, side: 0, power: 0 });
  });

  it("the lamps do not flash", () => {
    const pulse = { beats: null, loudness };
    expect(glowAt(flashes(pulse), 1234)).toBe(1);
  });
});

it("never flashes more than three times a second, however fast the song is", () => {
  const fast = Array.from({ length: 600 }, (_, i) => i * 100);
  const kept = flashes({ beats: fast, loudness: [] });
  for (const [i, beat] of kept.entries()) {
    expect(kept.filter((other) => other >= beat && other < beat + 1000).length).toBeLessThan(4);
    if (i > 0) expect(beat - kept[i - 1]).toBeGreaterThanOrEqual(1000 / 3);
  }
  // And they are a small change of light, never on and off.
  const light = Array.from({ length: 500 }, (_, i) => glowAt(kept, i * 10));
  expect(Math.min(...light)).toBeGreaterThan(0.8);
});

it("with no song there is an easy pulse, that dies away", () => {
  expect(idle(0, 0.6)).toMatchObject({ drop: 1, power: 0.6 });
  expect(idle(0.35, 0).power).toBe(0);
});
