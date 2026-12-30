import { describe, expect, it } from "vitest";
import type { SingScore, SingVerdict } from "../../../../ipc/types";
import { NO_STREAK, follow, starsOf } from "../streak";

const last = (line: number, verdict: SingVerdict): Pick<SingScore, "last" | "points"> => ({
  last: { line, verdict },
  points: 1000 * (line + 1),
});
const after = (...verdicts: SingVerdict[]) =>
  verdicts.reduce((streak, verdict, line) => follow(streak, last(line, verdict)), NO_STREAK);

describe("the streak", () => {
  it("counts the lines in a row that went well", () => {
    expect(after("good", "perfect", "good").count).toBe(3);
    expect(after("good", "good", "almost").count).toBe(0);
    expect(after("good", "missed", "perfect").count).toBe(1);
  });

  it("counts each line once, though it is told many times", () => {
    const streak = follow(NO_STREAK, last(0, "good"));
    expect(follow(streak, last(0, "good"))).toBe(streak);
  });

  it("is not cut by a silence: lines without notes are not told", () => {
    const streak = follow(follow(NO_STREAK, last(0, "good")), last(4, "good"));
    expect(streak.count).toBe(2);
  });

  it("goes on when the song opens again after a long pause", () => {
    const streak = after("good", "good", "good");
    // ymd remembers the points and not the last line.
    const opened = follow(streak, { last: null, points: 3000 });
    expect(opened).toBe(streak);
    expect(follow(opened, last(3, "good")).count).toBe(4);
  });

  it("begins again with the song", () => {
    const streak = after("good", "good", "good");
    expect(follow(streak, { last: null, points: 0 })).toBe(NO_STREAK);
    expect(follow(NO_STREAK, null)).toBe(NO_STREAK);
    // Though nobody said that it was at its beginning.
    expect(follow(streak, last(0, "perfect")).count).toBe(1);
  });
});

it("a star comes with its points, and not before", () => {
  const points = [0, 1999, 2000, 4000, 6000, 7999, 8000, 9499, 9500, 10_000];
  expect(points.map(starsOf)).toEqual([0, 0, 1, 2, 3, 3, 4, 4, 5, 5]);
});
