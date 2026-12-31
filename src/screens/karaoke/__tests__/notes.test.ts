import { readFileSync } from "node:fs";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { setLanguage, setupI18n } from "../../../i18n";
import type { KaraokeNote, SingVoice } from "../../../ipc/types";
import {
  REACH,
  askedFor,
  firstAfter,
  fold,
  heightOf,
  isRight,
  near,
  noteAt,
  scaleOf,
} from "../notes";
import { paint, type Inks } from "../paint";
import { formatPoints } from "../points";
import { firstOf, lead, ranking } from "../ranking";

const note = (start: number, end: number, pitch: number | null): KaraokeNote => ({
  start,
  end,
  pitch,
});
const voice = (ms: number, sung: number | null, heard = true): SingVoice => ({
  runId: "sing-1",
  ms,
  note: sung,
  level: 0.6,
  heard,
});

describe("where a note is drawn", () => {
  it("the scale is the one of the song, but for the notes that are far away", () => {
    const usual = Array.from({ length: 60 }, (_, i) => note(i, i + 1, 55 + (i % 15)));
    expect(scaleOf([...usual, note(60, 61, 96)])).toEqual({ low: 55, high: 69 });
    // At least an octave.
    expect(scaleOf([note(0, 1, 60), note(1, 2, 62)])).toEqual({ low: 55, high: 67 });
    expect(scaleOf([note(0, 1, null)])).toEqual({ low: 54, high: 66 });
  });

  it("an octave does not matter", () => {
    const scale = { low: 55, high: 67 };
    expect(fold(60, scale)).toBe(60);
    expect(fold(84, scale)).toBe(60);
    expect(near(48.4, 60)).toBeCloseTo(60.4);
    expect(near(71, 60)).toBe(59);
    expect([heightOf(55, scale), heightOf(61, scale), heightOf(90, scale)]).toEqual([0, 0.5, 1]);
  });

  it("finds the note that sounds", () => {
    const notes = [note(0, 100, 60), note(100, 200, 62), note(400, 500, 64)];
    expect([-1, 0, 99, 100, 200, 450, 500].map((ms) => firstAfter(notes, ms))).toEqual([
      0, 0, 0, 1, 2, 2, 3,
    ]);
    expect(noteAt(notes, 150)).toBe(notes[1]);
    expect(noteAt(notes, 300)).toBeNull();
    expect(noteAt(notes, 900)).toBeNull();
  });

  it("knows how much there was to sing", () => {
    const notes = [note(0, 100, 60), note(100, 200, 62), note(400, 500, 64)];
    expect(askedFor(notes, 0, 1000)).toBe(300);
    expect(askedFor(notes, 50, 450)).toBe(200);
    expect(askedFor(notes, 200, 400)).toBe(0);
  });
});

describe("whether a voice looks right", () => {
  it("depends on how hard it is", () => {
    const asked = note(0, 100, 60);
    const right = (sung: number) =>
      (["easy", "normal", "hard"] as const).map((level) => isRight(voice(1, sung), asked, level));
    expect(right(48.3)).toEqual([true, true, true]);
    expect(right(60.8)).toEqual([true, true, false]);
    expect(right(61.2)).toEqual([true, false, false]);
    expect(right(63)).toEqual([false, false, false]);
  });

  it("is what the points take for right", () => {
    const rust = readFileSync("src-tauri/core/src/karaoke/score.rs", "utf8");
    for (const [level, most] of Object.entries(REACH)) {
      const name = level[0].toUpperCase() + level.slice(1);
      const there = new RegExp(`SingDifficulty::${name} => \\(([\\d.]+),`).exec(rust);
      expect(Number(there?.[1]), level).toBe(most);
    }
  });

  it("needs to be heard, and a word without a note takes any", () => {
    expect(isRight(voice(1, 60, false), note(0, 100, 60), "easy")).toBe(false);
    expect(isRight(voice(1, 60), null, "easy")).toBe(false);
    expect(isRight(voice(1, null), note(0, 100, 60), "easy")).toBe(false);
    expect(isRight(voice(1, null), note(0, 100, null), "hard")).toBe(true);
  });
});

it("a note is filled for as long as it was sung well", () => {
  const ink = {
    next: "next",
    past: "past",
    right: "right",
    voice: "voice",
    off: "off",
    now: "now",
    grid: "grid",
    ground: "ground",
  } satisfies Inks;
  const drawn: { ink: string; from: number; to: number }[] = [];
  const lines: string[] = [];
  const dots: number[] = [];
  let path: number[] = [];
  const x = {
    fillStyle: "",
    strokeStyle: "",
    clearRect() {},
    fillRect() {},
    beginPath: () => (path = []),
    moveTo() {},
    lineTo() {},
    arc: (at: number) => dots.push(at),
    roundRect: (left: number, _y: number, wide: number) => (path = [left, left + wide]),
    fill() {
      if (path.length) drawn.push({ ink: this.fillStyle, from: path[0], to: path[1] });
    },
    stroke() {
      lines.push(this.strokeStyle);
    },
  };
  const notes = [note(1000, 1500, 60), note(1500, 2000, 64), note(3000, 3500, 60)];
  const heard = [1000, 1100, 1200, 1300, 1400].map((ms) => voice(ms, ms < 1250 ? 60 : 63));
  // A pixel is a millisecond, and what sounds now is at 1200.
  paint(
    {
      x: x as unknown as CanvasRenderingContext2D,
      width: 5200,
      height: 200,
      ink,
      scale: { low: 55, high: 67 },
      notes,
      difficulty: "normal",
    },
    2000,
    heard,
  );
  expect(drawn).toEqual([
    { ink: "past", from: 200, to: 698 },
    { ink: "past", from: 700, to: 1198 },
    { ink: "next", from: 2200, to: 2698 },
    { ink: "right", from: 200, to: 398 },
  ]);
  expect(lines).toEqual(["grid", "voice", "voice", "off", "off", "ground"]);
  // The voice comes late, and its dot is still where it was sung.
  expect(dots).toEqual([600]);
});

describe("the points", () => {
  beforeEach(() => void setupI18n("es"));
  afterEach(() => void setLanguage("es"));

  it("are written as each language does", () => {
    expect([0, 640, 8169.4, 10_000].map(formatPoints)).toEqual([
      "0",
      "640",
      "8\u202f169",
      "10\u202f000",
    ]);
    setLanguage("en");
    expect(formatPoints(8169)).toBe("8,169");
  });

  it("put the ones who sang in order", () => {
    const take = (points: number) => ({ points, hits: 50, best: null, record: false });
    const ranked = ranking(["Ana", "Luis", "Sam"], [take(4000), null, take(5200)]);
    expect(ranked.map((one) => one.name)).toEqual(["Sam", "Ana"]);
    expect(lead(ranked)).toBe(1200);
    expect(lead(ranking(["Ana", "Luis"], [take(10), take(10)]))).toBe(0);
    expect(lead(ranking(["Ana"], [take(10)]))).toBeNull();
  });

  it("give the same place to those who are even, and the next one goes after them all", () => {
    const places = (...points: (number | null)[]) =>
      ranking(
        ["Ana", "Luis", "Sam", "Noa"],
        points.map((n) => (n === null ? null : { points: n, hits: 50, best: null, record: false })),
      ).map((one) => `${one.place} ${one.name}`);
    expect(places(10, 10, 5)).toEqual(["1 Ana", "1 Luis", "3 Sam"]);
    expect(places(5, 10, 10)).toEqual(["1 Luis", "1 Sam", "3 Ana"]);
    expect(places(8, 5, 9, 8)).toEqual(["1 Sam", "2 Ana", "2 Noa", "4 Luis"]);
    expect(places(7, null, 7, 7)).toEqual(["1 Ana", "1 Sam", "1 Noa"]);
    expect(places(9, 8, 7, 6)).toEqual(["1 Ana", "2 Luis", "3 Sam", "4 Noa"]);
    expect(places(0)).toEqual(["1 Ana"]);
  });

  it("say who is first, or who shares it", () => {
    const first = (...points: number[]) =>
      firstOf(
        ranking(
          ["Ana", "Luis", "Sam"],
          points.map((n) => ({ points: n, hits: 50, best: null, record: false })),
        ),
      ).map((one) => one.seat);
    expect(first(5, 9, 9)).toEqual([1, 2]);
    expect(first(5, 9, 5)).toEqual([1]);
    expect(first()).toEqual([]);
  });
});
