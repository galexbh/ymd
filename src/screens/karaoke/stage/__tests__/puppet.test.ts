import { describe, expect, it } from "vitest";
import { GESTURES, type GestureName, type Pose } from "../gestures";
import { STILL } from "../pulse";
import { CLOSES, Puppet, type Cue } from "../puppet";

const FRAME = 1 / 60;
const QUIET: Cue = { groove: STILL, voice: 0, pitch: 0 };
const sings = (voice: number, pitch = 0): Cue => ({ ...QUIET, voice, pitch });

/** The poses of so many seconds. */
function act(puppet: Puppet, seconds: number, cue: Cue = QUIET): Pose[] {
  return Array.from({ length: Math.round(seconds / FRAME) }, () => {
    puppet.update(FRAME, cue);
    return puppet.pose;
  });
}

/** And the last one of them. */
const after = (...of: Parameters<typeof act>): Pose => act(...of).slice(-1)[0];

describe("the mouth", () => {
  it("opens as loud as they sing", () => {
    const [soft, loud] = [0.3, 0.9].map((voice) => after(new Puppet(), 0.5, sings(voice)));
    expect(soft.mouth).toBeCloseTo(0.3);
    expect(loud.mouth).toBeCloseTo(0.9);
    expect(after(new Puppet(), 0.5, sings(7)).mouth).toBe(1);
  });

  it("is closed after 150 ms of silence, and gets there without a jump", () => {
    const puppet = new Puppet();
    act(puppet, 0.5, sings(1));
    const closing = act(puppet, CLOSES + FRAME);
    expect(CLOSES).toBeLessThanOrEqual(0.15);
    expect(closing[closing.length - 1].mouth).toBe(0);
    const mouths = [1, ...closing.map((pose) => pose.mouth)];
    const steps = mouths.slice(1).map((mouth, i) => mouths[i] - mouth);
    expect(Math.max(...steps)).toBeLessThan(0.2);
  });

  it("does not move for who listens", () => {
    const puppet = new Puppet(0, false);
    expect(act(puppet, 0.5, sings(1, 1)).every((pose) => pose.mouth === 0)).toBe(true);
  });
});

describe("the body", () => {
  it("goes with the beat, and those who wait too", () => {
    for (const singer of [true, false]) {
      const [still, moved] = [STILL, { drop: 1, side: 1, power: 1 }].map((groove) =>
        after(new Puppet(0, singer), 0.1, { ...QUIET, groove }),
      );
      expect(moved.y).toBeGreaterThan(still.y);
      expect(moved.x).toBeGreaterThan(still.x);
    }
  });

  it("raises the head with a high note", () => {
    const [low, high] = [-1, 1].map((pitch) => after(new Puppet(), 1, sings(0.5, pitch)));
    expect(high.head).toBeLessThan(low.head);
    expect(high.headY).toBeLessThan(low.headY);
  });

  it("blinks now and then, and not all of them at once", () => {
    const shut = (seed: number) =>
      act(new Puppet(seed), 6).flatMap((pose, i) => (pose.eyes < 0.2 ? [i] : []));
    expect(shut(0).length).toBeGreaterThan(0);
    expect(shut(0)).not.toEqual(shut(1.3));
  });
});

describe("the gestures", () => {
  const names = Object.keys(GESTURES) as GestureName[];

  it.each(names)("%s has two ways, one after the other", (name) => {
    const puppet = new Puppet();
    const ways = [0, 1, 2].map(() => {
      puppet.play(name);
      const { way } = puppet;
      const middle = after(puppet, GESTURES[name].seconds / 2);
      act(puppet, GESTURES[name].seconds);
      expect(puppet.gesture).toBeNull();
      return { way, arm: middle.arm };
    });
    expect(ways.map(({ way }) => way)).toEqual([0, 1, 0]);
    expect(ways[0].arm).not.toBeCloseTo(ways[1].arm);
  });

  it("the celebration goes first", () => {
    const puppet = new Puppet();
    puppet.play("streak");
    puppet.play("perfect");
    puppet.play("cheer");
    expect(puppet.gesture).toBe("streak");
    puppet.play("record");
    expect(puppet.gesture).toBe("record");
  });

  it("a line that went away has a nod and no sad face", () => {
    for (const way of [0, 1]) {
      const puppet = new Puppet();
      for (let i = 0; i <= way; i++) puppet.play("cheer");
      const poses = act(puppet, GESTURES.cheer.seconds);
      expect(Math.min(...poses.map((pose) => pose.brow))).toBeGreaterThanOrEqual(0);
      expect(Math.max(...poses.map((pose) => pose.brow))).toBeGreaterThan(0.2);
    }
  });

  it("nothing jumps from one to another", () => {
    const puppet = new Puppet();
    const poses = act(puppet, 0.3, sings(0.6));
    for (const name of ["cheer", "perfect", "streak", "hello", "bow", "record"] as const) {
      puppet.play(name);
      poses.push(...act(puppet, 0.35, sings(0.6)));
    }
    puppet.lead(false);
    poses.push(...act(puppet, 3));
    const jump = (key: keyof Pose) =>
      Math.max(...poses.slice(1).map((pose, i) => Math.abs(pose[key] - poses[i][key])));
    expect(jump("arm")).toBeLessThan(45);
    expect(jump("lean")).toBeLessThan(8);
    expect(jump("rest")).toBeLessThan(0.35);
    expect(jump("y")).toBeLessThan(12);
  });
});

it("as a photograph, it has no gesture and its mouth is closed", () => {
  const puppet = new Puppet();
  puppet.play("streak");
  act(puppet, 0.3, sings(1));
  puppet.freeze(1);
  expect(puppet.gesture).toBeNull();
  expect(puppet.pose).toMatchObject({ mouth: 0, joy: 1, eyes: 1, y: 0 });
});
