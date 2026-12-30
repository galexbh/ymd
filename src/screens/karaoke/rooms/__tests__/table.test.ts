import { describe, expect, it } from "vitest";
import type { Room, RoomPerson, RoomTurn, SingScore } from "../../../../ipc/types";
import {
  beforeIn,
  isPlanned,
  missingIn,
  nextIn,
  nowIn,
  rankingOf,
  readyIn,
  seatsAt,
  seatsAtEnd,
  seatsBetween,
  tableOf,
} from "../table";

const score = (points: number): SingScore => ({
  ...{ points, hits: 50, best: 0 },
  ...{ last: null, record: false },
});
const turn = (who: number, state: RoomTurn["state"], points?: number): RoomTurn => ({
  ...{ turn: 10 + who, who, name: `P${who}`, character: null, state },
  score: points === undefined ? null : score(points),
});
const person = (id: number, more: Partial<RoomPerson> = {}): RoomPerson => ({
  ...{ id, name: `P${id}`, character: null, awayUntil: null },
  ...{ listens: false, muted: false, copy: { kind: "ready" } },
  ...more,
});
const SONG = {
  ...{ itemId: 1, title: "Noche de papel", ms: 62_000 },
  ...{ site: "Youtube", gettable: true, error: null },
};
const room = (more: Partial<Room>): Room => ({
  ...{ roomId: "r", phase: { kind: "in" }, server: "s", me: 0, host: true, endsAt: 0 },
  ...{ invitation: "i", people: [person(0), person(1)], knocks: [], song: SONG },
  ...{ difficulty: "normal", turns: [], playing: false, muted: false, unheard: false },
  ...more,
});

describe("whose turn it is", () => {
  const turns = [turn(0, "done", 5), turn(1, "left"), turn(2, "singing"), turn(3, "next")];

  it("is of the first one who is not over", () => {
    expect(nowIn(turns)).toBe(2);
    expect(nextIn(turns, 2)?.who).toBe(3);
    expect(nextIn(turns, 3)).toBeUndefined();
    expect(nowIn(turns.slice(0, 2))).toBe(-1);
  });

  it("comes after the last one who sang, and not after who passed", () => {
    expect(beforeIn(turns, 2)).toBe(0);
    expect(beforeIn(turns, 0)).toBe(-1);
  });

  it("is ranked by the points, without who did not sing", () => {
    const over = [turn(0, "done", 5), turn(1, "left"), turn(2, "done", 9)];
    expect(rankingOf(over).map((one) => one.seat)).toEqual([2, 0]);
  });
});

describe("what is on the stage", () => {
  const over = [turn(0, "done", 5), turn(1, "done", 9)];
  const playing = tableOf(null, room({ playing: true, turns: [turn(0, "singing")] }));

  it("is nothing until they sing", () => {
    expect(tableOf(null, room({ turns: over }))).toBeNull();
    expect(playing).toMatchObject({ playing: true });
  });

  it("stays with the points when nobody is left, also with a new plan", () => {
    const ended = tableOf(playing, room({ turns: over }));
    expect(ended).toMatchObject({ playing: false, turns: over });
    const again = room({ turns: [turn(1, "next"), turn(0, "next")], difficulty: "hard" });
    expect(tableOf(ended, again)).toMatchObject({ turns: over, difficulty: "normal" });
  });

  it("goes away with the song, with the connection, and if nobody sang", () => {
    const ended = tableOf(playing, room({ turns: over }));
    const other = { ...SONG, title: "Cometa roja" };
    expect(tableOf(ended, room({ turns: over, song: other }))).toBeNull();
    expect(tableOf(ended, room({ turns: over, song: null }))).toBeNull();
    expect(tableOf(ended, room({ turns: [] }))).toBeNull();
    expect(tableOf(ended, room({ turns: over, phase: { kind: "lost" } }))).toBeNull();
    expect(tableOf(playing, room({ turns: [turn(0, "left")] }))).toBeNull();
  });

  it("still knows who left before the end", () => {
    const three = [person(0), person(1), person(2)];
    const before = tableOf(null, room({ playing: true, turns: over, people: three }));
    const after = tableOf(before, room({ turns: over }));
    expect(after?.people.map((one) => one.id)).toEqual([0, 1, 2]);
  });
});

describe("the plan", () => {
  it("is known when it has the same people, in the same order, and as hard", () => {
    const plan = room({ turns: [turn(1, "next"), turn(0, "next")] });
    expect(isPlanned(plan, [1, 0], "normal")).toBe(true);
    expect(isPlanned(plan, [0, 1], "normal")).toBe(false);
    expect(isPlanned(plan, [1], "normal")).toBe(false);
    expect(isPlanned(plan, [1, 0], "easy")).toBe(false);
    // What was already sung has to be planned again.
    expect(isPlanned(room({ turns: [turn(1, "done", 3)] }), [1], "normal")).toBe(false);
  });

  it("waits for who is not ready, and can go on with the others who sing", () => {
    const people = [person(0), person(1, { listens: true }), person(2, { awayUntil: 1 })];
    expect(missingIn(people).map((one) => one.id)).toEqual([2]);
    expect(readyIn(people).map((one) => one.id)).toEqual([0]);
  });
});

describe("the seats of the stage", () => {
  it("are enough for four, who do not move", () => {
    for (let at = 0; at < 4; at++) expect(seatsAt(4, at)).toEqual([0, 1, 2, 3]);
    expect(seatsAt(2, 1)).toEqual([0, 1]);
  });

  it.each([5, 6, 7, 8])(
    "of %i people have who sings and who comes next, and nobody changes seat",
    (count) => {
      let before = seatsAt(count, 0);
      for (let at = 0; at < count; at++) {
        const seats = seatsAt(count, at);
        for (let next = at; next < Math.min(count, at + 4); next++) expect(seats).toContain(next);
        expect(new Set(seats).size).toBe(4);
        for (const one of seats)
          if (before.includes(one)) expect(seats.indexOf(one)).toBe(before.indexOf(one));
        before = seats;
      }
    },
  );

  it("keep whoever just sang until the next one begins", () => {
    expect(seatsBetween(6, -1, 0)).toEqual([0, 1, 2, 3]);
    expect(seatsBetween(6, 0, 1)).toContain(0);
    expect(seatsAt(6, 1)).not.toContain(0);
    // Whoever has the turn is there too, however many passed in between.
    expect(seatsBetween(8, 0, 6)).toContain(6);
  });

  it("are of the best ones at the end", () => {
    const turns = [1, 9, 3, 8, 2, 7].map((points, i) => turn(i, "done", points));
    expect(seatsAtEnd(6, rankingOf(turns))).toEqual([1, 3, 5, 2]);
    const few = turns.map((one, i) => (i < 2 ? one : turn(i, "left")));
    expect(seatsAtEnd(6, rankingOf(few))).toEqual([1, 0, 2, 3]);
  });
});
