// How much room somebody takes. The stage is measured for the two characters of ymd: one that gets
// further than them, with a big head for example, is drawn smaller, so that nobody gets to the notes
// or out of their place.
import { INCLUDED } from "../../../store/characters";
import type { Character } from "./characters";
import type { GestureName, Pose } from "./gestures";
import { Puppet } from "./puppet";
import { assemble, turned } from "./skeleton";

/** How far somebody gets from the middle of their feet, for how tall they are. */
export interface Extent {
  left: number;
  right: number;
  up: number;
}

/** What the corners of all the pieces get to in some poses. */
export function extentOf(who: Character, poses: Pose[]): Extent {
  let [left, right, up] = [0, 0, 0];
  for (const pose of poses) {
    for (const { piece, x, y, turn } of assemble(who, pose)) {
      const { w, h, pivot, scale, flip } = who.pieces[piece];
      const across = flip ? -scale : scale;
      for (const cx of [0, w]) {
        for (const cy of [0, h]) {
          const far = turned({ x: (cx - pivot.x) * across, y: (cy - pivot.y) * scale }, turn);
          left = Math.max(left, -x - far.x);
          right = Math.max(right, x + far.x);
          up = Math.max(up, -y - far.y);
        }
      }
    }
  }
  return { left: left / who.tall, right: right / who.tall, up: up / who.tall };
}

/** What is done while the notes are there, and how one greets in their card. */
const GESTURES_SEEN: GestureName[] = ["cheer", "perfect", "streak", "hello"];
const STEP_S = 0.05;

/** All that a body does when it sings out loud: with the beat, to each side, high and low, and in
 * the two ways of each gesture. */
export function acting(): Pose[] {
  const poses: Pose[] = [];
  for (const drop of [0, 1]) {
    for (const side of [-1, 1]) {
      for (const pitch of [-1, 1]) {
        const puppet = new Puppet();
        const go = () => {
          puppet.update(STEP_S, { groove: { drop, side, power: 1 }, voice: 1, pitch });
          poses.push(puppet.pose);
        };
        for (let i = 0; i < 1 / STEP_S; i++) go();
        for (const name of [...GESTURES_SEEN, ...GESTURES_SEEN]) {
          puppet.play(name);
          while (puppet.gesture) go();
        }
      }
    }
  }
  return poses;
}

/** What there is for each one: what those of ymd need. */
let room: { poses: Pose[]; most: Extent } | null = null;

function roomForAll() {
  if (room) return room;
  const poses = acting();
  const need = INCLUDED.map(({ data }) => extentOf(data, poses));
  const most = (side: keyof Extent) => Math.max(...need.map((one) => one[side]));
  room = { poses, most: { left: most("left"), right: most("right"), up: most("up") } };
  return room;
}

const fits = new WeakMap<Character, number>();

/** How big somebody is drawn, for how tall the layout wants them: 1 for those of ymd and for whoever
 * takes no more room than them. */
export function fitOf(who: Character): number {
  const known = fits.get(who);
  if (known !== undefined) return known;
  const { poses, most } = roomForAll();
  const { left, right, up } = extentOf(who, poses);
  const fit = Math.min(1, most.left / left, most.right / right, most.up / up);
  fits.set(who, fit);
  return fit;
}
