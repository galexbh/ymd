// The turns of a room: whose it is, who comes next, and what is still seen of them once everybody
// sang. While it is played, the first one that is not over is the one who sings.
import type { Room, RoomPerson, RoomSong, RoomTurn, SingDifficulty } from "../../../ipc/types";
import { ranking, type Ranked } from "../ranking";
import { isReady, personOf } from "./people";

export const isOver = ({ state }: RoomTurn) => state === "done" || state === "left";

/** The place of the one who sings; −1 if nobody is left. */
export const nowIn = (turns: RoomTurn[]) => turns.findIndex((turn) => !isOver(turn));
export const nextIn = (turns: RoomTurn[], at: number): RoomTurn | undefined =>
  turns.slice(at + 1).find((turn) => !isOver(turn));
/** The last one who sang to the end before that place, or −1. */
export const beforeIn = (turns: RoomTurn[], at: number): number =>
  turns.slice(0, at).reduce((last, { state }, i) => (state === "done" ? i : last), -1);

/** What is on the stage: the turns that are sung, or those that were. */
export interface Table {
  turns: RoomTurn[];
  song: RoomSong;
  difficulty: SingDifficulty;
  /** the people of then: somebody may have left when what they did is told */
  people: RoomPerson[];
  playing: boolean;
}

const isSame = (a: RoomSong, b: RoomSong | null) =>
  a.title === b?.title && a.ms === b.ms && a.site === b.site;

/** Whoever saw them sing sees what each one did, until they go back to the room or there is another
 * song: a new plan does not take it away. */
export function tableOf(before: Table | null, room: Room): Table | null {
  const { phase, turns, song, difficulty, playing } = room;
  if (phase.kind !== "in" || !song) return null;
  const known = before?.people.filter(({ id }) => !personOf(room, id)) ?? [];
  const people = [...room.people, ...known];
  if (playing) return { turns, song, difficulty, people, playing };
  if (!before || !isSame(before.song, song) || turns.length === 0) return null;
  // The points of the last one come when nobody is left.
  const now = turns.every(isOver) ? { ...before, turns, people } : before;
  return now.turns.some((turn) => turn.score) ? { ...now, playing } : null;
}

/** Whether the song can be heard here: without it there is nothing to follow. */
export const canFollow = (room: Room): boolean => personOf(room, room.me)?.copy.kind === "ready";

/** The room already knows that these sing, in this order and this hard. */
export const isPlanned = (room: Room, who: number[], difficulty: SingDifficulty): boolean =>
  room.difficulty === difficulty &&
  room.turns.length === who.length &&
  room.turns.every(({ who: one, state }, i) => one === who[i] && state === "next");

export const rankingOf = (turns: RoomTurn[]): Ranked[] =>
  ranking(
    turns.map((turn) => turn.name),
    turns.map((turn) => turn.score),
  );

/** The stage knows this many. */
export const SEATS = 4;

/** Who is in each seat while the one of that place sings: they, and those who come next. Each one
 * keeps their seat, so nobody jumps from one to another; where nobody is left, somebody who sang
 * stays. */
export function seatsAt(count: number, at: number): number[] {
  const seats = Math.min(SEATS, count);
  return Array.from({ length: seats }, (_, seat) => {
    const next = at + ((seat - at + seats * count) % seats);
    return next < count ? next : next - seats;
  });
}

/** The same before they begin: whoever sang says goodbye, and then somebody takes their seat. */
export const seatsBetween = (count: number, before: number, at: number): number[] =>
  seatsAt(count, before < 0 ? at : Math.max(before, at - SEATS + 1));

/** At the end, those who did best. */
export function seatsAtEnd(count: number, ranked: Ranked[]): number[] {
  if (count <= SEATS) return seatsAt(count, 0);
  const best = ranked.map((one) => one.seat);
  const others = Array.from({ length: count }, (_, seat) => seat);
  return [...best, ...others.filter((seat) => !best.includes(seat))].slice(0, SEATS);
}

/** Who is still needed to begin, and those who could without them. */
export const missingIn = (people: RoomPerson[]) => people.filter((one) => !isReady(one));
export const readyIn = (people: RoomPerson[]) =>
  people.filter((one) => isReady(one) && !one.listens);
