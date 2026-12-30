// Where each piece of a character goes for a pose. The arm with the microphone looks for the mouth.
import type { Character, PieceName, Point } from "./characters";
import type { Pose } from "./gestures";
import { clamp, mix } from "./motion";

/** A piece with its joint in its place, turned so many degrees. */
export interface Placed extends Point {
  piece: PieceName;
  turn: number;
}

/** From the mouth to the microphone that is near it. */
const NEAR_MOUTH: Point = { x: 52, y: 44 };
/** Where the arm and the forearm point with the microphone on the chest. */
const RESTING = { arm: 78, forearm: -142 };
/** Over this, the free arm goes in front of the body. */
const ARM_IN_FRONT = 78;

const radians = (degrees: number) => (degrees * Math.PI) / 180;
const degrees = (angle: number) => (angle * 180) / Math.PI;

export function turned({ x, y }: Point, by: number): Point {
  const [sin, cos] = [Math.sin(radians(by)), Math.cos(radians(by))];
  return { x: x * cos - y * sin, y: x * sin + y * cos };
}
const toward = (angle: number, far: number): Point => ({
  x: Math.cos(angle) * far,
  y: Math.sin(angle) * far,
});
/** From an angle to another by the short way. */
const turnTo = (from: number, to: number, share: number) =>
  mix(from, from + ((((to - from + 180) % 360) + 360) % 360) - 180, share);
const plus = (a: Point, b: Point): Point => ({ x: a.x + b.x, y: a.y + b.y });

/** The pieces of a character from the one behind to the one in front, with its feet at the origin. */
export function assemble(who: Character, pose: Pose): Placed[] {
  const { joints, face } = who;
  const hip = { x: pose.x, y: pose.y - who.leg * Math.cos(radians(pose.spread)) };
  const leaning = (joint: Point) => plus(hip, turned(joint, pose.lean));
  const leg = (piece: PieceName, joint: Point, turn: number): Placed => ({
    piece,
    ...plus(hip, joint),
    turn: turn - pose.x * 0.12,
  });

  const free = pose.lean + pose.arm;
  const shoulder = leaning(joints.shoulderL);
  const arm: Placed[] = [
    { piece: "armL", ...shoulder, turn: free },
    {
      piece: "foreL",
      ...plus(shoulder, turned({ x: 0, y: who.arm }, free)),
      turn: free + pose.forearm,
    },
  ];
  const inFront = pose.arm >= ARM_IN_FRONT;

  const neck = plus(leaning(joints.neck), { x: 0, y: pose.headY });
  const head: Placed = { piece: "head", ...neck, turn: pose.lean * 0.5 + pose.head };
  const mouth = { x: face.mouth.x * face.scale, y: face.mouth.y * face.scale };
  const mic = plus(plus(neck, turned(mouth, head.turn)), {
    x: NEAR_MOUTH.x + pose.micX,
    y: NEAR_MOUTH.y + pose.micY,
  });
  return [
    ...(inFront ? [] : arm),
    leg("legL", joints.hipL, pose.spread),
    leg("legR", joints.hipR, -pose.spread),
    { piece: "torso", ...hip, turn: pose.lean },
    ...(inFront ? arm : []),
    head,
    ...reach(who, leaning(joints.shoulderR), mic, pose),
  ];
}

/** An arm and its forearm, from a shoulder to where the microphone has to be. */
function reach({ arm, mic }: Character, shoulder: Point, to: Point, pose: Pose): Placed[] {
  const forearm = Math.hypot(mic.x, mic.y);
  const [dx, dy] = [to.x - shoulder.x, to.y - shoulder.y];
  const far = clamp(Math.hypot(dx, dy), Math.abs(arm - forearm) + 2, arm + forearm - 2);
  const line = Math.atan2(dy, dx);
  const bend = Math.acos(clamp((arm ** 2 + far ** 2 - forearm ** 2) / (2 * arm * far), -1, 1));
  const at = plus(shoulder, toward(line, far));
  const raised = degrees(line + bend);
  const upper = turnTo(raised, RESTING.arm + pose.lean, pose.rest);
  const bent = plus(shoulder, toward(line + bend, arm));
  const reached = degrees(Math.atan2(at.y - bent.y, at.x - bent.x));
  const lower = turnTo(reached, RESTING.forearm + pose.lean, pose.rest);
  return [
    { piece: "armR", ...shoulder, turn: upper - 90 },
    {
      piece: "foreR",
      ...plus(shoulder, toward(radians(upper), arm)),
      turn: lower - degrees(Math.atan2(mic.y, mic.x)),
    },
  ];
}
