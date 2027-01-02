// The online rooms of the fake backend: one with people who call, get their copy ready, sing, lose
// the connection and leave. With `lively` they do it by themselves, as in `pnpm dev:mock`; without it
// they only do what a test says, and a song goes on with the clock. Nobody connects to anything.
import {
  EVT_ROOM_UPDATE,
  type CommandError,
  type ErrorCode,
  type KaraokePrep,
  type LyricLine,
  type Room,
  type RoomCharacter,
  type RoomCopy,
  type RoomMe,
  type RoomOut,
  type RoomPerson,
  type RoomSheet,
  type RoomSingRequest,
  type RoomSong,
  type RoomTurn,
  type SingDifficulty,
  type SingScore,
  type SingState,
  type SingVerdict,
} from "../types";
import type { MockClock, TimerId } from "./clock";
import { PAPER_NIGHT, SONG_MS, notesFor } from "./fixtures";
import { scoreOf, type MockKaraoke, type SharedEnd } from "./karaoke";
import { MockRoomServer, ROOM_SERVER, type RoomServerOptions } from "./roomServer";

export interface RoomsOptions extends RoomServerOptions {
  /** The others do things by themselves. Default false. */
  lively?: boolean;
}

export interface RoomsHost {
  clock: MockClock;
  emit: (event: string, payload: unknown) => void;
  karaoke: MockKaraoke;
  /** the catalog entry with that title, if there is one */
  entry: (title: string) => number | null;
  /** puts one there, as a download does */
  download: (title: string) => number;
}

/** Somebody else. */
export interface RoomGuest {
  name: string;
  character: RoomCharacter | null;
  /** how they sing each line, over and over */
  sings: SingVerdict[];
}

const included = (id: string): RoomCharacter => ({ id, version: 0 });
/** The first one opens the rooms that are of somebody else. Of the characters, `nube-15` and
 * `sol-12` are in the gallery and not here. */
export const ROOM_PEOPLE: RoomGuest[] = [
  {
    ...{ name: "Ana", character: included("kiri") },
    sings: ["good", "perfect", "perfect", "almost", "perfect", "good"],
  },
  {
    ...{ name: "Luis", character: included("amate") },
    sings: ["perfect", "perfect", "perfect", "perfect", "good", "perfect"],
  },
  {
    ...{ name: "Sam", character: { id: "nube-15", version: 1 } },
    sings: ["almost", "good", "missed", "perfect", "good"],
  },
  {
    ...{ name: "Noa", character: included("kiri") },
    sings: ["missed", "good", "almost", "almost"],
  },
  {
    ...{ name: "Eva", character: { id: "luna-3", version: 1 } },
    sings: ["good", "good", "perfect"],
  },
  {
    ...{ name: "Luis Alejandro", character: { id: "sol-12", version: 1 } },
    sings: ["perfect", "good", "perfect", "perfect"],
  },
  { name: "Sol", character: null, sings: ["almost", "missed", "good"] },
  { name: "Beto", character: included("amate"), sings: ["good", "almost"] },
];

/** The key of nobody's room. */
const invitation = (door: number) =>
  `https://${ROOM_SERVER}/#${"sala".repeat(5)}01.${"puerta".repeat(3)}${String(door).padStart(4, "0")}.${"clave".repeat(8)}012`;
export const INVITATION = invitation(1);
const SHAPE =
  /^https:\/\/([a-z0-9-]+\.[a-z0-9-]+\.workers\.dev)\/#[\w-]{22}\.[\w-]{22}\.[\w-]{43}$/;
/** What the host of a room of somebody else chooses: it is not in this computer. */
export const ROOM_SONG = "La Retreta - Barrilete";

const PEOPLE_MAX = 8;
/** Of this computer, in the places that wait for somebody. */
const MYSELF = -1;
/** The first number of those who the server does not have in the room, and are in its table. */
const GONE = 256;
const ROOM_MS = 4 * 3_600_000;
const PLACE_MS = 120_000;
/** What it takes to come in, to be let in, and to look at the own copy. */
const OPEN_MS = 700;
const ADMIT_MS = 200;
const LOOK_MS = 400;
/** Each step of a download, and how many it has. */
const DOWNLOAD_MS = 400;
const DOWNLOAD_STEPS = 10;
/** What is heard of somebody comes this much later than what they sing. */
const BEAT_MS = 100;
const LATE_MS = 600;
/** «3, 2, 1», with `lively`. */
const COUNT_MS = 1800;
/** What the others take, with `lively`. */
const CALL_MS = 3500;
const NEXT_CALL_MS = 2600;
const LET_IN_MS = 3200;
const GET_MS = 1200;
const BEGIN_MS = 3200;
/** How many come by themselves. */
const COME = 3;

const commandError = (code: ErrorCode, detail: string): CommandError => ({ code, detail });
const wrong = (why: string) => commandError("unknown", why);
const copy = <T>(v: T): T => structuredClone(v);
const isOver = ({ state }: RoomTurn) => state === "done" || state === "left";
const MISSING: RoomCopy = { kind: "missing" };
const READY: RoomCopy = { kind: "ready" };
const NEW_HERE = { awayUntil: null, listens: false, muted: false };

/** Midnight in London, when Cloudflare gives again what is free. */
export function nextDay(now: number): number {
  const day = 24 * 3_600_000;
  return (Math.floor(now / day) + 1) * day;
}

/** Somebody else sings their turn. */
interface Going {
  turn: number;
  who: number;
  ms: number;
  /** what is heard here of it */
  runId: string | null;
  /** their voice does not arrive */
  stuck: boolean;
}

export class MockRooms {
  readonly server: MockRoomServer;
  private room: Room | null = null;
  private lively: boolean;
  /** who is in, by number, and who is at the door, by call */
  private readonly guests = new Map<number, RoomGuest>();
  private readonly callers = new Map<number, RoomGuest>();
  private going: Going | null = null;
  /** where somebody else was who lost the connection while they sang */
  private rested: Pick<Going, "turn" | "ms"> | null = null;
  /** the turn that is being sung here */
  private mine: number | null = null;
  /** what everybody sings */
  private lines: LyricLine[] = PAPER_NIGHT;
  private getting = false;
  /** everything that waits for something in this room */
  private readonly timers = new Set<TimerId>();
  private readonly places = new Map<number, TimerId>();
  private entryFails: ErrorCode | RoomOut | null = null;
  private getFails: ErrorCode | null = null;
  private ordersFail: ErrorCode | null = null;
  private entering = 0;
  /** as whom they came in */
  private myself: RoomMe = { name: "", character: null };
  private numbers = { room: 0, call: 0, person: 0, gone: 0, turn: 0, door: 1, song: 0 };

  constructor(
    private readonly host: RoomsHost,
    { lively = false, ...server }: RoomsOptions = {},
  ) {
    this.lively = lively;
    this.server = new MockRoomServer(host, server);
  }

  // ───────────── what a test can do ─────────────

  /** Whether the others do things by themselves from now on. */
  setLively(lively: boolean): void {
    this.lively = lively;
  }

  /** Why opening a room, or coming into one, does not go well from now on. A `RoomOut` is what the
   * room says, once somebody is at its door. Null = it goes well. */
  setEntryFails(why: ErrorCode | RoomOut | null): void {
    this.entryFails = why;
  }

  /** Why the song of the room does not come from now on; `room_other_version`: it does, and it is
   * another one. */
  setGetFails(code: ErrorCode | null): void {
    this.getFails = code;
  }

  /** Why the host can do nothing in the room from now on, though ymd is still in it. */
  setOrdersFail(code: ErrorCode | null): void {
    this.ordersFail = code;
  }

  /** Somebody is at the door of a room of this computer. Returns their call. */
  knock(guest: RoomGuest = this.nextGuest()): number {
    const call = ++this.numbers.call;
    this.callers.set(call, guest);
    const { name, character } = guest;
    this.set({ knocks: [...this.on().knocks, { call, name, character }] });
    return call;
  }

  /** They got tired of waiting. */
  unknock(call: number): void {
    this.set({ knocks: this.on().knocks.filter((knock) => knock.call !== call) });
  }

  /** Somebody comes in without calling first: for a room that is full from the start. */
  enter(guest: RoomGuest = this.nextGuest(), how: RoomCopy = MISSING): number {
    const id = ++this.numbers.person;
    this.guests.set(id, guest);
    const { name, character } = guest;
    const person = { id, name, character, ...NEW_HERE, copy: how };
    this.set({ people: [...this.on().people, person] });
    this.knowsAgain(person);
    return id;
  }

  /** How the copy of somebody goes. */
  copy(id: number, how: RoomCopy): void {
    this.person(id, { copy: how });
  }

  /** They only want to listen, or no longer. */
  listens(id: number, listens: boolean): void {
    this.person(id, { listens });
    if (listens) this.leaves(id);
  }

  /** They do not want to be heard when they sing, or no longer. */
  mutes(id: number, muted: boolean): void {
    this.person(id, { muted });
  }

  /** They lose the connection. Without them back in two minutes, they are out. If they were singing,
   * they go on where they were. */
  loses(id: number): void {
    this.person(id, { awayUntil: Date.now() + PLACE_MS });
    this.places.set(
      id,
      this.later(PLACE_MS, () => this.leave(id)),
    );
    this.rests(id);
  }

  returns(id: number): void {
    this.host.clock.clearTimeout(this.places.get(id)!);
    this.person(id, { awayUntil: null });
    const now = this.current();
    // What the host had is not known in the table that they tell then.
    if (id === 0 && now?.who === 0 && now.state === "next") this.turn(now.turn, { score: null });
    this.plays();
  }

  /** They leave the room, or are no longer waited for. */
  leave(id: number): void {
    this.guests.delete(id);
    const people = this.on().people.filter((one) => one.id !== id);
    this.set({ people });
    this.leaves(id);
    if (id >= GONE) return;
    // What they did is of a number that nobody in a room has.
    const { turns } = this.on();
    if (!turns.some((turn) => turn.who === id)) return;
    const who = GONE + this.numbers.gone++;
    this.set({ turns: turns.map((turn) => (turn.who === id ? { ...turn, who } : turn)) });
  }

  /** Whoever has the turn, somewhere else, begins to sing, or goes on. */
  begin(): void {
    const turn = this.current();
    if (!turn || turn.who === this.on().me) throw new Error("nobody else has the turn");
    if (this.going?.turn === turn.turn) return;
    this.hushed();
    const start = this.lively ? -COUNT_MS : 0;
    const ms = this.rested?.turn === turn.turn ? this.rested.ms : start;
    this.going = { turn: turn.turn, who: turn.who, ms, runId: null, stuck: false };
    this.turn(turn.turn, { state: "singing" });
    // Until something of theirs comes, there is nothing to hear.
    this.hears(this.going, this.guests.get(turn.who)!, null);
    this.beat(this.going);
  }

  /** Their voice does not arrive, or it does again. */
  setStuck(stuck: boolean): void {
    if (!this.going) throw new Error("nobody else sings");
    this.going.stuck = stuck;
  }

  /** Whoever has the turn, somewhere else, gets to the end of the song at once. */
  finish(): void {
    const turn = this.current();
    const guest = turn && this.guests.get(turn.who);
    if (!turn || !guest) throw new Error("nobody else has the turn");
    this.hushed();
    this.close(turn.turn, this.scoreAt(guest, SONG_MS));
  }

  /** Whoever has the turn, somewhere else, does not want it. */
  passes(): void {
    const turn = this.current();
    if (turn) this.close(turn.turn, null);
  }

  /** What is left of the time of the room. */
  setLeft(ms: number): void {
    this.set({ endsAt: Date.now() + ms });
    this.later(ms, () => this.out("over"));
  }

  /** While somebody sings here, nothing comes from the server, or it does again. */
  setUnheard(unheard: boolean): void {
    this.set({ unheard });
  }

  /** The connection of this computer is lost: without it back in two minutes, that is all. What was
   * being sung here waits where it was. */
  lose(): void {
    this.hushed();
    this.host.karaoke.rest();
    this.set({ phase: { kind: "lost" }, knocks: [], unheard: false });
    this.rests(this.on().me);
    this.places.set(
      MYSELF,
      this.later(PLACE_MS, () => this.out("lost")),
    );
  }

  /** And it is back. */
  recover(): void {
    this.host.clock.clearTimeout(this.places.get(MYSELF)!);
    this.set({ phase: { kind: "in" } });
    this.plays();
  }

  /** The server lost the room, and everybody has to be let in again. In one of this computer, those who
   * still have to sing are waited for, and the others are gone. In one of somebody else, whoever is here
   * knows nothing of it until then. */
  forgets(): void {
    if (this.on().host) {
      for (const id of [...this.guests.keys()]) this.forgotten(id);
      this.set({ knocks: [] });
      this.callers.clear();
      // It gives the numbers again from the first one.
      this.numbers.person = 0;
      return this.calls(NEXT_CALL_MS);
    }
    this.hushed();
    this.host.karaoke.hush();
    [this.mine, this.getting] = [null, false];
    this.numbers.song++;
    this.set({ ...unknown(), phase: { kind: "waiting" } });
  }

  /** There is no more room. With `limit`, `until` is when it starts again. */
  out(why: RoomOut, until: number | null = why === "limit" ? nextDay(Date.now()) : null): void {
    const gone = { invitation: null, knocks: [], unheard: false };
    this.set({ phase: { kind: "out", why, until }, ...gone });
    this.stop();
  }

  /** The room is like this from now on: what whoever comes in later finds. */
  finds(change: Partial<Room>): void {
    this.set(change);
  }

  // Of a room of somebody else:

  /** Who opened it lets this one in. */
  letIn(): void {
    const { host, phase } = this.on();
    if (host || phase.kind !== "waiting") throw new Error("nobody is at a door");
    const [owner, , other] = ROOM_PEOPLE;
    const me = 1;
    this.guests.set(0, owner);
    this.guests.set(2, other);
    this.numbers.person = 2;
    const is = ({ name, character }: RoomMe, id: number): RoomPerson => ({
      ...{ id, name, character },
      ...{ ...NEW_HERE, copy: MISSING },
    });
    const people = [is(owner, 0), is(this.myself, me), is(other, 2)];
    this.set({ phase: { kind: "in" }, me, people, endsAt: Date.now() + ROOM_MS });
    if (this.lively) this.hostSong();
  }

  /** The host chooses a song, or none. ymd may not know how to download it. */
  hostSong(title: string | null = ROOM_SONG, gettable = true): void {
    const entry = title === null ? null : this.host.entry(title);
    this.sets(title, entry);
    this.mySong({ gettable });
  }

  hostTurns(who: number[], difficulty: SingDifficulty = "normal"): void {
    this.plan(who, difficulty);
  }

  hostStart(): void {
    this.start();
  }

  hostStop(): void {
    this.stopAll();
  }

  hostSkip(turn: number): void {
    this.close(turn, null);
  }

  snapshot() {
    return copy({ room: this.room, server: this.server.status() });
  }

  /** Whether there is a room of whoever is here (like `Rooms::is_hosting`). */
  isHosting(): boolean {
    return !!this.room?.host && this.room.phase.kind !== "out";
  }

  // ───────────── commands ─────────────

  handle(cmd: string, a: Record<string, unknown>): unknown {
    if (cmd.startsWith("room_server")) return this.server.handle(cmd, a);
    switch (cmd) {
      case "room":
        return copy(this.room);
      case "room_read":
        return this.read(String(a.invitation));
      case "room_open":
        return this.open(a.me as RoomMe);
      case "room_join":
        return this.join(String(a.invitation), a.me as RoomMe);
      case "room_leave":
        this.entering++;
        this.stop();
        this.room = null;
        return null;
      default:
        this.order(cmd, a);
        return cmd === "room_sheet"
          ? this.sheet()
          : cmd === "room_sing"
            ? this.sing(a.request as RoomSingRequest)
            : null;
    }
  }

  private order(cmd: string, a: Record<string, unknown>): void {
    const room = this.room;
    if (!room || room.phase.kind === "out") throw wrong("there is no room");
    switch (cmd) {
      case "room_admit":
      case "room_refuse":
        this.commands();
        return this.answer(Number(a.call), cmd === "room_admit");
      case "room_put_out":
        this.commands();
        return this.putOut(Number(a.id));
      case "room_renew":
        this.commands();
        return this.changeDoor();
      case "room_song":
        this.commands();
        return this.choose((a.itemId as number | null | undefined) ?? null);
      case "room_turns":
        this.commands();
        return this.plan(a.who as number[], a.difficulty as SingDifficulty);
      case "room_start":
        this.commands();
        return this.start();
      case "room_stop":
        this.commands();
        return this.stopAll();
      case "room_skip":
        this.commands();
        if (!this.unsung(Number(a.turn))) throw wrong("there is no such turn");
        return this.close(Number(a.turn), null);
      case "room_pass": {
        const turn = this.current();
        if (turn?.who !== room.me) throw wrong("it is not their turn");
        return this.close(turn.turn, null);
      }
      case "room_listen":
        return this.listens(room.me, a.listens === true);
      case "room_me":
        return this.person(room.me, a.me as RoomMe);
      case "room_mute":
        this.set({ muted: a.muted === true });
        return this.mutes(room.me, a.muted === true);
      case "room_get_song":
        return this.getSong();
      case "room_sheet":
      case "room_sing":
        return;
      default:
        throw wrong(`mock backend: unhandled command "${cmd}"`);
    }
  }

  /** Only the host gives orders, and only with a connection. */
  private commands(): void {
    const { host, phase } = this.on();
    if (!host) throw wrong("only who opened the room can do that");
    if (phase.kind !== "in") throw commandError("room_unreachable", "there is no connection");
    if (this.ordersFail) throw commandError(this.ordersFail, "nobody answered");
  }

  // ───────────── coming in and going out ─────────────

  private read(text: string): string {
    const server = SHAPE.exec(text.trim())?.[1];
    if (!server) throw commandError("room_invitation", "it is not an invitation");
    return server;
  }

  private async open(me: RoomMe): Promise<Room> {
    const server = this.server.name;
    if (!server) throw commandError("room_server_missing", "there is no server");
    await this.connects();
    this.numbers.door++;
    this.room = this.fresh(server, me, {
      ...{ phase: { kind: "in" }, host: true, invitation: invitation(this.numbers.door) },
      endsAt: Date.now() + ROOM_MS,
      people: [{ id: 0, ...me, ...NEW_HERE, copy: MISSING }],
    });
    this.later(ROOM_MS, () => this.out("over"));
    this.calls(CALL_MS);
    return copy(this.room);
  }

  private async join(text: string, me: RoomMe): Promise<Room> {
    const server = this.read(text);
    await this.connects();
    this.room = this.fresh(server, me, { phase: { kind: "waiting" } });
    const why = this.entryFails as RoomOut | null;
    if (why) this.room.phase = { kind: "out", why, until: null };
    else if (this.lively) this.later(LET_IN_MS, () => this.letIn());
    return copy(this.room);
  }

  /** There is one room at a time, and whoever leaves meanwhile does not come in. */
  private async connects(): Promise<void> {
    if (this.room && this.room.phase.kind !== "out") throw wrong("there is a room already");
    this.stop();
    this.room = null;
    const at = ++this.entering;
    await new Promise<void>((resolve) => this.host.clock.setTimeout(resolve, OPEN_MS));
    if (at !== this.entering) throw wrong("they left before coming in");
    const why = this.entryFails;
    if (!why?.startsWith("room_")) return;
    const until = new Date(nextDay(Date.now())).toISOString();
    const detail = why === "room_limit" ? until : "there is no way in";
    throw commandError(why as ErrorCode, detail);
  }

  private fresh(server: string, me: RoomMe, more: Partial<Room>): Room {
    this.myself = me;
    this.numbers.person = 0;
    return {
      ...{ roomId: `room-${++this.numbers.room}`, phase: { kind: "connecting" }, server },
      ...{ ...unknown(), host: false, muted: false },
      ...more,
    };
  }

  /** Nothing of the room goes on. */
  private stop(): void {
    for (const timer of this.timers) this.host.clock.clearTimeout(timer);
    this.timers.clear();
    this.places.clear();
    this.guests.clear();
    this.callers.clear();
    [this.going, this.mine, this.getting] = [null, null, false];
    this.host.karaoke.hush();
  }

  // ───────────── the people ─────────────

  /** Somebody who is not in yet, nor at the door. */
  private nextGuest(): RoomGuest {
    const here = [...this.guests.values(), ...this.callers.values()];
    const { name } = this.myself;
    const free = ROOM_PEOPLE.filter((one) => !here.includes(one) && one.name !== name);
    return free[0] ?? { ...ROOM_PEOPLE[0], name: `Ana ${this.numbers.call}` };
  }

  /** With `lively`, somebody calls every now and then. */
  private calls(ms: number): void {
    this.later(ms, () => {
      const { knocks, people } = this.on();
      if (this.lively && knocks.length === 0 && people.length <= COME) this.knock();
    });
  }

  private answer(call: number, comesIn: boolean): void {
    const guest = this.callers.get(call);
    this.unknock(call);
    if (!guest) return;
    if (!comesIn) {
      this.callers.delete(call);
      return this.calls(NEXT_CALL_MS);
    }
    this.later(ADMIT_MS, () => {
      this.callers.delete(call);
      if (this.on().people.filter(({ id }) => id < GONE).length >= PEOPLE_MAX) return;
      this.gets(this.enter(guest), GET_MS);
      this.calls(NEXT_CALL_MS);
    });
  }

  private putOut(id: number): void {
    const isHere = this.on().people.some((one) => one.id === id);
    if (id === 0 || !isHere) throw wrong("they are not in the room");
    this.changeDoor();
    this.leave(id);
  }

  /** The server does not have them any more. If they were singing, it is from the start. */
  private forgotten(id: number): void {
    const { playing, turns, people } = this.on();
    this.host.clock.clearTimeout(this.places.get(id)!);
    if (!playing || !turns.some((turn) => turn.who === id && !isOver(turn))) return this.leave(id);
    const now = this.current();
    if (now?.who === id) this.hushed();
    this.guests.delete(id);
    const who = GONE + this.numbers.gone++;
    const again = () => ({ turn: ++this.numbers.turn, state: "next", score: null }) as const;
    const awayUntil = Date.now() + PLACE_MS;
    this.set({
      people: people.map((one) => (one.id === id ? { ...one, id: who, awayUntil } : one)),
      turns: turns.map((turn) =>
        turn.who === id ? { ...turn, who, ...(turn === now && again()) } : turn,
      ),
    });
    this.places.set(
      who,
      this.later(PLACE_MS, () => this.leave(who)),
    );
  }

  /** Whoever is known by their name and their character has again what was theirs in the table. */
  private knowsAgain({ id, name, character }: RoomPerson): void {
    const { turns, people } = this.on();
    const isLike = (turn: RoomTurn) =>
      turn.who >= GONE && turn.name === name && turn.character?.id === character?.id;
    const theirs = turns.find((turn) => isLike(turn) && !isOver(turn)) ?? turns.find(isLike);
    if (!theirs) return;
    const { who } = theirs;
    this.host.clock.clearTimeout(this.places.get(who)!);
    this.set({
      people: people.filter((one) => one.id !== who),
      turns: turns.map((turn) => (turn.who === who ? { ...turn, who: id } : turn)),
    });
    this.plays();
  }

  /** Who was at the door has to call at the new one. */
  private changeDoor(): void {
    const { knocks } = this.on();
    this.set({ invitation: invitation(++this.numbers.door), knocks: [] });
    for (const { call } of knocks) this.callers.delete(call);
    if (knocks.length > 0) this.calls(NEXT_CALL_MS);
  }

  private person(id: number, change: Partial<RoomPerson>): void {
    const { people, turns } = this.on();
    this.set({
      people: people.map((one) => (one.id === id ? { ...one, ...change } : one)),
      turns: turns.map((turn) =>
        turn.who === id && change.name
          ? { ...turn, name: change.name, character: change.character ?? null }
          : turn,
      ),
    });
  }

  // ───────────── the song ─────────────

  private choose(itemId: number | null): void {
    const song = itemId === null ? null : this.host.karaoke.ready(itemId);
    if (itemId !== null && !song) throw commandError("song_damaged", "it is not prepared");
    if (song && !song.hasVoice) throw commandError("no_voice", "nobody sings in it");
    this.sets(song?.title ?? null, itemId);
  }

  /** Everybody looks at the copy that they have. */
  private sets(title: string | null, entry: number | null): void {
    this.hushed();
    this.host.karaoke.hush();
    [this.mine, this.getting] = [null, false];
    const number = ++this.numbers.song;
    const ready = entry === null ? null : this.host.karaoke.ready(entry);
    this.lines = ready?.lines ?? PAPER_NIGHT;
    const song: RoomSong | null = title === null ? null : { ...SONG, title };
    const checking = this.on().people.map((one) => ({
      ...one,
      copy: song ? ({ kind: "checking" } as const) : MISSING,
    }));
    this.set({ song, turns: [], playing: false, people: checking });
    if (!song) return;
    this.later(LOOK_MS, () => {
      if (number !== this.numbers.song) return;
      const { me, host } = this.on();
      this.mySong({ itemId: entry });
      this.person(me, { copy: ready ? READY : MISSING });
      for (const id of this.guests.keys()) {
        this.copy(id, id === 0 && !host ? READY : MISSING);
        if (id > 0) this.gets(id, GET_MS * id);
      }
    });
  }

  private mySong(change: Partial<RoomSong>): void {
    const { song } = this.on();
    if (song) this.set({ song: { ...song, ...change } });
  }

  /** With `lively`, somebody gets their copy of the song, little by little. */
  private gets(id: number, ms: number): void {
    const number = this.numbers.song;
    const step = (progress: number) => {
      const there = this.guests.has(id) && number === this.numbers.song && this.on().song;
      if (!there || !this.lively) return;
      if (progress > 1) {
        this.copy(id, { kind: "checking" });
        this.later(LOOK_MS, () => {
          if (this.guests.has(id) && number === this.numbers.song) this.copy(id, READY);
          this.hostGoesOn();
        });
      } else {
        this.copy(id, { kind: "preparing", progress });
        this.later(DOWNLOAD_MS, () => step(Math.round(100 * progress + 5) / 100));
      }
    };
    this.later(ms, () => step(0));
  }

  private getSong(): void {
    const { song, people, me } = this.on();
    if (!song) throw wrong("the song is not here yet");
    if (this.getting) throw wrong("it is already on its way");
    const { kind } = people.find((one) => one.id === me)!.copy;
    if (kind === "other") throw commandError("room_other_version", "it is another recording");
    if (kind !== "missing") throw wrong("there is a copy already");
    this.getting = true;
    const number = this.numbers.song;
    /** what goes on only if it is still the song of the room */
    const still = (does: () => void) => () => {
      if (number === this.numbers.song && this.room) does();
    };
    this.mySong({ error: null });
    const advance = (progress: number | null) =>
      this.person(me, { copy: { kind: "preparing", progress } });
    const prepare = (itemId: number) => {
      this.mySong({ itemId });
      advance(null);
      this.host.karaoke.prepareForRoom(itemId, (run) => still(() => this.prepared(run, advance))());
    };
    advance(null);
    if (song.itemId !== null) return prepare(song.itemId);
    const step = (n: number) => {
      if (n > DOWNLOAD_STEPS) {
        if (this.getFails && this.getFails !== "room_other_version") return this.missed();
        return prepare(this.host.download(song.title));
      }
      advance(n / DOWNLOAD_STEPS);
      this.later(
        DOWNLOAD_MS,
        still(() => step(n + 1)),
      );
    };
    this.later(
      DOWNLOAD_MS,
      still(() => step(1)),
    );
  }

  private missed(): void {
    this.getting = false;
    const code = this.getFails!;
    this.mySong({ error: { code, detail: "it could not be got" } });
    const kind = code === "room_other_version" ? "other" : "missing";
    this.person(this.on().me, { copy: { kind } });
  }

  private prepared(run: KaraokePrep, advance: (progress: number | null) => void): void {
    const { me } = this.on();
    switch (run.stage) {
      case "done":
        if (this.getFails === "room_other_version") return this.missed();
        this.getting = false;
        this.person(me, { copy: { kind: "checking" } });
        this.later(LOOK_MS, () => {
          this.person(me, { copy: READY });
          this.hostGoesOn();
        });
        return;
      case "canceled":
      case "error":
        this.getting = false;
        this.mySong({ error: run.error });
        return this.person(me, { copy: MISSING });
      default:
        advance(run.progress);
    }
  }

  private sheet(): RoomSheet {
    if (!this.on().song) throw wrong("the song is not here yet");
    return copy({ ms: SONG_MS, marks: "words", lines: this.lines, notes: notesFor(this.lines) });
  }

  // ───────────── the turns ─────────────

  /** The one that is sung, or is going to be. */
  private current(): RoomTurn | undefined {
    const { playing, turns } = this.on();
    return playing ? turns.find((turn) => !isOver(turn)) : undefined;
  }

  private unsung = (turn: number) =>
    this.on().playing && this.on().turns.some((one) => one.turn === turn && !isOver(one));

  private planned(who: number[]): RoomTurn[] {
    const { people } = this.on();
    return who.flatMap((id) => {
      const person = people.find((one) => one.id === id && !one.listens);
      if (!person) return [];
      const turn = ++this.numbers.turn;
      const { name, character } = person;
      return [{ turn, who: id, name, character, state: "next", score: null } as const];
    });
  }

  private plan(who: number[], difficulty: SingDifficulty): void {
    const { playing, song, people } = this.on();
    if (playing) throw wrong("they are singing");
    if (!song) throw wrong("there is no song to sing");
    if (who.some((id) => !people.some((one) => one.id === id))) {
      throw wrong("they are not in the room");
    }
    this.set({ difficulty, turns: this.planned(who) });
  }

  private start(): void {
    const { playing, turns } = this.on();
    if (playing) throw wrong("they are singing");
    const again = this.planned(turns.map((turn) => turn.who));
    if (again.length === 0) throw wrong("there is nobody to sing");
    this.set({ turns: again, playing: true });
    this.plays();
  }

  private stopAll(): void {
    const { playing, turns } = this.on();
    if (!playing) return;
    const left = turns.map((turn) =>
      isOver(turn) ? turn : { ...turn, state: "left" as const, score: null },
    );
    this.table(left);
  }

  private turn(number: number, change: Partial<RoomTurn>): void {
    const { turns } = this.on();
    this.table(turns.map((turn) => (turn.turn === number ? { ...turn, ...change } : turn)));
  }

  /** A turn is over: with its points, or because somebody left it. */
  private close(turn: number, score: SingScore | null): void {
    this.turn(turn, { state: score ? "done" : "left", score });
  }

  /** The table is another one: what is no longer sung stops, and the next one can begin. */
  private table(turns: RoomTurn[]): void {
    const before = this.current()?.turn;
    const sings = (id: number) => turns.some((turn) => turn.who === id && !isOver(turn));
    // Those who the server lost are only there for what they have to sing.
    const people = this.on().people.filter(({ id }) => id < GONE || sings(id));
    this.set({ turns, people, playing: turns.some((turn) => !isOver(turn)) });
    const stateOf = (number: number | undefined) =>
      turns.find((turn) => turn.turn === number)?.state ?? "left";
    // What is left to hear of somebody who is done goes on.
    if (this.going && stateOf(this.going.turn) === "left") this.hushed();
    if (this.mine !== null && stateOf(this.mine) === "left") {
      this.mine = null;
      this.host.karaoke.hush();
    }
    if (this.current()?.turn !== before) this.plays();
  }

  /** Somebody only listens, or is no longer here. */
  private leaves(id: number): void {
    const { playing, turns } = this.on();
    const theirs = (turn: RoomTurn) => turn.who === id && !isOver(turn);
    if (!turns.some(theirs)) return;
    if (!playing) return this.set({ turns: turns.filter((turn) => !theirs(turn)) });
    const left = { state: "left", score: null } as const;
    this.table(turns.map((turn) => (theirs(turn) ? { ...turn, ...left } : turn)));
  }

  /** Whoever was singing lost the connection: it is still their turn, and they go on where they were. */
  private rests(id: number): void {
    const now = this.current();
    if (now?.who !== id || now.state !== "singing") return;
    const { going } = this;
    if (going) this.rested = { turn: now.turn, ms: going.ms };
    // Whoever comes in meanwhile did not hear them.
    const score = going && this.scoreAt(this.guests.get(id)!, going.ms);
    this.hushed();
    this.turn(now.turn, { state: "next", score });
  }

  /** What was sung here failed: they have to do it again, with another number. */
  private renew(): void {
    const now = this.current();
    if (now?.who !== this.on().me || now.state !== "singing") return;
    const again = { turn: ++this.numbers.turn, state: "next", score: null } as const;
    this.table(this.on().turns.map((turn) => (turn === now ? { ...turn, ...again } : turn)));
  }

  /** With `lively`, whoever has the turn somewhere else begins in a while. */
  private plays(): void {
    const turn = this.current();
    if (!turn || turn.who === this.on().me || !this.lively) return;
    this.later(BEGIN_MS, () => {
      const now = this.current();
      const there = this.on().people.some((one) => one.id === turn.who && one.awayUntil === null);
      if (now?.turn === turn.turn && now.state === "next" && there) this.begin();
    });
  }

  /** With `lively`, the host of the room begins when everybody is ready. */
  private hostGoesOn(): void {
    const { host, people, playing, turns } = this.on();
    if (host || playing || turns.length > 0) return;
    if (!this.lively || people.some((one) => one.copy.kind !== "ready")) return;
    this.later(NEXT_CALL_MS, () => {
      if (this.on().playing) return;
      this.plan(
        this.on().people.map((one) => one.id),
        "normal",
      );
      this.start();
    });
  }

  private scoreAt({ sings }: RoomGuest, ms: number): SingScore {
    const { points, hits, best } = scoreOf(this.lines, sings, ms);
    return { points, hits, best, last: null, record: false };
  }

  /** A tenth of a second of somebody who sings somewhere else. */
  private beat(going: Going): void {
    this.later(BEAT_MS, () => {
      if (this.going !== going) return;
      const guest = this.guests.get(going.who)!;
      if (going.stuck) {
        this.hears(going, guest, null);
        return this.beat(going);
      }
      going.ms += BEAT_MS;
      const heard = going.ms - LATE_MS;
      if (heard > SONG_MS) {
        this.going = null;
        if (going.runId) this.host.karaoke.heardAll(going.runId);
        return;
      }
      if (heard > 0) this.hears(going, guest, heard);
      if (going.ms === SONG_MS) this.close(going.turn, this.scoreAt(guest, SONG_MS));
      else if (going.ms < SONG_MS && !going.runId) this.sees(going, guest);
      this.beat(going);
    });
  }

  /** Whoever has the same song hears them. */
  private hears(going: Going, { sings }: RoomGuest, ms: number | null): void {
    const { people, me, song } = this.on();
    const ready = people.find((one) => one.id === me)?.copy.kind === "ready";
    if (!ready || song?.itemId == null) return;
    const { karaoke } = this.host;
    if (going.runId && karaoke.heardAt(going.runId, ms) !== "aside") return;
    going.runId = karaoke.hear(song.itemId, sings);
    if (going.runId) karaoke.heardAt(going.runId, ms);
  }

  /** And whoever has not sees at least the points, each time that a line is over. */
  private sees(going: Going, guest: RoomGuest): void {
    const { over } = scoreOf(this.lines, guest.sings, going.ms);
    const before = scoreOf(this.lines, guest.sings, going.ms - BEAT_MS).over;
    if (over > before) this.turn(going.turn, { score: this.scoreAt(guest, going.ms) });
  }

  /** What somebody else sang is no longer heard. */
  private hushed(): void {
    if (!this.going) return;
    this.going = null;
    this.host.karaoke.hush();
  }

  private async sing(request: RoomSingRequest): Promise<SingState> {
    const { me, people, song, difficulty, phase } = this.on();
    if (phase.kind !== "in") throw wrong("there is no connection with the room");
    const turn = this.current();
    const mine = people.find((one) => one.id === me)!;
    if (turn?.who !== me || mine.copy.kind !== "ready") throw wrong("it is not their turn");
    const { microphone, delay, clean } = request;
    this.going = null;
    const { turn: number } = turn;
    const state = await this.host.karaoke.openShared(
      song!.itemId!,
      { name: mine.name, difficulty, microphone, delay, clean },
      (how) => this.sang(number, how),
      this.mine === number,
    );
    this.mine = number;
    this.turn(number, { state: "singing" });
    return state;
  }

  /** How a turn that was sung here ended. */
  private sang(turn: number, how: SharedEnd): void {
    if (this.mine !== turn || !this.room) return;
    this.mine = null;
    if (how === "cut") this.renew();
    else this.close(turn, how === "left" ? null : { ...how, last: null, record: false });
  }

  // ───────────── plumbing ─────────────

  private on(): Room {
    if (!this.room) throw new Error("there is no room");
    return this.room;
  }

  private later(ms: number, does: () => void): TimerId {
    const timer = this.host.clock.setTimeout(() => {
      this.timers.delete(timer);
      does();
    }, ms);
    this.timers.add(timer);
    return timer;
  }

  private set(change: Partial<Room>): void {
    this.room = { ...this.on(), ...change };
    this.host.emit(EVT_ROOM_UPDATE, copy(this.room));
  }
}

/** What is known of a room at its door. */
const unknown = () =>
  ({
    ...{ me: 0, endsAt: 0, invitation: null, people: [], knocks: [] },
    ...{ song: null, difficulty: "normal", turns: [], playing: false, unheard: false },
  }) satisfies Partial<Room>;

const SONG: RoomSong = {
  itemId: null,
  title: "",
  ms: SONG_MS,
  site: "Youtube",
  gettable: true,
  error: null,
};
