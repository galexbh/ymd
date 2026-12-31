import { describe, expect, it } from "vitest";
import type { Room, RoomCharacter, RoomKnock, RoomPerson } from "../../../../ipc/types";
import { INCLUDED, type Performer } from "../../../../store/characters";
import {
  hasRoom,
  isComplete,
  isReady,
  lineOf,
  moved,
  performerOf,
  sceneOf,
  strangersOf,
} from "../people";

const person = (id: number, more: Partial<RoomPerson> = {}): RoomPerson => ({
  ...{ id, name: `P${id}`, character: { id: "kiri", version: 0 } },
  ...{ awayUntil: null, listens: false, muted: false, copy: { kind: "ready" } },
  ...more,
});
const SONG = {
  ...{ itemId: 1, title: "Noche de papel", ms: 62_000 },
  ...{ site: "Youtube", gettable: true, error: null },
};
const room = (people: RoomPerson[], more: Partial<Room> = {}): Room => ({
  ...{ roomId: "r", phase: { kind: "in" }, server: "s", me: 0, host: true, endsAt: 0 },
  ...{ invitation: "i", people, knocks: [], song: SONG, difficulty: "normal" },
  ...{ turns: [], playing: false, muted: false, unheard: false },
  ...more,
});
const ids = (people: RoomPerson[]) => people.map((one) => one.id);

describe("the line", () => {
  it("has them in the order of their turns, then who just came, and at the end who listens", () => {
    const people = [person(0), person(1, { listens: true }), person(2), person(3)];
    expect(ids(lineOf(people, []))).toEqual([0, 2, 3, 1]);
    expect(ids(lineOf(people, [2, 0]))).toEqual([2, 0, 3, 1]);
    expect(ids(lineOf(people, [1, 3, 0, 2]))).toEqual([3, 0, 2, 1]);
  });

  it("moves one of them, and the others keep their order", () => {
    expect(moved([1, 2, 3, 4], 1, 2)).toEqual([2, 3, 1, 4]);
    expect(moved([1, 2, 3, 4], 4, 0)).toEqual([4, 1, 2, 3]);
    expect(moved([1, 2], 2, 1)).toEqual([1, 2]);
  });
});

describe("their characters", () => {
  const mine: Performer = { ...INCLUDED[0], id: "nube-15", version: 2 };
  const nube = (version: number) => ({ id: "nube-15", version });

  it("give way to one of ymd where they are not, always the same one", () => {
    const is = (name: string, character: RoomCharacter | null) => ({ name, character });
    const unknown = { id: "sol-12", version: 1 };
    expect(performerOf(is("Sam", nube(1)), [mine])).toBe(mine);
    expect(performerOf(is("Sam", unknown), [mine])).toBe(performerOf(is("Sam", null), []));
    expect(performerOf(is("Sam", null), [])).not.toBe(performerOf(is("San", null), []));
  });

  it("are missing when they are not here, or are older here", () => {
    const people = [person(0, { character: null }), ...[1, 2, 3].map((v) => person(v))];
    people[1].character = nube(2);
    people[2].character = nube(3);
    people[3].character = { id: "sol-12", version: 1 };
    expect(ids(strangersOf(people, [mine]))).toEqual([2, 3]);
  });
});

it("has room for others until eight are in it, without those who the server lost", () => {
  const [seven, lost] = [0, 256].map((from) =>
    Array.from({ length: 7 }, (_, i) => person(from + i)),
  );
  const [there, full] = [room([...seven, ...lost]), room([...seven, person(7), ...lost])];
  expect([there, full].map(hasRoom)).toEqual([true, false]);
  const door = (one: Room) => sceneOf({ ...one, song: null }, one.people, []).door;
  expect([there, full].map(door)).toEqual(["open", "shut"]);
});

describe("what is seen of it", () => {
  const knock: RoomKnock = { call: 9, name: "Eva", character: null };
  const gone = person(2, { awayUntil: 1 });
  const late = person(3, { copy: { kind: "missing" } });

  it("has whoever is ready in the light, who misses the song in the shade, and a shape of who is away", () => {
    const { people } = sceneOf(room([person(1), gone, late]), [person(1), gone, late], INCLUDED);
    const how = people.map(({ lit, bright, away }) => ({ lit, bright, away }));
    expect(how).toEqual([
      { lit: true, bright: true, away: false },
      { lit: false, bright: false, away: true },
      { lit: false, bright: false, away: false },
    ]);
    // Nobody misses a song that was not chosen yet.
    const { people: early } = sceneOf(room([late], { song: null }), [late], INCLUDED);
    expect(early[0]).toMatchObject({ lit: false, bright: true });
  });

  it("opens the curtain when everybody can begin, and the door when somebody calls", () => {
    const seen = (one: Room) => {
      const { door, curtain, caller } = sceneOf(one, one.people, INCLUDED);
      return [door, curtain, caller !== null];
    };
    const two = [person(0), person(1)];
    expect(seen(room(two))).toEqual(["shut", "open", false]);
    expect(seen(room([person(0)]))).toEqual(["shut", "shut", false]);
    expect(seen(room([person(0), late]))).toEqual(["shut", "shut", false]);
    expect(seen(room([person(0), late], { playing: true }))).toEqual(["shut", "open", false]);
    expect(seen(room(two, { knocks: [knock] }))).toEqual(["open", "open", true]);
    // While there is no song, the door waits for more people; a guest does not open it.
    expect(seen(room(two, { song: null }))).toEqual(["open", "shut", false]);
    expect(seen(room(two, { song: null, host: false }))).toEqual(["shut", "shut", false]);
    const eight = Array.from({ length: 8 }, (_, id) => person(id));
    expect(seen(room(eight, { song: null }))).toEqual(["shut", "shut", false]);
    // Without a connection, nobody knows.
    const lost = room(two, { phase: { kind: "lost" }, knocks: [knock] });
    expect(seen(lost)).toEqual(["shut", "shut", false]);
    expect(sceneOf(lost, two, INCLUDED).people.every((one) => !one.lit && !one.bright)).toBe(true);
  });

  it("is complete with two who are ready, and nobody missing", () => {
    expect(isReady(gone)).toBe(false);
    expect(isComplete(room([person(0), person(1)]))).toBe(true);
    expect(isComplete(room([person(0), person(1), gone]))).toBe(false);
    expect(isComplete(room([person(0), person(1)], { song: null }))).toBe(false);
  });
});
