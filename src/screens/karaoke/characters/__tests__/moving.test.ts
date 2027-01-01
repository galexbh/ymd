// How a character moves by itself in the window: when somebody looks at it, and when it is tried.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { INCLUDED } from "../../../../store/characters";
import { LIGHTS_AT, NO_STREAK } from "../../stage/streak";
import { Posing } from "../posing";
import {
  PRETEND_MS,
  PRETEND_NOTES,
  PRETEND_PULSE,
  Pretender,
  linesAt,
  streakOf,
  voiceAt,
} from "../../shelf/pretend";

const { data } = INCLUDED[0];

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});
const wait = (ms: number) => vi.advanceTimersByTime(ms);
/** Frames that somebody is waiting for. */
const waiting = () => vi.getTimerCount();

describe("a character by itself", () => {
  /** Draws nothing, and counts the times that it is painted. */
  function pose(still = false) {
    const canvas = document.createElement("canvas");
    canvas.getBoundingClientRect = () => new DOMRect(0, 0, 200, 240);
    const paint = { count: 0, moves: [] as number[], pictures: [] as number[][] };
    const x = new Proxy({} as Record<string, unknown>, {
      get: (_, name: string) => {
        if (name === "clearRect") return () => paint.count++;
        if (name === "drawImage") {
          return (_: unknown, ...at: number[]) => paint.pictures.push(at.slice(0, 4));
        }
        if (name === "rotate") return (angle: number) => paint.moves.push(angle);
        if (name === "canvas") return canvas;
        return () => {};
      },
      set: () => true,
    });
    const posing = new Posing(canvas, x as never, data, new Image(), true, "", still);
    posing.fit();
    const frame = () => {
      paint.moves = [];
      posing.fit();
      return JSON.stringify(paint.moves);
    };
    return { posing, paint, frame };
  }

  it("is still until somebody looks at it, moves for a moment and stops", () => {
    const { posing, paint, frame } = pose();
    expect([paint.count, waiting()]).toEqual([1, 0]);
    const rest = frame();
    posing.look(true);
    wait(700);
    expect(frame()).not.toBe(rest);
    // With the pointer still over it, it does not go on forever.
    wait(8000);
    expect(waiting()).toBe(0);
    const { count } = paint;
    wait(2000);
    expect(paint.count).toBe(count);
  });

  it("stops sooner when nobody looks", () => {
    const [stays, leaves] = [pose(), pose()];
    for (const { posing } of [stays, leaves]) posing.look(true);
    wait(300);
    leaves.posing.look(false);
    wait(8000);
    expect(leaves.paint.count).toBeLessThan(stays.paint.count);
    expect(waiting()).toBe(0);
  });

  it("does not move for who asked for less motion", () => {
    const { posing, paint } = pose(true);
    posing.look(true);
    expect(waiting()).toBe(0);
    wait(1000);
    expect(paint.count).toBe(1);
  });

  it("asks for no more frames once it is closed", () => {
    const { posing } = pose();
    posing.look(true);
    posing.close();
    expect(waiting()).toBe(0);
  });

  it("draws the picture of the gallery with the numbers of the sheet, by half", () => {
    const { paint } = pose();
    const { head } = data.pieces;
    expect(paint.pictures).toContainEqual([head.x, head.y, head.w, head.h].map((n) => n / 2));
  });
});

describe("the voice that nobody has", () => {
  it("opens and closes in each line, and there is a silence to breathe", () => {
    const levels = Array.from({ length: PRETEND_MS / 20 }, (_, i) => voiceAt(i * 20));
    expect(Math.max(...levels)).toBeGreaterThan(0.9);
    expect(Math.max(...levels)).toBeLessThanOrEqual(1);
    const silences = levels.filter((level, i) => level === 0 && levels[i - 1] > 0).length;
    expect(silences).toBe(linesAt(PRETEND_MS));
    expect(voiceAt(PRETEND_MS + 1)).toBe(0);
  });

  it("goes well enough to see the lights, and one line is perfect", () => {
    const streaks = Array.from({ length: linesAt(PRETEND_MS) + 1 }, (_, i) => streakOf(i));
    expect(streaks[0]).toBe(NO_STREAK);
    expect(streaks[streaks.length - 1].count).toBeGreaterThanOrEqual(LIGHTS_AT);
    expect(streaks.filter(({ verdict }) => verdict === "perfect")).toHaveLength(1);
  });

  it("has notes and beats for all of it, and none after", () => {
    for (const { start, end } of PRETEND_NOTES) expect(end).toBeGreaterThan(start);
    expect(Math.max(...PRETEND_NOTES.map(({ end }) => end))).toBeLessThanOrEqual(PRETEND_MS);
    expect(Math.max(...PRETEND_PULSE.beats!)).toBeLessThan(PRETEND_MS);
  });

  it("sings until the end and then asks for no more frames", () => {
    const singer = new Pretender(false);
    let loudest = 0;
    const leave = singer.onFrame(() => void (loudest = Math.max(loudest, singer.loudness())));
    wait(PRETEND_MS / 2);
    expect(singer.view.state?.phase).toBe("playing");
    expect(loudest).toBeGreaterThan(0.8);
    wait(PRETEND_MS / 2 + 200);
    expect(singer.view.state?.phase).toBe("ended");
    expect(singer.loudness()).toBe(0);
    expect(waiting()).toBe(0);
    leave();
  });

  it("stops when nobody follows it", () => {
    const singer = new Pretender(false);
    const leave = singer.onFrame(() => {});
    wait(500);
    leave();
    expect(waiting()).toBe(0);
  });

  it("is quiet for who asked for less motion", () => {
    const singer = new Pretender(true);
    singer.onFrame(() => {});
    expect(waiting()).toBe(0);
    expect(singer.loudness()).toBe(0);
  });
});
