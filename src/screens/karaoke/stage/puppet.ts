// Who acts: what a voice and the music do to a body. It is only sums; `drawing.ts` puts the paper.
import { GESTURES, REST, type GestureName, type Pose } from "./gestures";
import { clamp, ease, mix, toward } from "./motion";
import type { Groove } from "./pulse";

/** A mouth takes this long to open whole, and to close: after this much silence it always is. */
const OPENS = 0.06;
export const CLOSES = 0.15;
/** From one gesture to another, without a jump. */
const BLENDS = 0.16;

/** What a character is given to act with. */
export interface Cue {
  groove: Groove;
  /** how loud they sing, from 0 to 1 */
  voice: number;
  /** the note that is asked for, from −1 to 1; 0 without one */
  pitch: number;
}

export class Puppet {
  pose: Pose;
  private mouth = 0;
  private pitch = 0;
  private acting: { name: GestureName; way: number; at: number } | null = null;
  /** how many times each gesture was done */
  private readonly done: Partial<Record<GestureName, number>> = {};
  private blink: number;
  private blinks = 0;
  /** what is left of the pose that there was, and how much of the change is over */
  private from: Pose | null = null;
  private blended = 0;

  constructor(
    /** so that two of them don't move as one */
    private readonly seed = 0,
    private sings = true,
  ) {
    this.pose = this.standing();
    this.blink = 1.4 + seed;
  }

  get gesture(): GestureName | null {
    return this.acting?.name ?? null;
  }

  /** Which of its two ways the gesture that is going on has. */
  get way(): number | null {
    return this.acting?.way ?? null;
  }

  /** Does something, unless there is something bigger going on. */
  play(name: GestureName): void {
    if (this.acting && GESTURES[this.acting.name].rank > GESTURES[name].rank) return;
    const times = this.done[name] ?? 0;
    this.done[name] = times + 1;
    this.acting = { name, way: times % 2, at: 0 };
    this.change();
  }

  /** To sing, or to listen to others. */
  lead(sings: boolean): void {
    if (this.sings === sings) return;
    this.sings = sings;
    this.change();
  }

  /** As a photograph, for who asked for less motion. */
  freeze(joy = 0): void {
    this.acting = null;
    this.from = null;
    this.mouth = 0;
    this.pose = { ...this.standing(), joy };
  }

  update(seconds: number, { groove, voice, pitch }: Cue): void {
    const wanted = this.sings ? clamp(voice) : 0;
    this.mouth = toward(this.mouth, wanted, seconds / (wanted > this.mouth ? OPENS : CLOSES));
    this.pitch = mix(this.pitch, this.sings ? pitch : 0, clamp(seconds * 7));

    const pose = this.standing();
    this.dance(pose, groove);
    if (this.sings) this.sing(pose);
    this.look(pose, seconds);
    this.act(pose, seconds);
    if (this.from) {
      this.blended += seconds / BLENDS;
      if (this.blended >= 1) this.from = null;
      else blend(this.from, pose, ease(this.blended));
    }
    this.pose = pose;
  }

  private standing(): Pose {
    return { ...REST, rest: this.sings ? 0 : 1 };
  }

  private change(): void {
    this.from = { ...this.pose };
    this.blended = 0;
  }

  private dance(pose: Pose, { drop, side, power }: Groove): void {
    const much = this.sings ? 0.3 + power : 0.7 * power;
    pose.y = 9 * drop * much;
    pose.spread += 2.4 * drop * much;
    pose.lean = 2.6 * side * much;
    pose.x = 9 * side * much;
    pose.head = (2.5 * drop - 3.2 * side) * much;
    pose.headY = 3 * drop * much;
    pose.arm += 7 * side * much;
    pose.forearm += 9 * drop * much;
  }

  private sing(pose: Pose): void {
    const { mouth, pitch } = this;
    pose.mouth = mouth;
    pose.wide = pitch;
    // A high note goes with the head up.
    pose.head -= 7 * pitch;
    pose.headY -= 7 * pitch;
    pose.arm += 12 * mouth;
    pose.forearm += 16 * mouth;
    pose.brow = 0.35 * mouth + 0.3 * pitch;
    pose.eyes = 1 - 0.28 * mouth;
    if (pitch > 0.2) pose.joy = clamp((mouth - 0.62) * 4) * 0.9;
  }

  private look(pose: Pose, seconds: number): void {
    this.blink -= seconds;
    if (this.blink < 0.13) pose.eyes *= clamp(Math.abs(this.blink - 0.06) / 0.065);
    if (this.blink >= 0) return;
    this.blinks++;
    this.blink = 2.2 + 2.6 * Math.abs(Math.sin(this.blinks * 7.1 + this.seed));
  }

  private act(pose: Pose, seconds: number): void {
    const { acting } = this;
    if (!acting) return;
    const gesture = GESTURES[acting.name];
    acting.at += seconds / gesture.seconds;
    if (acting.at < 1) gesture.ways[acting.way](acting.at, pose);
    else this.acting = null;
  }
}

/** Leaves `pose` on its way from `from`. The mouth has its own times. */
function blend(from: Pose, pose: Pose, share: number): void {
  const { mouth } = pose;
  for (const key of Object.keys(pose) as (keyof Pose)[]) {
    pose[key] = mix(from[key], pose[key], share);
  }
  pose.mouth = mouth;
}
