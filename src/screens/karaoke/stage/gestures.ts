// What a character can do. All of them move alike: a character only brings its drawings.
import { clamp, ease, mix, spring } from "./motion";

/** How a body is. The angles are in degrees, and what moves, in the units of a character. */
export interface Pose {
  x: number;
  y: number;
  /** the body, to the right */
  lean: number;
  head: number;
  headY: number;
  /** the free arm, and its forearm from it: 0 hangs, and it opens outwards */
  arm: number;
  forearm: number;
  /** the microphone, from the mouth */
  micX: number;
  micY: number;
  /** 0 with it at the mouth, 1 with it resting on the chest */
  rest: number;
  /** the legs */
  spread: number;
  /** the mouth: how open, and how wide */
  mouth: number;
  wide: number;
  /** 1 open, 0 closed */
  eyes: number;
  /** over a half, they close with joy */
  joy: number;
  /** −1 worried, 1 up */
  brow: number;
}

export const REST: Pose = {
  x: 0,
  y: 0,
  lean: 0,
  head: 0,
  headY: 0,
  arm: 14,
  forearm: 10,
  micX: 0,
  micY: 0,
  rest: 0,
  spread: 5,
  mouth: 0,
  wide: 0,
  eyes: 1,
  joy: 0,
  brow: 0,
};

/** Changes a pose at a moment of a gesture, from 0 to 1. */
type Move = (at: number, pose: Pose) => void;

export interface Gesture {
  seconds: number;
  /** A gesture gives way to those with a higher one, and never to the others. */
  rank: number;
  /** Two ways to do it, one after the other. */
  ways: [Move, Move];
}

export type GestureName = "cheer" | "perfect" | "streak" | "hello" | "bow" | "record";

/** Up, a while there, and down. */
function held(at: number, up: number, down: number): number {
  if (at < up) return spring(at / up);
  return at > down ? 1 - ease((at - down) / (1 - down)) : 1;
}
const wave = (at: number, times: number) => Math.sin(at * 2 * Math.PI * times);
const hops = (at: number, times: number) => Math.abs(Math.sin(at * Math.PI * times));

function raise(pose: Pose, arm: number, forearm: number, by: number) {
  pose.arm = mix(pose.arm, arm, by);
  pose.forearm = mix(pose.forearm, forearm, by);
}
const smile = (pose: Pose, by: number) => (pose.joy = Math.max(pose.joy, clamp(by)));

export const GESTURES: Record<GestureName, Gesture> = {
  // A line that went away: a nod, and on to the next one.
  cheer: {
    seconds: 0.8,
    rank: 1,
    ways: [
      (at, pose) => {
        const by = held(at, 0.22, 0.72);
        raise(pose, 40, 118, by);
        pose.head += 9 * by;
        pose.brow = 0.4 * by;
      },
      (at, pose) => {
        const by = held(at, 0.22, 0.72);
        raise(pose, 30, 60, by);
        pose.head += 6 * wave(at, 1.5) * by;
        pose.brow = 0.4 * by;
      },
    ],
  },
  perfect: {
    seconds: 0.7,
    rank: 2,
    ways: [
      (at, pose) => {
        const by = held(at, 0.22, 0.72);
        raise(pose, 152, 18, by);
        pose.head += 5 * by;
        pose.y -= 16 * Math.sin(Math.PI * clamp(at / 0.5));
        smile(pose, by);
      },
      (at, pose) => {
        const by = held(at, 0.22, 0.72);
        raise(pose, 62, 92, by);
        pose.lean -= 5 * by;
        pose.head -= 6 * by;
        smile(pose, by);
      },
    ],
  },
  streak: {
    seconds: 1.3,
    rank: 3,
    ways: [
      (at, pose) => {
        const by = held(at, 0.16, 0.8);
        raise(pose, 168, 8, by);
        pose.forearm += 12 * wave(at, 3) * by;
        pose.y -= 26 * hops(at, 2) * by;
        pose.spread += 4 * by;
        smile(pose, by);
      },
      (at, pose) => {
        const by = held(at, 0.16, 0.8);
        raise(pose, 100, 70, by);
        pose.forearm += 16 * wave(at, 2) * by;
        pose.lean += 7 * wave(at, 1) * by;
        pose.y -= 14 * hops(at, 3) * by;
        smile(pose, by);
      },
    ],
  },
  hello: {
    seconds: 1.5,
    rank: 4,
    ways: [
      (at, pose) => {
        const by = held(at, 0.22, 0.72);
        raise(pose, 136, 34, by);
        pose.forearm += 24 * wave(at, 3) * by;
        pose.head += 6 * by;
        smile(pose, by);
      },
      (at, pose) => {
        const by = held(at, 0.22, 0.72);
        raise(pose, 150, 20, by);
        pose.forearm += 18 * wave(at, 2.5) * by;
        pose.lean -= 4 * by;
        smile(pose, by);
      },
    ],
  },
  bow: {
    seconds: 1.9,
    rank: 5,
    ways: [
      (at, pose) => {
        const by = held(at, 0.3, 0.68);
        raise(pose, 64, -34, by);
        pose.lean += 24 * by;
        pose.head += 17 * by;
        pose.rest = Math.max(pose.rest, clamp(by));
        smile(pose, by);
      },
      (at, pose) => {
        const by = held(at, 0.3, 0.68);
        raise(pose, 30, 20, by);
        pose.lean += 18 * by;
        pose.head += 20 * by;
        pose.rest = Math.max(pose.rest, clamp(by));
        smile(pose, by);
      },
    ],
  },
  record: {
    seconds: 2.6,
    rank: 6,
    ways: [
      (at, pose) => {
        const by = held(at, 0.12, 0.86);
        raise(pose, 166, 6, by);
        pose.micX += 70 * by;
        pose.micY -= 210 * by;
        pose.rest *= 1 - clamp(by);
        pose.y -= 30 * hops(at, 4) * by;
        pose.spread += 5 * by;
        pose.mouth = Math.max(pose.mouth, 0.75 * by);
        smile(pose, by);
      },
      (at, pose) => {
        const by = held(at, 0.12, 0.86);
        raise(pose, 140, 48, by);
        pose.micX += 90 * by;
        pose.micY -= 190 * by;
        pose.rest *= 1 - clamp(by);
        pose.lean -= 6 * by;
        pose.y -= 22 * hops(at, 3) * by;
        pose.mouth = Math.max(pose.mouth, 0.6 * by);
        smile(pose, by);
      },
    ],
  },
};
