// Where each note and each moment of a voice is drawn. It is only for the eyes: the points are
// counted by ymd, with the melody itself.
import type { KaraokeNote, SingDifficulty, SingVoice } from "../../ipc/types";

/** Semitones that are seen at least, so that a song with few notes doesn't jump from edge to edge. */
const RANGE_MIN = 12;

/** The lowest and the highest note that are seen, in semitones. */
export interface Scale {
  low: number;
  high: number;
}

/** From the notes of the song, but for the few that are far from the others. */
export function scaleOf(notes: KaraokeNote[]): Scale {
  const pitches = notes
    .flatMap(({ pitch }) => (pitch === null ? [] : [pitch]))
    .sort((a, b) => a - b);
  if (pitches.length === 0) return { low: 60 - RANGE_MIN / 2, high: 60 + RANGE_MIN / 2 };
  const at = (share: number) => pitches[Math.round((pitches.length - 1) * share)];
  const [low, high] = [at(0.04), at(0.96)];
  const room = Math.max(0, RANGE_MIN - (high - low)) / 2;
  return { low: low - room, high: high + room };
}

/** The octave does not matter: a note goes in the one that is seen. */
export function fold(pitch: number, { low, high }: Scale): number {
  const middle = (low + high) / 2;
  return pitch - 12 * Math.round((pitch - middle) / 12);
}

/** A voice, in the octave of the note that is asked for. */
export const near = (note: number, pitch: number) => note - 12 * Math.round((note - pitch) / 12);

/** From 0, at the bottom, to 1. */
export const heightOf = (pitch: number, { low, high }: Scale) =>
  Math.min(1, Math.max(0, (pitch - low) / (high - low)));

/** The first note that is not over at a moment. They are in order, and there can be a thousand. */
export function firstAfter(notes: KaraokeNote[], ms: number): number {
  let [from, to] = [0, notes.length];
  while (from < to) {
    const middle = (from + to) >> 1;
    if (notes[middle].end <= ms) from = middle + 1;
    else to = middle;
  }
  return from;
}

/** The note that is sung at a moment. */
export function noteAt(notes: KaraokeNote[], ms: number): KaraokeNote | null {
  const note = notes[firstAfter(notes, ms)];
  return note && note.start <= ms ? note : null;
}

/** How much of the notes there is from one moment to another, in milliseconds. */
export function askedFor(notes: KaraokeNote[], from: number, to: number): number {
  let asked = 0;
  for (let i = firstAfter(notes, from); i < notes.length && notes[i].start < to; i++) {
    asked += Math.min(to, notes[i].end) - Math.max(from, notes[i].start);
  }
  return asked;
}

/** Up to how many semitones away everything counts, as in `score.rs`. */
export const REACH: Record<SingDifficulty, number> = { easy: 1.25, normal: 1, hard: 0.5 };

/** Whether a moment of a voice looks right. */
export function isRight(
  { note, heard }: SingVoice,
  asked: KaraokeNote | null,
  difficulty: SingDifficulty,
): boolean {
  if (!asked || !heard) return false;
  if (asked.pitch === null) return true;
  return note !== null && Math.abs(near(note, asked.pitch) - asked.pitch) <= REACH[difficulty];
}
