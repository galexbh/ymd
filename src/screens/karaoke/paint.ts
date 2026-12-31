// The notes of a song and the voice of who sings it, on a canvas: thirty bars and a line that change
// at every frame.
import type { KaraokeNote, SingDifficulty, SingVoice } from "../../ipc/types";
import { firstAfter, fold, heightOf, isRight, near, noteAt, type Scale } from "./notes";

/** Milliseconds that are seen before and after what sounds now. */
const PAST_MS = 1200;
const AHEAD_MS = 4000;
/** Two moments of a voice further apart than this are not one line. */
const GAP_MS = 150;
const BAR = 14;
const EDGE = 22;

/** The colours of the stage, as the theme has them. */
export function inksOf(canvas: HTMLElement) {
  const style = getComputedStyle(canvas);
  const ink = (name: string) => style.getPropertyValue(name).trim();
  return {
    next: ink("--sing-ink"),
    past: ink("--sing-missed"),
    right: ink("--sing-right"),
    voice: ink("--sing-focus"),
    off: ink("--sing-off"),
    now: ink("--sing-progress"),
    grid: ink("--sing-grid"),
    ground: ink("--sing-board"),
  };
}
export type Inks = ReturnType<typeof inksOf>;

export interface Painter {
  x: CanvasRenderingContext2D;
  width: number;
  height: number;
  ink: Inks;
  scale: Scale;
  notes: KaraokeNote[];
  difficulty: SingDifficulty;
}

/** The notes that come, the ones that went, and the voice over them. */
export function paint(
  { x, width, height, ink, scale, notes, difficulty }: Painter,
  ms: number,
  voices: readonly SingVoice[],
) {
  const each = width / (PAST_MS + AHEAD_MS);
  const across = (at: number) => (at - ms + PAST_MS) * each;
  const down = (pitch: number) => height - EDGE - heightOf(pitch, scale) * (height - 2 * EDGE);
  const middle = (scale.low + scale.high) / 2;
  const pitchOf = (note: KaraokeNote) => (note.pitch === null ? middle : fold(note.pitch, scale));
  x.clearRect(0, 0, width, height);

  x.strokeStyle = ink.grid;
  x.lineWidth = 1;
  x.beginPath();
  for (let i = 0; i < 6; i++) {
    const y = Math.round(EDGE + ((height - 2 * EDGE) * i) / 5) + 0.5;
    x.moveTo(0, y);
    x.lineTo(width, y);
  }
  x.stroke();

  const bar = (from: number, to: number, note: KaraokeNote) => {
    const [left, right] = [across(from), across(to) - 2];
    if (right - left < 1) return;
    // One that only asks for a voice is thinner: any note will do.
    const high = note.pitch === null ? BAR / 2 : BAR;
    x.beginPath();
    x.roundRect(left, down(pitchOf(note)) - high / 2, right - left, high, high / 2);
    x.fill();
  };
  const seen: KaraokeNote[] = [];
  for (let i = firstAfter(notes, ms - PAST_MS); i < notes.length; i++) {
    if (notes[i].start > ms + AHEAD_MS) break;
    seen.push(notes[i]);
  }
  for (const note of seen) {
    x.fillStyle = note.start < ms ? ink.past : ink.next;
    bar(note.start, note.end, note);
  }

  const heard = voices.filter((voice) => voice.ms >= ms - PAST_MS);
  // What was sung well fills its note.
  x.fillStyle = ink.right;
  for (const note of seen) {
    let from: number | null = null;
    let until = 0;
    for (const voice of heard) {
      if (voice.ms < note.start || voice.ms >= note.end) continue;
      const right = isRight(voice, note, difficulty);
      if (from !== null && (!right || voice.ms - until > GAP_MS)) {
        bar(from, until, note);
        from = null;
      }
      if (right) {
        from ??= voice.ms;
        until = voice.ms;
      }
    }
    if (from !== null) bar(from, until, note);
  }

  x.lineWidth = 4;
  x.lineCap = x.lineJoin = "round";
  let last: { ms: number; pitch: number; right: boolean } | null = null;
  for (const voice of heard) {
    if (voice.note === null) {
      last = null;
      continue;
    }
    const asked = noteAt(notes, voice.ms);
    const pitch = asked?.pitch == null ? fold(voice.note, scale) : near(voice.note, pitchOf(asked));
    const right = isRight(voice, asked, difficulty);
    if (last && voice.ms - last.ms <= GAP_MS && Math.abs(pitch - last.pitch) < 6) {
      x.strokeStyle = right ? ink.voice : ink.off;
      x.beginPath();
      x.moveTo(across(last.ms), down(last.pitch));
      x.lineTo(across(voice.ms), down(pitch));
      x.stroke();
    }
    last = { ms: voice.ms, pitch, right };
  }

  x.fillStyle = ink.now;
  x.fillRect(across(ms) - 1, 6, 2, height - 12);
  // At the end of the line, wherever that is: a voice comes later than what is heard.
  if (last) {
    x.beginPath();
    x.arc(across(last.ms), down(last.pitch), 8, 0, 2 * Math.PI);
    x.fillStyle = last.right ? ink.voice : ink.off;
    x.fill();
    x.lineWidth = 3;
    x.strokeStyle = ink.ground;
    x.stroke();
  }
}
