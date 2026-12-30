// What is seen of a room in its theater of paper, and where each thing goes. The line of who is going
// to sing begins next to the stage, at the left, and the door is at the other end.
import type { Performer } from "../../../store/characters";
import { clamp } from "../stage/motion";

export interface Standing {
  /** `RoomPerson.id` */
  id: number;
  who: Performer;
  /** their lamp: they are ready to sing */
  lit: boolean;
  /** they are in the light, and not in the shade: nothing of theirs is missing */
  bright: boolean;
  /** they lost the connection: only their shape is left */
  away: boolean;
}

export interface Scene {
  view: "inside" | "outside";
  /** in the order in which they are in the line */
  people: Standing[];
  /** who is at the door */
  caller: Performer | null;
  door: "open" | "shut";
  /** the curtain of the stage */
  curtain: "open" | "shut";
  /** lamps that are lit with nobody under them: how something goes, from 0 to `LAMPS` */
  lamps: number | null;
  /** the street: whether there is light at the door, and who is in front of it */
  outside: { lamp: boolean; who: Performer | null };
}

/** Nobody is there, and nothing happens. */
export const QUIET: Scene = {
  view: "inside",
  people: [],
  caller: null,
  door: "shut",
  curtain: "shut",
  lamps: null,
  outside: { lamp: false, who: null },
};

/** The ones that hang when there are no people under them. */
export const LAMPS = 6;

export interface Plan {
  w: number;
  h: number;
  /** the width of the way out to the stage, and of the wall with the door */
  opening: number;
  door: number;
  /** places in the line, and the width of each one */
  slots: number;
  column: number;
  /** there is only room for a word under the way out */
  brief: boolean;
}

/** The places that are marked on the floor, if there is room. */
const PLACES = 8;

/** How wide a door is for its height, and what its frame and its sides take. */
const DOOR = 0.53;
const AROUND = 36;
/** With this much for each one, nobody is short of room. */
const ROOMY = 128;
/** The least that a place takes while there are places left: a name and a surname fit under it,
 * also in the wide letters of Linux. */
const WIDE = 200;

/** `ticket`: there is something to press under the door. `letters`: how big they are, 1 being what is
 * usual; what is under the picture grows with them. */
export function planOf(w: number, h: number, people: number, ticket: boolean, letters = 1): Plan {
  const crowd = people > 5;
  const opening = clamp(w * (crowd ? 0.11 : 0.16), 76 * letters, (crowd ? 190 : 270) * letters);
  const whole = h * 0.5 * DOOR + AROUND;
  // As wide as the door is, if a crowd leaves room for it; more, if there is something to press.
  const fits = !crowd || ticket || (w - opening - whole) / people >= ROOMY;
  const [least, most, share] = ticket
    ? [Math.min(190 * letters, w * 0.32), 272 * letters, 0.2]
    : [48, 190, crowd ? 0.07 : 0.12];
  const door = Math.max(clamp(w * share, least, most), fits ? whole : 0);
  const rest = w - opening - door;
  const roomy = Math.floor(rest / clamp(w / 5, WIDE * letters, 240 * letters));
  const slots = Math.max(people, Math.min(PLACES, roomy), 1);
  return { w, h, opening, door, slots, column: rest / slots, brief: opening < 100 * letters };
}

/** The door of the wings. Without room for all of it, the end of the wall cuts it. */
export function doorOf({ w, h, door }: Plan): { middle: number; wide: number; high: number } {
  const high = Math.min(h * 0.68, Math.max(door * 1.35, h * 0.5));
  const wide = high * DOOR;
  return { wide, high, middle: Math.max(w - door / 2, w - door + wide / 2 + 12) };
}

/** The middle of a place of the line. */
export const middleOf = ({ opening, column }: Plan, place: number) =>
  opening + column * (place + 0.5);

/** The same text for what is drawn the same. */
export function lookOf({ people, caller, ...rest }: Scene, plan: Plan): string {
  const { lamp, who } = rest.outside;
  return JSON.stringify([
    ...people.map((one) => [one.id, one.who.id, one.lit, one.bright, one.away]),
    [caller?.id, rest.view, rest.door, rest.curtain, rest.lamps, lamp, who?.id],
    Object.values(plan),
  ]);
}
