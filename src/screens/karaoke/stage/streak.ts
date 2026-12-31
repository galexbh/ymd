// What the stage makes of the points: lines in a row that went well, and stars. It only reads what
// ymd counted, and nothing of this goes back to it.
import type { SingScore, SingVerdict } from "../../../ipc/types";

/** With this many lines in a row the lights go on. */
export const LIGHTS_AT = 4;
/** And with these, the stage blooms. */
export const BLOOM_AT = 8;
/** The points of each star. */
export const STARS = [2000, 4000, 6000, 8000, 9500];

export const starsOf = (points: number) => STARS.filter((needed) => points >= needed).length;

export interface Streak {
  /** lines in a row that went well */
  count: number;
  /** the last line that is over, and how it went */
  line: number | null;
  verdict: SingVerdict | null;
}

export const NO_STREAK: Streak = { count: 0, line: null, verdict: null };

const WELL: SingVerdict[] = ["perfect", "good"];

/** The streak after what is known now. Only a line that is over changes it: a silence between two of
 * them does not, and neither does a song that opens again after a long pause, with its points and
 * without its last line. From its beginning it starts another one. */
export function follow(streak: Streak, score: Pick<SingScore, "last" | "points"> | null): Streak {
  const last = score?.last;
  if (!last) return score?.points ? streak : NO_STREAK;
  if (last.line === streak.line) return streak;
  const { line, verdict } = last;
  const before = streak.line !== null && line < streak.line ? 0 : streak.count;
  return { count: WELL.includes(verdict) ? before + 1 : 0, line, verdict };
}
