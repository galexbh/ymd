// Who is in a room, in the order in which they sing, and what is seen of them in the wings.
import type { Room, RoomCharacter, RoomPerson } from "../../../ipc/types";
import { INCLUDED, type Performer } from "../../../store/characters";
import { QUIET, type Scene } from "./plan";

/** How many fit in a room. More can be seen in it: those who the server lost take no place. */
export const PEOPLE_MAX = 8;
/** Whoever opened the room. */
const HOST = 0;
/** The first number of those who are waited for although the server does not have them. */
const LOST = 256;

export const personOf = ({ people }: Pick<Room, "people">, id: number): RoomPerson | undefined =>
  people.find((one) => one.id === id);
export const hostOf = (room: Pick<Room, "people">) => personOf(room, HOST);
/** The server has them in the room, with a connection or without it. */
export const isIn = ({ id }: RoomPerson) => id < LOST;
/** Somebody else can come in. */
export const hasRoom = ({ people }: Pick<Room, "people">): boolean =>
  people.filter(isIn).length < PEOPLE_MAX;
export const isAway = ({ awayUntil }: RoomPerson) => awayUntil !== null;
/** Nothing of theirs is missing to begin. */
export const isReady = (one: RoomPerson) => one.copy.kind === "ready" && !isAway(one);

/** Somebody else is there with the song, and hears who sings. */
export const isAnyoneThere = ({ people, me }: Pick<Room, "people" | "me">): boolean =>
  people.some((one) => one.id !== me && isReady(one));

/** Those who sing, and then those who only listen. Whoever is not in `order` yet goes after the
 * others, as they came. */
export function lineOf(people: RoomPerson[], order: number[]): RoomPerson[] {
  const place = ({ id }: RoomPerson) => {
    const at = order.indexOf(id);
    return at < 0 ? order.length : at;
  };
  return [...people].sort((a, b) => Number(a.listens) - Number(b.listens) || place(a) - place(b));
}

/** The same with one of them in another place. */
export function moved(order: number[], id: number, to: number): number[] {
  const rest = order.filter((one) => one !== id);
  return [...rest.slice(0, to), id, ...rest.slice(to)];
}

/** Who acts for somebody: the character they chose or, if it is not here, one of ymd, which is always
 * the same one for them, at the door and inside. */
export function performerOf(
  { name, character }: { name: string; character: RoomCharacter | null },
  performers: Performer[],
): Performer {
  const place = [...name].reduce((sum, letter) => sum + letter.codePointAt(0)!, 0);
  return performers.find((one) => one.id === character?.id) ?? INCLUDED[place % INCLUDED.length];
}

/** Those who are not seen as they are: their character is not here, or it is an older one. */
export const strangersOf = (people: RoomPerson[], performers: Performer[]): RoomPerson[] =>
  people.filter(({ character }) => {
    if (!character) return false;
    const here = performers.find((one) => one.id === character.id);
    return !here || here.version < character.version;
  });

/** Everybody can begin, and there is somebody to begin with. */
export const isComplete = ({ people, song }: Room): boolean =>
  song !== null && people.length > 1 && people.every(isReady);

export function sceneOf(room: Room, line: RoomPerson[], performers: Performer[]): Scene {
  const { host, song, playing } = room;
  const lost = room.phase.kind === "lost";
  const knock = lost ? undefined : room.knocks[0];
  const waits = host && !lost && !song && hasRoom(room);
  return {
    ...QUIET,
    people: line.map((one) => ({
      id: one.id,
      who: performerOf(one, performers),
      lit: !lost && isReady(one),
      // Without a song, nobody is missing anything yet.
      bright: !lost && (!song || isReady(one)),
      away: !lost && isAway(one),
    })),
    caller: knock ? performerOf(knock, performers) : null,
    door: knock || waits ? "open" : "shut",
    curtain: !lost && (playing || isComplete(room)) ? "open" : "shut",
  };
}
