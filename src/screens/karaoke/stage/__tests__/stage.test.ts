import { describe, expect, it, vi } from "vitest";
import type { SingVerdict } from "../../../../ipc/types";
import { layoutOf } from "../layout";
import { Pace, watch } from "../pace";
import { Show, type Moment } from "../show";
import { NO_STREAK, type Streak } from "../streak";

const FRAME = 1 / 60;
const QUIET: Moment = { ms: 0, voice: 0, pitch: 0 };
const beats = Array.from({ length: 200 }, (_, i) => i * 500);

function stage(cast = 1, still = false): Show {
  const show = new Show(cast, still);
  show.hear({ beats, loudness: [] });
  show.resize(layoutOf(1180, 473, cast - 1));
  show.go({ at: "song", who: 0 });
  return show;
}
function run(show: Show, seconds: number, moment: Moment = QUIET) {
  for (let i = 0; i < seconds / FRAME; i++) show.step(FRAME, moment);
}
const streak = (count: number, verdict: SingVerdict = "good"): Streak => ({
  count,
  line: count,
  verdict,
});
const gesture = (show: Show, seat = 0) => show.actors[seat].puppet.gesture;

describe("a computer that is too slow", () => {
  /** Whether it was too slow in so many seconds of these frames a second. */
  const slow = (pace: Pace, fps: number, seconds: number, from = 0) => {
    let was = false;
    for (let at = from; at <= from + seconds * 1000; at += 1000 / fps) was ||= pace.isSlow(at);
    return was;
  };

  it("is one that draws less than 40 frames a second for three seconds", () => {
    expect(slow(new Pace(), 30, 3.1)).toBe(true);
    expect(slow(new Pace(), 30, 2.8)).toBe(false);
    expect(slow(new Pace(), 45, 20)).toBe(false);
  });

  it("is not one that had a bad moment, or that nobody was looking at", () => {
    const pace = new Pace();
    expect(slow(pace, 25, 2.2)).toBe(false);
    expect(slow(pace, 60, 1.2, 2250)).toBe(false);
    expect(slow(pace, 25, 2.2, 3500)).toBe(false);
    const hidden = new Pace();
    expect(Array.from({ length: 20 }, (_, i) => hidden.isSlow(i * 1000))).not.toContain(true);
  });

  it("is not one with a screen that shows no more", () => {
    const seen = (screen: number) => {
      const pace = new Pace();
      for (let i = 0; i < 10; i++) pace.rests(1000 / screen);
      return pace;
    };
    for (const hertz of [24, 30, 50, 60, 144]) expect(slow(seen(hertz), hertz, 20)).toBe(false);
    expect(slow(seen(30), 20, 3.2)).toBe(true);
    for (const hertz of [60, 120]) expect(slow(seen(hertz), 30, 3.1)).toBe(true);
    // A frame that was late while it was looked at does not make the screen slower.
    const once = seen(60);
    once.rests(80);
    expect(slow(once, 30, 3.1)).toBe(true);
  });

  it("the screen is looked at for a moment, and not after leaving", () => {
    vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
    try {
      const pace = new Pace();
      const rests = vi.spyOn(pace, "rests");
      watch(pace);
      vi.advanceTimersByTime(1000);
      expect(rests).toHaveBeenCalledTimes(12);
      expect(vi.getTimerCount()).toBe(0);
      watch(pace)();
      expect(vi.getTimerCount()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });

  it("is looked at again after a change", () => {
    const pace = new Pace();
    expect(slow(pace, 30, 3.1)).toBe(true);
    expect(slow(pace, 30, 2.8, 3200)).toBe(false);
  });
});

describe("what the points do to the stage", () => {
  it("four lines in a row turn the lights on, and eight make it bloom until the streak ends", () => {
    const show = stage();
    show.went(streak(3));
    run(show, 2);
    expect([show.lights, show.bloom]).toEqual([0, 0]);
    show.went(streak(4));
    run(show, 2);
    expect([show.lights, show.bloom]).toEqual([1, 0]);
    show.went(streak(8));
    run(show, 6);
    expect([show.lights, show.bloom]).toEqual([1, 1]);
    expect(show.petals.length).toBeGreaterThan(0);
    show.went(streak(0, "almost"));
    run(show, 2);
    expect([show.lights, show.bloom]).toEqual([0, 0]);
  });

  it("the character celebrates, and a line that went away has a nod", () => {
    const seen = (now: Streak) => {
      const show = stage();
      show.went(now);
      return gesture(show);
    };
    expect(seen(streak(1, "perfect"))).toBe("perfect");
    expect(seen(streak(4, "perfect"))).toBe("streak");
    expect(seen(streak(0, "missed"))).toBe("cheer");
    expect(seen(streak(1, "good"))).toBeNull();
    expect(seen(streak(0, "almost"))).toBeNull();
    expect(seen(NO_STREAK)).toBeNull();
  });
});

describe("the turns", () => {
  it("one says goodbye, the curtain closes, and the next one comes in front of it", () => {
    const show = stage(3);
    run(show, 1.5);
    expect(show.curtain).toBe(0);
    show.go({ at: "turn", who: 1 });
    expect([show.leading, gesture(show, 0)]).toEqual([0, "bow"]);
    run(show, 1);
    expect(show.curtain).toBe(0);
    run(show, 1.6);
    expect(show.curtain).toBe(1);
    expect([show.leading, show.inFront, gesture(show, 1)]).toEqual([1, true, "hello"]);
    show.go({ at: "closed", who: 1 });
    show.go({ at: "song", who: 1 });
    run(show, 1.5);
    expect([show.leading, show.inFront, show.curtain]).toEqual([1, false, 0]);
  });

  it("if they skip their turn, somebody else comes", () => {
    const show = stage(3);
    show.go({ at: "turn", who: 1 });
    run(show, 3);
    show.go({ at: "turn", who: 2 });
    expect([show.leading, gesture(show, 2)]).toEqual([2, "hello"]);
  });

  it("nobody is in front of the curtain while the one who comes next is not there", () => {
    const show = stage(3);
    show.go({ at: "turn", who: 1 });
    run(show, 3);
    show.go({ at: "closed", who: 2, gone: true });
    run(show, 1);
    expect([show.leading, show.inFront, show.curtain]).toEqual([2, false, 1]);
    show.go({ at: "turn", who: 2 });
    expect([show.inFront, gesture(show, 2)]).toEqual([true, "hello"]);
  });

  it("those who wait are behind, smaller, and move with the music", () => {
    const show = stage(4);
    run(show, 2, { ms: 750, voice: 1, pitch: 0 });
    const [lead, ...waiting] = show.actors;
    for (const { spot, puppet } of waiting) {
      expect(spot.h).toBeLessThan(lead.spot.h / 2);
      expect(puppet.pose.x).not.toBe(0);
      expect(puppet.pose.mouth).toBe(0);
    }
    expect(lead.puppet.pose.mouth).toBeGreaterThan(0.9);
  });

  it("at the end the one who won is in front, and a record is something else", () => {
    for (const [record, does] of [
      [true, "record"],
      [false, "bow"],
    ] as const) {
      const show = stage(2);
      show.go({ at: "results", first: [1], record });
      expect([show.leading, gesture(show, 1)]).toEqual([1, does]);
      run(show, 2);
      expect([show.lights, show.bloom, show.curtain]).toEqual([1, 1, 0]);
    }
  });

  it("those who are even share the front, all as big, in the order of their turns", () => {
    const show = stage(4);
    show.go({ at: "results", first: [1, 3], record: false });
    expect(show.front.map((one) => one.seat)).toEqual([1, 3]);
    expect([0, 1, 2, 3].map((seat) => gesture(show, seat))).toEqual([null, "bow", null, "bow"]);
    run(show, 3);
    const [other, one, another, two] = show.actors.map((actor) => actor.spot);
    expect([two.h, two.y]).toEqual([expect.closeTo(one.h), expect.closeTo(one.y)]);
    expect(one.x).toBeLessThan(two.x);
    for (const behind of [other, another]) expect(behind.h).toBeLessThan(0.7 * one.h);
    expect(other.x).not.toBeCloseTo(another.x);
    // The next song is again of only one, and the other one listens.
    const leads = vi.spyOn(show.actors[3].puppet, "lead");
    show.go({ at: "closed", who: 1 });
    expect(leads).toHaveBeenLastCalledWith(false);
    show.go({ at: "song", who: 1 });
    run(show, 3, { ms: 750, voice: 1, pitch: 0 });
    expect(show.front.map((actor) => actor.seat)).toEqual([1]);
    expect(show.actors[3].spot.h).toBeLessThan(show.actors[1].spot.h / 2);
  });

  it("after a while nothing moves, and nothing is drawn", () => {
    const show = stage(2);
    show.go({ at: "results", first: [0], record: false });
    run(show, 5);
    expect(show.moves).toBe(true);
    run(show, 8);
    expect(show.moves).toBe(false);
  });
});

describe("with less motion", () => {
  it("nothing moves by itself, whatever is heard", () => {
    const show = stage(2, true);
    const picture = () => JSON.stringify([show.actors, show.curtain, show.petals, show.glow]);
    const before = picture();
    run(show, 3, { ms: 750, voice: 1, pitch: 1 });
    expect(picture()).toBe(before);
    expect([show.moves, show.curtain]).toEqual([false, 0]);
  });

  it("each scene is a picture, and it says when there is another one", () => {
    const show = stage(2, true);
    show.changed = vi.fn();
    show.went(streak(8));
    expect([show.lights, show.bloom, show.petals]).toEqual([1, 1, []]);
    expect(gesture(show)).toBeNull();
    show.go({ at: "turn", who: 1 });
    expect([show.leading, show.curtain, show.inFront]).toEqual([1, 1, true]);
    expect(show.changed).toHaveBeenCalledTimes(2);
    show.go({ at: "results", first: [0, 1], record: false });
    const [one, two] = show.actors.map(({ spot, puppet }) => [spot.h, puppet.pose.joy]);
    expect(two).toEqual(one);
  });
});
