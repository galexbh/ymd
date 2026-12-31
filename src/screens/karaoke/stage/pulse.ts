// How the stage moves with the music: by its beats or, if the song has no clear ones, by its volume.
import type { KaraokePulse } from "../../../ipc/types";
import { clamp, mix } from "./motion";

/** How a body moves at a moment. */
export interface Groove {
  /** 1 on the beat, and it falls until the next one */
  drop: number;
  /** from one side, −1, to the other, 1 */
  side: number;
  /** how strong the music is, from 0 to 1 */
  power: number;
}

export const STILL: Groove = { drop: 0, side: 0, power: 0 };

/** The milliseconds of each value of `loudness`. */
const STEP_MS = 100;
/** A beat is over after this long, though the next one is far. */
const BEAT_MAX_MS = 1200;
/** Between two flashes of the lamps: never more than three a second. */
const FLASH_MS = 1000 / 3;

/** Where `ms` is in a list in order: the last one that is not after it, or −1. */
function lastBefore(list: number[], ms: number): number {
  let [from, to] = [0, list.length];
  while (from < to) {
    const middle = (from + to) >> 1;
    if (list[middle] <= ms) from = middle + 1;
    else to = middle;
  }
  return from - 1;
}

/** How much of a beat has gone, from 0 to 1. */
function phaseOf(beats: number[], i: number, ms: number): number {
  if (i < 0) return 1;
  const gap = (beats[i + 1] ?? beats[i] + BEAT_MAX_MS) - beats[i];
  return clamp((ms - beats[i]) / Math.min(gap, BEAT_MAX_MS));
}

/** The volume around a moment, from what goes before to what comes after. */
function volume(loudness: number[], ms: number, around: number): number {
  const from = Math.max(0, Math.floor((ms - around) / STEP_MS));
  const some = loudness.slice(from, Math.ceil((ms + around) / STEP_MS) + 1);
  return some.length === 0 ? 0 : some.reduce((sum, loud) => sum + loud, 0) / some.length;
}

/** What a body does on the beat: it goes down at once and up little by little, a side each time. */
const onBeat = (i: number, phase: number, power: number): Groove => ({
  drop: (1 - phase) ** 2.2,
  side: Math.sin((Math.abs(i % 2) + phase) * Math.PI),
  power,
});

export function grooveAt({ beats, loudness }: KaraokePulse, ms: number): Groove {
  if (beats) {
    const i = lastBefore(beats, ms);
    const power = loudness.length === 0 ? 0.6 : mix(0.3, 1, volume(loudness, ms, 500));
    return i < 0 ? STILL : onBeat(i, phaseOf(beats, i, ms), power);
  }
  const now = volume(loudness, ms, 100);
  // What stands out from the music around it is what a body would follow.
  const louder = clamp(0.5 + 3 * (now - volume(loudness, ms, 1000)));
  return { drop: now * louder, side: now * Math.sin(ms / 700), power: now };
}

/** With no song: an easy pulse, a bit faster than a second. `power` lets it die away. */
export function idle(seconds: number, power: number): Groove {
  const beat = seconds / 0.7;
  return onBeat(Math.floor(beat), beat % 1, power);
}

/** The beats that the lamps follow: some are left aside in a fast song. */
export function flashes({ beats }: KaraokePulse): number[] {
  const kept: number[] = [];
  for (const beat of beats ?? []) {
    if (kept.length === 0 || beat - kept[kept.length - 1] >= FLASH_MS) kept.push(beat);
  }
  return kept;
}

/** How bright a lamp that is on looks. Without beats it does not change. */
export function glowAt(flashing: number[], ms: number): number {
  const i = lastBefore(flashing, ms);
  return 0.86 + 0.14 * (flashing.length === 0 ? 1 : 1 - phaseOf(flashing, i, ms));
}
