// What happens on the stage: who is on it, the lights, the curtain and what blooms. It hears how the
// song goes and answers with what to draw. It gives no orders to anybody and counts no points.
import type { KaraokePulse } from "../../../ipc/types";
import { evenIn, type Even, type Layout, type Spot } from "./layout";
import { clamp, mix, toward } from "./motion";
import { STILL, flashes, glowAt, grooveAt, idle, type Groove } from "./pulse";
import { Puppet } from "./puppet";
import { BLOOM_AT, LIGHTS_AT, NO_STREAK, type Streak } from "./streak";

/** Everybody has a seat, in the order in which they sing. */
export type Scene =
  /** the song is about to open, behind the curtain; with `gone`, whoever sings it is not there */
  | { at: "closed"; who: number; gone?: boolean }
  | { at: "song"; who: number }
  /** one leaves and `who` is next */
  | { at: "turn"; who: number }
  /** the one who won, or everybody who shares the first place */
  | { at: "results"; first: number[]; record: boolean };

/** The one who has the stage in a scene. */
const whoOf = (scene: Scene) => (scene.at === "results" ? (scene.first[0] ?? 0) : scene.who);

/** What the stage hears of the song at a moment. */
export interface Moment {
  ms: number;
  /** how loud they sing, from 0 to 1 */
  voice: number;
  /** the note that is asked for, from −1 to 1 */
  pitch: number;
}

export interface Actor {
  seat: number;
  puppet: Puppet;
  /** in parts of the stage, so that it can change size */
  spot: Spot;
}

export interface Petal {
  x: number;
  y: number;
  speed: number;
  turn: number;
  sway: number;
  size: number;
  coral: boolean;
}

const CURTAIN_S = 0.9;
const BLOOM_S = 1.3;
const LIGHTS_S = 0.7;
/** Time to say goodbye before the curtain closes. */
const FAREWELL_S = 1.6;
/** With the song stopped, they get to their rest; and at the end they go on for a while. */
const SETTLE_S = 1.2;
const LINGER_S = 12;
const PETALS = 22;
/** Out of sight, at the left. */
const OUTSIDE = -0.12;

const partOf = ({ x, y, h }: Spot, to: Layout): Spot => ({ x: x / to.w, y: y / to.h, h: h / to.h });

export class Show {
  /** from 0 to 1: the lights, what blooms, and how closed the curtain is */
  lights = 0;
  bloom = 0;
  curtain = 1;
  /** how bright the lamps are now */
  glow = 1;
  /** from side to side, for what hangs */
  sway = 0;
  scene: Scene = { at: "closed", who: 0 };
  /** the seats of those who are even at the end: all of them have the stage; nobody, if one won */
  even: number[] = [];
  /** the one who has the stage: in a turn, the one who sang until the curtain closes */
  leading = 0;
  /** the leading one is in front of the curtain */
  inFront = false;
  readonly petals: Petal[] = [];
  readonly actors: Actor[];
  private streak = NO_STREAK;
  private layout: Layout | null = null;
  private pulse: KaraokePulse = { beats: null, loudness: [] };
  private flashing: number[] = [];
  /** seconds since the scene began, and those that are left with something moving */
  private since = 0;
  private left = 0;

  /** who draws it, to be told that there is something new */
  changed: () => void = () => {};

  constructor(
    cast: number,
    /** for who asked for less motion: it only changes from one picture to another */
    readonly still = false,
  ) {
    this.actors = Array.from({ length: cast }, (_, seat) => ({
      seat,
      puppet: new Puppet(seat * 1.3, seat === 0),
      spot: { x: 0, y: 0, h: 0 },
    }));
  }

  /** Whether there is something to draw though the song is stopped. */
  get moves(): boolean {
    return !this.still && this.left > 0;
  }

  /** Who has the stage and its light. */
  get front(): Actor[] {
    return this.actors.filter(({ seat }) => this.leads(seat));
  }

  private leads(seat: number): boolean {
    return this.even.length > 0 ? this.even.includes(seat) : seat === this.leading;
  }

  get lit(): boolean {
    return this.scene.at === "results" || this.streak.count >= LIGHTS_AT;
  }

  get blooms(): boolean {
    return this.scene.at === "results" || this.streak.count >= BLOOM_AT;
  }

  /** What its music does, once it is known. */
  hear(pulse: KaraokePulse): void {
    this.pulse = pulse;
    this.flashing = flashes(pulse);
  }

  go(scene: Scene): void {
    const before = this.scene;
    this.scene = scene;
    this.even = scene.at === "results" && scene.first.length > 1 ? scene.first : [];
    this.since = 0;
    this.left = scene.at === "turn" || scene.at === "results" ? LINGER_S : SETTLE_S;
    if (scene.at === "turn" && before.at === "song") {
      this.lead(before.who);
      this.puppet(before.who)?.play("bow");
    } else if (scene.at === "turn") this.enter(scene.who);
    else if (scene.at === "results") {
      this.inFront = false;
      this.lead(whoOf(scene));
      for (const { puppet } of this.front) puppet.play(scene.record ? "record" : "bow");
    } else {
      // Whoever had the turn before may still be in front of the curtain.
      if (scene.at === "closed" && scene.gone) this.inFront = false;
      this.lead(scene.who);
    }
    if (this.still) this.pose();
    this.changed();
  }

  /** The song stopped or goes on. */
  settle(): void {
    this.left = Math.max(this.left, SETTLE_S);
    this.changed();
  }

  /** How the last line went. */
  went(streak: Streak): void {
    const more = streak.count > this.streak.count;
    this.streak = streak;
    if (this.still) {
      this.pose();
      return this.changed();
    }
    const who = this.puppet(this.leading);
    if (more && streak.count % LIGHTS_AT === 0) who?.play("streak");
    else if (streak.verdict === "perfect") who?.play("perfect");
    else if (streak.verdict === "missed") who?.play("cheer");
  }

  /** Goes on for so many seconds. */
  step(seconds: number, moment: Moment): void {
    if (this.still) return;
    this.since += seconds;
    this.left -= seconds;
    const groove = this.groove(moment);
    this.sway = groove.side;
    this.glow = glowAt(this.flashing, moment.ms);
    this.lights = toward(this.lights, Number(this.lit), seconds / LIGHTS_S);
    this.bloom = toward(this.bloom, Number(this.blooms), seconds / BLOOM_S);
    this.curtain = toward(this.curtain, this.closed(), seconds / CURTAIN_S);
    if (this.curtain === 0) this.inFront = false;
    if (this.scene.at === "turn" && this.curtain === 1 && this.leading !== this.scene.who) {
      this.enter(this.scene.who);
    }
    for (const actor of this.actors) {
      const leads = actor.seat === this.leading;
      const sings = leads && this.scene.at === "song";
      const cue = { groove, voice: sings ? moment.voice : 0, pitch: sings ? moment.pitch : 0 };
      actor.puppet.update(seconds, cue);
      this.walk(actor, seconds);
    }
    this.fall(seconds);
  }

  /** The stage has another size: everybody goes to their place at once. */
  resize(layout: Layout): void {
    this.layout = layout;
    this.place();
  }

  private place(): void {
    for (const actor of this.actors) actor.spot = this.spotOf(actor);
  }

  private closed(): number {
    const { at } = this.scene;
    if (at === "turn") return Number(this.since > FAREWELL_S || this.inFront);
    return Number(at === "closed");
  }

  private groove({ ms }: Moment): Groove {
    const { at } = this.scene;
    if (at === "song") return grooveAt(this.pulse, ms);
    return at === "closed" ? STILL : idle(this.since, 0.6 * clamp(this.left / 2));
  }

  private puppet(seat: number): Puppet | undefined {
    return this.actors[seat]?.puppet;
  }

  private lead(who: number): void {
    this.leading = who;
    this.actors.forEach(({ puppet, seat }) => puppet.lead(this.leads(seat)));
  }

  /** Comes from the side, in front of the curtain. */
  private enter(who: number): void {
    this.lead(who);
    this.inFront = true;
    this.left = LINGER_S;
    const actor = this.actors[who];
    if (!actor) return;
    actor.spot = { ...this.spotOf(actor), x: OUTSIDE };
    actor.puppet.play("hello");
  }

  private spotOf({ seat, spot: now }: Actor): Spot {
    const { layout, even } = this;
    if (!layout) return now;
    if (even.length > 0) return this.share(evenIn(layout, even.length), seat, layout);
    const results = this.scene.at === "results";
    let spot = results ? layout.winner : layout.lead;
    if (seat !== this.leading) {
      // The next one to sing is the first of those who wait.
      const cast = this.actors.length;
      const place = ((seat - this.leading + cast) % cast) - 1;
      spot = (results ? layout.others : layout.waiting)[place] ?? spot;
    }
    return partOf(spot, layout);
  }

  /** Those who are even in front, in the order in which they sang, and the others behind. */
  private share({ front, behind }: Even, seat: number, layout: Layout): Spot {
    const all = this.leads(seat) ? front : behind;
    const same = this.actors.filter((one) => this.leads(one.seat) === this.leads(seat));
    const place = same.findIndex((one) => one.seat === seat);
    return partOf(all[place] ?? layout.winner, layout);
  }

  private walk(actor: Actor, seconds: number): void {
    const [{ spot }, to] = [actor, this.spotOf(actor)];
    const share = 1 - Math.exp(-5 * seconds);
    actor.spot = {
      x: mix(spot.x, to.x, share),
      y: mix(spot.y, to.y, share),
      h: mix(spot.h, to.h, share),
    };
  }

  private fall(seconds: number): void {
    const { petals } = this;
    if (this.bloom > 0.5 && petals.length < PETALS && Math.random() < seconds * 9) {
      const [some, turn] = [Math.random(), Math.random() * 7];
      const speed = 34 + 30 * some;
      const size = 13 + 11 * Math.random();
      petals.push({ x: Math.random(), y: -20, speed, turn, sway: turn, size, coral: some > 0.6 });
    }
    for (const petal of petals) {
      petal.y += petal.speed * seconds;
      petal.turn += 0.9 * seconds;
      petal.sway += 1.7 * seconds;
    }
    const over = petals.findIndex((petal) => petal.y > (this.layout?.h ?? 0) + 20);
    if (over >= 0) petals.splice(over, 1);
  }

  /** The picture of a scene, for who asked for less motion. */
  private pose(): void {
    const { at } = this.scene;
    this.lead(whoOf(this.scene));
    this.inFront = at === "turn";
    this.curtain = Number(at === "turn" || at === "closed");
    this.lights = Number(this.lit);
    this.bloom = Number(this.blooms);
    for (const { puppet, seat } of this.actors) {
      puppet.freeze(this.leads(seat) && at !== "song" ? 1 : 0);
    }
    this.place();
  }
}
