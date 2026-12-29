// What the screens know about lyrics: which line goes at each moment, and how long they can be.
import { LYRICS_MAX, type LyricLine } from "../../ipc/types";

/** Characters as a person counts them, and as ymd does. */
export const lengthOf = (text: string) => [...text].length;

/** Whether there is something to sing in it, and it fits. */
export const isUsable = (text: string) => text.trim() !== "" && lengthOf(text) <= LYRICS_MAX;

/** A line stays this long after its last word, if the next one can wait. */
const STAY_MS = 300;
/** And the next one comes up this long before it is sung, to have time to look at it. */
const LEAD_MS = 200;
/** A silence as long as this one says when the voice comes in. */
export const LONG_WAIT_MS = 4000;

/** The line to sing, or the one that comes: the first that is not over. After the last, how many
 * there are. */
export function lineAt(lines: LyricLine[], ms: number): number {
  const at = lines.findIndex((_, i) => leavesAt(lines, i) > ms);
  return at < 0 ? lines.length : at;
}

function leavesAt(lines: LyricLine[], i: number): number {
  const { end, words } = lines[i];
  const next = lines[i + 1];
  if (!next) return end + STAY_MS;
  const stays = end + Math.max(0, Math.min(STAY_MS, (next.start - end) / 2));
  // Not before half of its last word has been sung.
  const last = words[words.length - 1];
  const half = last ? (last.end - last.start) / 2 : 0;
  return Math.min(stays, Math.max(next.start - LEAD_MS, end - half));
}

/** Seconds until the voice comes in after a long silence; null while it is singing or about to. */
export function comesIn(lines: LyricLine[], i: number, ms: number): number | null {
  const line = lines[i];
  if (!line || line.start - (lines[i - 1]?.end ?? 0) < LONG_WAIT_MS) return null;
  const left = Math.ceil((line.start - ms) / 1000);
  return left > 0 ? left : null;
}

/** How much of something has been sung, from 0 to 1. */
export function sung({ start, end }: { start: number; end: number }, ms: number): number {
  if (ms >= end) return 1;
  return ms <= start ? 0 : (ms - start) / (end - start);
}
