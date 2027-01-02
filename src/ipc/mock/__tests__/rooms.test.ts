import { describe, expect, it } from "vitest";
import { api } from "../../commands";
import { events } from "../../events";
import type { Room, RoomOut, SingState, SingVoice } from "../../types";
import { installMockBackend } from "..";
import { SONG_MS } from "../fixtures";
import { INVITATION, ROOM_PEOPLE, ROOM_SONG, nextDay } from "../rooms";
import { ROOM_SERVER } from "../roomServer";

const ANA = { name: "Ana", character: { id: "kiri", version: 0 } };
const LUIS = { name: "Luis", character: null };
const HOW = { music: 0.8, voice: 0.2, microphone: null, delay: 0, clean: true };

async function start({ lively = false } = {}) {
  const be = installMockBackend({
    ...{ clock: "manual", karaoke: "songs" },
    rooms: { server: "ready", lively },
  });
  let last: Room | null = null;
  const heard: SingState[] = [];
  const voices: SingVoice[] = [];
  await events.onRoomUpdate((room) => (last = room));
  await events.onKaraokeSing((state) => heard.push(state));
  await events.onKaraokeVoice((voice) => voices.push(voice));
  const tick = (ms = 0) => be.manualClock.advanceAsync(ms);
  /** something that takes time */
  const after = async <T>(asked: Promise<T>, ms = 1000) => {
    await tick(ms);
    return asked;
  };
  const song = (title: string) =>
    be.snapshot().karaoke.songs.find((one) => one.title.includes(title))!.itemId;
  return { be, tick, after, song, heard, voices, now: () => last!, rooms: be.rooms };
}
type Started = Awaited<ReturnType<typeof start>>;

/** A room of this computer, with somebody more in it. */
async function host(options = {}) {
  const app = await start(options);
  await app.after(api.roomOpen(ANA));
  const luis = app.rooms.enter(ROOM_PEOPLE[1]);
  return { ...app, luis };
}
async function choose({ tick, song }: Started, title = "Noche de papel") {
  await api.roomSong(song(title));
  await tick(500);
}
const peopleOf = (room: Room) => room.people.map((one) => one.name);
const statesOf = (room: Room) => room.turns.map((turn) => `${turn.name} ${turn.state}`);

describe("mock backend: a room of this computer", () => {
  it("needs a server, and there is one room at a time", async () => {
    const { be, after } = await start();
    expect(await api.room()).toBeNull();
    const room = await after(api.roomOpen(ANA));
    expect(room).toMatchObject({
      ...{ phase: { kind: "in" }, host: true, me: 0, server: ROOM_SERVER, song: null },
      people: [{ id: 0, name: "Ana" }],
    });
    expect(await api.roomRead(room.invitation!)).toBe(ROOM_SERVER);
    await expect(api.roomOpen(ANA)).rejects.toMatchObject({ code: "unknown" });
    await api.roomLeave();
    expect(await api.room()).toBeNull();
    be.rooms.setEntryFails("room_limit");
    const refused = after(api.roomOpen(ANA)).catch((e: unknown) => e);
    expect(await refused).toMatchObject({ code: "room_limit", detail: /T00:00:00.000Z$/ });
  });

  it("lets in who calls, or not, and puts out who is in with another invitation", async () => {
    const { rooms, tick, now, luis } = await host();
    const { invitation } = now();
    const [sam, noa, eva] = [rooms.knock(), rooms.knock(), rooms.knock()];
    expect(now().knocks.map((knock) => knock.name)).toEqual(["Sam", "Noa", "Eva"]);
    await api.roomAdmit(sam);
    await api.roomRefuse(noa);
    rooms.unknock(eva);
    await tick(500);
    expect(now().knocks).toEqual([]);
    expect(peopleOf(now())).toEqual(["Ana", "Luis", "Sam"]);
    await api.roomPutOut(luis);
    expect(peopleOf(now())).toEqual(["Ana", "Sam"]);
    expect(now().invitation).not.toBe(invitation);
    await expect(api.roomPutOut(luis)).rejects.toMatchObject({ code: "unknown" });
  });

  it("changes the invitation without putting anybody out, except who was at the door", async () => {
    const { rooms, tick, now } = await host();
    const { invitation } = now();
    const [sam] = [rooms.knock(), rooms.knock()];
    await api.roomAdmit(sam);
    await api.renewRoom();
    expect(now().invitation).not.toBe(invitation);
    expect(await api.roomRead(now().invitation!)).toBe(ROOM_SERVER);
    expect(now().knocks).toEqual([]);
    await tick(500);
    expect(peopleOf(now())).toEqual(["Ana", "Luis", "Sam"]);
    rooms.knock();
    expect(now().knocks.map((knock) => knock.name)).toEqual(["Noa"]);
  });

  it("everybody looks at the copy that they have of the song", async () => {
    const app = await host();
    const { rooms, tick, now, luis, song } = app;
    await api.roomSong(song("Noche de papel"));
    expect(now().people.map((one) => one.copy.kind)).toEqual(["checking", "checking"]);
    await tick(500);
    expect(now().song).toMatchObject({ title: "Taller Kirie - Noche de papel", ms: SONG_MS });
    expect(now().song!.itemId).toBe(song("Noche de papel"));
    expect(now().people.map((one) => one.copy.kind)).toEqual(["ready", "missing"]);
    rooms.copy(luis, { kind: "preparing", progress: 0.4 });
    expect(now().people[1].copy).toEqual({ kind: "preparing", progress: 0.4 });
    // One that nobody sings has no points, so it is not for a room.
    const voiceless = api.roomSong(song("Ventana al sur"));
    await expect(voiceless).rejects.toMatchObject({ code: "no_voice" });
    await expect(api.roomSong(-1)).rejects.toMatchObject({ code: "song_damaged" });
    await api.roomSong(null);
    expect(now().song).toBeNull();
  });

  it("they sing by turns: whoever sings here, and whoever is heard", async () => {
    const app = await host();
    const { be, rooms, tick, after, now, luis, heard, voices } = app;
    await choose(app);
    await expect(api.roomStart()).rejects.toMatchObject({ code: "unknown" });
    await api.roomTurns([luis, 0], "hard");
    expect(statesOf(now())).toEqual(["Luis next", "Ana next"]);
    expect(now()).toMatchObject({ playing: false, difficulty: "hard" });
    await api.roomStart();
    await expect(api.roomTurns([0], "easy")).rejects.toMatchObject({ code: "unknown" });
    await expect(api.roomSing(HOW)).rejects.toMatchObject({ code: "unknown" });
    // Luis takes as long as they want.
    await tick(60_000);
    expect(statesOf(now())).toEqual(["Luis next", "Ana next"]);
    rooms.begin();
    await tick(12_000);
    expect(statesOf(now())).toEqual(["Luis singing", "Ana next"]);
    const last = heard[heard.length - 1];
    expect(last).toMatchObject({ remote: true, phase: "playing", microphone: false });
    expect(last.score!.points).toBeGreaterThan(0);
    expect(voices.some((voice) => voice.runId === last.runId && voice.heard)).toBe(true);
    // Whoever hears them can't pause them.
    expect(await api.karaokeOrder(last.runId, { do: "pause" })).toBe(false);
    expect(await api.karaokeOrder(last.runId, { do: "volume", music: 1, voice: 0 })).toBe(true);
    // The table knows that they are done before the last thing they sang is heard.
    await tick(SONG_MS - 12_000);
    expect(statesOf(now())).toEqual(["Luis done", "Ana next"]);
    expect(heard[heard.length - 1].phase).toBe("playing");
    await tick(1000);
    expect(heard[heard.length - 1]).toMatchObject({ runId: last.runId, phase: "ended" });

    const mine = await after(api.roomSing(HOW));
    expect(mine).toMatchObject({ remote: false, phase: "loading" });
    expect(statesOf(now())).toEqual(["Luis done", "Ana singing"]);
    expect(await api.karaokeOrder(mine.runId, { do: "seek", ms: 5000 })).toBe(false);
    await api.karaokeOrder(mine.runId, { do: "play", microphone: true });
    for (let i = 0; i < SONG_MS / 1000; i++) {
      await tick(1000);
      await api.karaokeOrder(mine.runId, { do: "alive" });
    }
    expect(statesOf(now())).toEqual(["Luis done", "Ana done"]);
    expect(now().playing).toBe(false);
    const [theirs, ours] = now().turns.map((turn) => turn.score!.points);
    expect(theirs).toBeGreaterThan(ours);
    // A song of a room leaves no mark.
    const song = be.snapshot().karaoke.songs.find((one) => one.itemId === mine.itemId)!;
    expect(song.best.some((mark) => mark.difficulty === "hard")).toBe(false);
    // Again, with the same people.
    await api.roomStart();
    expect(statesOf(now())).toEqual(["Luis next", "Ana next"]);
  });

  it("a turn can be passed, skipped, or left half way", async () => {
    const app = await host();
    const { rooms, tick, after, now, luis, heard } = app;
    await choose(app);
    await api.roomTurns([0, luis, 0, luis], "normal");
    await api.roomStart();
    const [first, second, third] = now().turns;
    await expect(api.roomSkip(99)).rejects.toMatchObject({ code: "unknown" });
    const { runId } = await after(api.roomSing(HOW));
    await api.karaokeOrder(runId, { do: "stop" });
    expect(now().turns[0]).toMatchObject({ turn: first.turn, state: "left", score: null });
    rooms.begin();
    await tick(3000);
    await expect(api.roomPass()).rejects.toMatchObject({ code: "unknown" });
    await api.roomSkip(second.turn);
    expect(heard[heard.length - 1]).toMatchObject({ remote: true, phase: "ended" });
    await after(api.roomSing(HOW));
    await api.roomPass();
    expect(heard[heard.length - 1]).toMatchObject({ remote: false, phase: "ended" });
    expect(now().turns.find((turn) => turn.turn === third.turn)?.state).toBe("left");
    rooms.passes();
    expect(now()).toMatchObject({ playing: false });
    expect(statesOf(now()).every((state) => state.endsWith("left"))).toBe(true);
  });

  it("the host ends it, and what was sung stays", async () => {
    const app = await host();
    const { rooms, now, luis } = app;
    await choose(app);
    await api.roomTurns([luis, 0], "normal");
    await api.roomStart();
    rooms.finish();
    await api.roomStop();
    expect(statesOf(now())).toEqual(["Luis done", "Ana left"]);
    expect(now().turns[0].score!.points).toBeGreaterThan(9000);
  });

  it("a long pause closes the song, and the turn goes on where it was", async () => {
    const app = await host();
    const { tick, after, now, luis, heard } = app;
    await choose(app);
    await api.roomTurns([0, luis], "normal");
    await api.roomStart();
    const [{ turn }] = now().turns;
    const { runId } = await after(api.roomSing(HOW));
    await api.karaokeOrder(runId, { do: "play", microphone: true });
    for (let n = 0; n < 6; n++) {
      await tick(1500);
      await api.karaokeOrder(runId, { do: "alive" });
    }
    await api.karaokeOrder(runId, { do: "pause" });
    await tick(31_000);
    const closed = heard[heard.length - 1];
    expect(closed).toMatchObject({ runId, phase: "ended", why: "silence", microphone: false });
    expect(closed.score!.points).toBeGreaterThan(0);
    expect(now().turns[0]).toMatchObject({ turn, state: "singing" });
    // It is heard as when it began, whatever is asked for now.
    const again = await after(api.roomSing({ ...HOW, clean: false }));
    expect(app.be.snapshot().karaoke.clean).toBe(true);
    expect(again.runId).not.toBe(runId);
    expect(again).toMatchObject({ ms: closed.ms, score: { points: closed.score!.points } });
    expect(now().turns[0]).toMatchObject({ turn, state: "singing" });
    // Once it is over, nothing of it is left.
    await api.karaokeOrder(again.runId, { do: "pause" });
    await tick(31_000);
    await api.roomSkip(turn);
    expect(statesOf(now())).toEqual(["Ana left", "Luis next"]);
    await api.roomStop();
    await api.roomTurns([0], "normal");
    await api.roomStart();
    expect(await after(api.roomSing({ ...HOW, clean: false }))).toMatchObject({ ms: 0 });
    expect(app.be.snapshot().karaoke.clean).toBe(false);
  });

  it("what fails while somebody sings here is sung again", async () => {
    const app = await host();
    const { be, after, now, luis } = app;
    await choose(app);
    await api.roomTurns([0, luis], "normal");
    await api.roomStart();
    const [{ turn }] = now().turns;
    await after(api.roomSing(HOW));
    be.karaoke.interrupt("error");
    expect(statesOf(now())).toEqual(["Ana next", "Luis next"]);
    expect(now().turns[0].turn).not.toBe(turn);
  });

  it("whoever loses the connection goes on if they come back, and leaves if not", async () => {
    const app = await host();
    const { rooms, tick, now, luis, heard } = app;
    await choose(app);
    await api.roomTurns([luis, 0], "normal");
    await api.roomStart();
    const [{ turn }] = now().turns;
    rooms.begin();
    await tick(5000);
    const { ms } = heard[heard.length - 1];
    rooms.loses(luis);
    expect(now().people[1].awayUntil).toBeGreaterThan(Date.now());
    expect(statesOf(now())).toEqual(["Luis next", "Ana next"]);
    // What they had is for whoever did not hear them.
    expect(now().turns[0].score!.points).toBeGreaterThan(0);
    expect(heard[heard.length - 1].phase).toBe("ended");
    rooms.returns(luis);
    await tick(180_000);
    expect(now().people[1].awayUntil).toBeNull();
    // It is the same turn, and it goes on where it was.
    expect(now().turns[0]).toMatchObject({ turn, state: "next" });
    rooms.begin();
    await tick(1000);
    expect(heard[heard.length - 1]).toMatchObject({ remote: true, phase: "playing" });
    expect(heard[heard.length - 1].ms).toBeGreaterThanOrEqual(ms);
    expect(now().turns[0]).toMatchObject({ turn, state: "singing" });
    rooms.loses(luis);
    await tick(121_000);
    expect(peopleOf(now())).toEqual(["Ana"]);
    expect(statesOf(now())).toEqual(["Luis left", "Ana next"]);
  });

  it("waits for whoever has to sing when the server loses the room", async () => {
    const app = await host();
    const { rooms, tick, now, luis } = app;
    const sam = rooms.enter(ROOM_PEOPLE[2]);
    const eva = rooms.enter(ROOM_PEOPLE[4]);
    await choose(app);
    await api.roomTurns([eva, luis, sam], "normal");
    await api.roomStart();
    rooms.finish();
    rooms.begin();
    await tick(5000);
    const { turn } = now().turns[1];
    rooms.forgets();
    const awayOf = () => now().people.map((one) => [one.id, one.awayUntil !== null]);
    // Who sang already is not waited for, and who was singing does it from the start.
    expect(awayOf()).toEqual([
      [0, false],
      [256, true],
      [257, true],
    ]);
    expect(now().playing).toBe(true);
    expect(now().turns.map((one) => one.who)).toEqual([258, 256, 257]);
    expect(now().turns[1]).toMatchObject({ state: "next", score: null });
    expect(now().turns[1].turn).not.toBe(turn);
    // They are who they were by their name, and not by their number.
    rooms.enter(ROOM_PEOPLE[2]);
    rooms.enter(ROOM_PEOPLE[4]);
    expect(now().turns.map((one) => one.who)).toEqual([2, 256, 1]);
    await tick(121_000);
    expect(statesOf(now())).toEqual(["Eva done", "Luis left", "Sam next"]);
    expect(peopleOf(now())).toEqual(["Ana", "Sam", "Eva"]);
    // Nobody has to wait for them.
    rooms.forgets();
    await api.roomSkip(now().turns[2].turn);
    expect(now()).toMatchObject({ playing: false, people: [{ id: 0 }] });
    expect(now().turns[0].score!.points).toBeGreaterThan(0);
  });

  it("without a connection, what is sung here waits where it was", async () => {
    const app = await host();
    const { rooms, tick, after, now, luis, heard } = app;
    await choose(app);
    await api.roomTurns([0, luis], "normal");
    await api.roomStart();
    const [{ turn }] = now().turns;
    const { runId } = await after(api.roomSing(HOW));
    await api.karaokeOrder(runId, { do: "play", microphone: true });
    for (let n = 0; n < 6; n++) {
      await tick(1500);
      await api.karaokeOrder(runId, { do: "alive" });
    }
    // First they are told, and the song goes on.
    rooms.setUnheard(true);
    expect(now()).toMatchObject({ unheard: true, phase: { kind: "in" } });
    expect(heard[heard.length - 1].phase).toBe("playing");
    rooms.lose();
    expect(now()).toMatchObject({ unheard: false, phase: { kind: "lost" } });
    const closed = heard[heard.length - 1];
    expect(closed).toMatchObject({ runId, phase: "ended", why: "silence", microphone: false });
    expect(closed.score!.points).toBeGreaterThan(0);
    await expect(api.roomSing(HOW)).rejects.toMatchObject({ code: "unknown" });
    rooms.recover();
    expect(now().turns[0]).toMatchObject({ turn, state: "next", score: null });
    // To try the microphone right before does not lose the place.
    await after(api.karaokeCheck({ kind: "level", microphone: null, clean: true }));
    const again = await after(api.roomSing(HOW));
    expect(again).toMatchObject({ ms: closed.ms, score: { points: closed.score!.points } });
    expect(now().turns[0]).toMatchObject({ turn, state: "singing" });
  });

  it("whoever only listens has no turn", async () => {
    const app = await host();
    const { rooms, now, luis } = app;
    await choose(app);
    await api.roomTurns([luis, 0], "normal");
    rooms.listens(luis, true);
    expect(statesOf(now())).toEqual(["Ana next"]);
    await api.roomListen(true);
    expect(now().people[0].listens).toBe(true);
    await api.roomTurns([luis, 0], "normal");
    expect(now().turns).toEqual([]);
  });

  it("what is opened here goes before what is heard, which comes back", async () => {
    const app = await host();
    const { rooms, tick, after, luis, heard, song } = app;
    await choose(app);
    await api.roomTurns([luis], "normal");
    await api.roomStart();
    rooms.begin();
    await tick(3000);
    const before = heard[heard.length - 1].runId;
    const own = { itemId: song("Cometa roja"), music: 1, voice: 1, turn: null, after: null };
    const mine = await after(api.karaokeSing(own));
    expect(heard.filter((one) => one.runId === before).pop()!.phase).toBe("ended");
    await api.karaokeOrder(mine.runId, { do: "stop" });
    await tick(500);
    const again = heard[heard.length - 1];
    expect(again).toMatchObject({ remote: true, phase: "playing" });
    expect(again.runId).not.toBe(before);
    // Their voice stops arriving, and then it does again.
    rooms.setStuck(true);
    await tick(500);
    expect(heard[heard.length - 1]).toMatchObject({ phase: "paused", why: "waiting" });
    rooms.setStuck(false);
    await tick(500);
    expect(heard[heard.length - 1].phase).toBe("playing");
    // Whoever closes it does not hear them again in that turn.
    await api.karaokeOrder(again.runId, { do: "stop" });
    const until = heard.length;
    await tick(5000);
    expect(heard).toHaveLength(until);
  });

  it("a voice that did not begin is not a lost one", async () => {
    const app = await host();
    const { rooms, tick, luis, heard } = app;
    await choose(app);
    await api.roomTurns([luis], "normal");
    await api.roomStart();
    rooms.begin();
    rooms.setStuck(true);
    await tick(3000);
    const { length } = heard;
    expect(length).toBeGreaterThan(0);
    expect(heard.map(({ phase, why }) => [phase, why])).toEqual(heard.map(() => ["loading", null]));
    rooms.setStuck(false);
    await tick(1500);
    expect(heard[length]).toMatchObject({ phase: "playing", why: null });
  });

  it("the name, the character and whether they are heard can change", async () => {
    const { now } = await host();
    await api.roomMe({ name: "Ani", character: null });
    await api.roomMute(true);
    expect(now().people[0]).toMatchObject({ name: "Ani", character: null, muted: true });
    expect(now().muted).toBe(true);
  });

  it("who left is still who they were in the table, and who is not heard is known", async () => {
    const app = await host();
    const { rooms, now, luis } = app;
    const { character } = ROOM_PEOPLE[1];
    await choose(app);
    await api.roomTurns([luis, 0], "normal");
    await api.roomStart();
    rooms.mutes(luis, true);
    expect(now().people[1].muted).toBe(true);
    rooms.finish();
    rooms.leave(luis);
    expect(now().turns.map((turn) => turn.character)).toEqual([character, ANA.character]);
    // Their number can be of somebody else later.
    expect(now().turns.map((turn) => turn.who)).toEqual([256, 0]);
  });
});

describe("mock backend: a room of somebody else", () => {
  it("waits at the door until somebody answers", async () => {
    const { rooms, after, now } = await start();
    await expect(api.roomRead("https://example.org/#x")).rejects.toMatchObject({
      code: "room_invitation",
    });
    const room = await after(api.roomJoin(INVITATION, LUIS));
    expect(room).toMatchObject({ phase: { kind: "waiting" }, host: false, invitation: null });
    rooms.letIn();
    expect(now()).toMatchObject({ phase: { kind: "in" }, me: 1 });
    expect(peopleOf(now())).toEqual(["Ana", "Luis", "Sam"]);
    await expect(api.roomStart()).rejects.toMatchObject({ code: "unknown" });
  });

  it("says why there is no way in", async () => {
    const { rooms, after } = await start();
    rooms.setEntryFails("room_not_found");
    const failed = after(api.roomJoin(INVITATION, LUIS)).catch((e: unknown) => e);
    expect(await failed).toMatchObject({ code: "room_not_found" });
    rooms.setEntryFails("full");
    const { phase } = await after(api.roomJoin(INVITATION, LUIS));
    expect(phase).toEqual({ kind: "out", why: "full", until: null });
    // Whoever leaves meanwhile does not come in.
    rooms.setEntryFails(null);
    const left = api.roomJoin(INVITATION, LUIS).catch((e: unknown) => e);
    await api.roomLeave();
    expect(await after(left)).toMatchObject({ code: "unknown" });
  });

  it("gets the song, which is prepared with what the host has", async () => {
    const { be, rooms, tick, after, now } = await start();
    await after(api.roomJoin(INVITATION, LUIS));
    rooms.letIn();
    rooms.hostSong();
    await tick(500);
    const mine = () => now().people[1].copy;
    expect(now().song).toMatchObject({ title: ROOM_SONG, itemId: null, gettable: true });
    expect(mine()).toEqual({ kind: "missing" });
    rooms.setGetFails("network");
    await api.roomGetSong();
    await expect(api.roomGetSong()).rejects.toMatchObject({ code: "unknown" });
    await tick(2000);
    expect(mine()).toMatchObject({ kind: "preparing", progress: expect.any(Number) });
    await tick(5000);
    expect(mine()).toEqual({ kind: "missing" });
    expect(now().song!.error).toMatchObject({ code: "network" });
    rooms.setGetFails(null);
    await api.roomGetSong();
    expect(now().song!.error).toBeNull();
    await tick(5000);
    // From here on it is in the catalog, and it is prepared as any other.
    const { itemId } = now().song!;
    expect(be.snapshot().karaoke.preps).toMatchObject([{ itemId, title: ROOM_SONG }]);
    await tick(10_000);
    expect(mine()).toEqual({ kind: "ready" });
    const song = be.snapshot().karaoke.songs.find((one) => one.itemId === itemId);
    expect(song).toMatchObject({ source: "room" });
    expect((await api.roomSheet()).lines.length).toBeGreaterThan(0);
  });

  it("a copy of another version is of no use", async () => {
    const { rooms, tick, after, now } = await start();
    await after(api.roomJoin(INVITATION, LUIS));
    rooms.letIn();
    // It is in the catalog, and was never prepared.
    rooms.hostSong("Martes de Lluvia - Paraguas");
    await tick(500);
    expect(now().song!.itemId).not.toBeNull();
    rooms.setGetFails("room_other_version");
    await api.roomGetSong();
    await tick(10_000);
    expect(now().people[1].copy).toEqual({ kind: "other" });
    await expect(api.roomGetSong()).rejects.toMatchObject({ code: "room_other_version" });
  });

  it("whoever cannot hear who sings sees their points", async () => {
    const { rooms, tick, after, now, heard } = await start();
    await after(api.roomJoin(INVITATION, LUIS));
    rooms.letIn();
    rooms.hostSong();
    await tick(500);
    rooms.hostTurns([0, 2]);
    rooms.hostStart();
    rooms.begin();
    await tick(20_000);
    expect(heard).toEqual([]);
    expect(now().turns[0].score!.points).toBeGreaterThan(0);
    rooms.hostSkip(now().turns[0].turn);
    rooms.hostStop();
    expect(statesOf(now())).toEqual(["Ana left", "Sam left"]);
  });

  it.each<RoomOut>(["refused", "put_out", "over", "full", "rude", "replaced", "lost", "limit"])(
    "it can end: %s",
    async (why) => {
      const { rooms, after, now } = await start();
      await after(api.roomJoin(INVITATION, LUIS));
      rooms.out(why);
      const until = why === "limit" ? nextDay(Date.now()) : null;
      expect(now().phase).toEqual({ kind: "out", why, until });
      await expect(api.roomMute(true)).rejects.toMatchObject({ code: "unknown" });
      // Another one can be opened without leaving it.
      expect((await after(api.roomOpen(ANA))).phase.kind).toBe("in");
    },
  );

  it("the own connection comes back, or the room is lost", async () => {
    const { rooms, tick, after, now } = await start();
    await after(api.roomJoin(INVITATION, LUIS));
    rooms.letIn();
    rooms.lose();
    expect(now().phase.kind).toBe("lost");
    rooms.recover();
    await tick(121_000);
    expect(now().phase.kind).toBe("in");
    rooms.lose();
    await tick(121_000);
    expect(now().phase).toMatchObject({ kind: "out", why: "lost" });
  });
});

describe("mock backend: with others that do things by themselves", () => {
  it("they call, get the song, and sing when it is their turn", async () => {
    const app = await start({ lively: true });
    const { tick, after, now } = app;
    await after(api.roomOpen(ANA));
    for (const name of ["Luis", "Sam", "Noa"]) {
      await tick(4000);
      expect(now().knocks[0].name).toBe(name);
      await api.roomAdmit(now().knocks[0].call);
      await tick(300);
    }
    await tick(20_000);
    expect(now().knocks).toEqual([]);
    await choose(app);
    await tick(20_000);
    expect(now().people.map((one) => one.copy.kind)).toEqual(Array(4).fill("ready"));
    await api.roomTurns([1, 0], "normal");
    await api.roomStart();
    await tick(4000);
    expect(statesOf(now())).toEqual(["Luis singing", "Ana next"]);
  });

  it("the host lets this one in, chooses a song and begins once everybody has it", async () => {
    const { tick, after, now, rooms } = await start({ lively: true });
    await after(api.roomJoin(INVITATION, LUIS));
    await tick(4000);
    expect(now().phase.kind).toBe("in");
    await tick(500);
    await api.roomGetSong();
    await tick(40_000);
    expect(now().playing).toBe(true);
    expect(statesOf(now())).toEqual(["Ana singing", "Luis next", "Sam next"]);
    rooms.setLively(false);
    rooms.setLeft(1000);
    await tick(1000);
    expect(now().phase).toMatchObject({ why: "over" });
  });
});
