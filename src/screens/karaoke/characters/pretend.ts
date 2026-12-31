// A voice that nobody has, for a character that is being tried: it sings some lines, the lights go
// on, and it says goodbye. The stage hears it as it hears anybody.
import type { KaraokeNote, KaraokePulse, SingState, SingVoice } from "../../../ipc/types";
import { FRAME_MS, type Heard, type SingerView } from "../singer";
import { LIGHTS_AT, NO_STREAK, type Streak } from "../stage/streak";

const LINE_MS = 2200;
/** One more than what the lights need. */
const LINES = LIGHTS_AT + 1;
/** What a line has of words; the rest is to breathe. */
const SUNG = 0.84;
/** From low to high and back, so that the head goes with it. */
const TUNE = [60, 64, 67, 72, 69, 64];
export const PRETEND_MS = LINES * LINE_MS;

const NOTE_MS = (LINE_MS * SUNG) / TUNE.length;
export const PRETEND_NOTES: KaraokeNote[] = Array.from({ length: LINES }, (_, line) =>
  TUNE.map((pitch, i) => {
    const start = line * LINE_MS + i * NOTE_MS;
    return { start, end: start + NOTE_MS, pitch };
  }),
).flat();

export const PRETEND_PULSE: KaraokePulse = {
  beats: Array.from({ length: PRETEND_MS / 550 }, (_, i) => 550 * i),
  loudness: Array.from({ length: PRETEND_MS / 100 }, () => 0.7),
};

/** How loud it is at a moment, from 0 to 1: the mouth opens and closes with each note. */
export function voiceAt(ms: number): number {
  const at = ms % LINE_MS;
  if (ms >= PRETEND_MS || at >= LINE_MS * SUNG) return 0;
  return 0.2 + 0.75 * Math.sin(((at % NOTE_MS) / NOTE_MS) * Math.PI);
}

/** The lines that are over at a moment. */
export const linesAt = (ms: number) => Math.min(LINES, Math.floor(ms / LINE_MS));

/** All of them go well, and one is perfect. */
export function streakOf(lines: number): Streak {
  if (lines === 0) return NO_STREAK;
  return { count: lines, line: lines - 1, verdict: lines === 2 ? "perfect" : "good" };
}

type Follow = Parameters<Heard["onFrame"]>[0];

const viewOf = (phase: SingState["phase"]): SingerView => ({
  state: {
    ...{ runId: "", itemId: 0, phase, ms: 0, at: 0, microphone: true, remote: false },
    ...{ why: null, score: null, error: null },
  },
  ...{ error: null, count: null, line: null, why: null },
});

export class Pretender implements Heard {
  view: SingerView;
  readonly voices: SingVoice[] = [];
  private readonly followers = new Set<Follow>();
  private frame: number | undefined;
  private began: number | null = null;
  private last = 0;

  /** For who asked for less motion, it stays with the mouth closed. */
  constructor(still: boolean) {
    this.view = viewOf(still ? "paused" : "playing");
  }

  readonly onFrame = (follow: Follow): (() => void) => {
    this.followers.add(follow);
    this.roll();
    return () => {
      this.followers.delete(follow);
      if (this.followers.size > 0 || this.frame === undefined) return;
      cancelAnimationFrame(this.frame);
      this.frame = undefined;
    };
  };

  heard(): number {
    return this.began === null ? 0 : this.last - this.began;
  }

  loudness(): number {
    return this.voices[0]?.level ?? 0;
  }

  private roll(): void {
    if (this.frame !== undefined || this.view.state?.phase !== "playing") return;
    this.frame = requestAnimationFrame((frame) => {
      this.frame = undefined;
      if (frame - this.last >= FRAME_MS) this.sing(frame);
      this.roll();
    });
  }

  private sing(frame: number): void {
    this.began ??= frame;
    this.last = frame;
    const ms = this.heard();
    const level = voiceAt(ms);
    this.voices[0] = { runId: "", ms, note: null, level, heard: level > 0 };
    if (ms >= PRETEND_MS) this.view = viewOf("ended");
    this.followers.forEach((follow) => follow(frame));
  }
}
