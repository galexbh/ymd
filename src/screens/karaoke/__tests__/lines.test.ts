import { describe, expect, it } from "vitest";
import type { LyricLine } from "../../../ipc/types";
import { comesIn, isUsable, lengthOf, lineAt, sung } from "../lines";

const line = (start: number, end: number): LyricLine => ({ start, end, words: [], sure: true });
const lines = [line(4600, 8000), line(8100, 11_000), line(20_000, 24_000)];

describe("the line on screen", () => {
  it("is the one that is sung, or the one that comes", () => {
    expect(lineAt(lines, 0)).toBe(0);
    expect(lineAt(lines, 7999)).toBe(0);
    // It leaves as soon as it is over: the next one is close.
    expect(lineAt(lines, 8000)).toBe(1);
    // With time to spare, it stays for a moment.
    expect(lineAt(lines, 11_299)).toBe(1);
    expect(lineAt(lines, 11_300)).toBe(2);
  });

  it("comes up a little before it is sung, but not before half of the last word", () => {
    const word = (start: number, end: number) => ({ text: "la", start, end });
    const close = (last: number) => [
      { ...line(0, 2000), words: [word(0, 2000 - last), word(2000 - last, 2000)] },
      line(2000, 4000),
    ];
    expect([1799, 1800].map((ms) => lineAt(close(600), ms))).toEqual([0, 1]);
    expect([1899, 1900].map((ms) => lineAt(close(200), ms))).toEqual([0, 1]);
  });

  it("is none after the last", () => {
    expect(lineAt(lines, 24_300)).toBe(3);
    expect(lineAt([], 0)).toBe(0);
  });

  it("stays until its end when another one starts over it", () => {
    const over = [line(1000, 5000), line(4000, 7000)];
    expect(lineAt(over, 4999)).toBe(0);
    expect(lineAt(over, 5000)).toBe(1);
  });

  it("says when the voice comes in, only after a long silence", () => {
    expect(comesIn(lines, 0, 0)).toBe(5);
    expect(comesIn(lines, 0, 3601)).toBe(1);
    expect(comesIn(lines, 0, 4600)).toBeNull();
    expect(comesIn(lines, 1, 8000)).toBeNull();
    expect(comesIn(lines, 2, 12_000)).toBe(8);
    expect(comesIn(lines, 3, 25_000)).toBeNull();
  });

  it("is painted as it is sung", () => {
    const word = { start: 1000, end: 2000 };
    expect([0, 1000, 1500, 2000, 9000].map((ms) => sung(word, ms))).toEqual([0, 0, 0.5, 1, 1]);
    // a word that takes no time
    expect(sung({ start: 1000, end: 1000 }, 1000)).toBe(1);
  });
});

describe("pasted lyrics", () => {
  it("are counted as a person counts them", () => {
    expect(lengthOf("canción")).toBe(7);
    expect(lengthOf("🎤🎤")).toBe(2);
  });

  it("need something to sing, and to fit", () => {
    expect(isUsable(" \n ")).toBe(false);
    expect(isUsable("la")).toBe(true);
    expect(isUsable("a".repeat(20_000))).toBe(true);
    expect(isUsable("a".repeat(20_001))).toBe(false);
  });
});
