import { emit } from "@tauri-apps/api/event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../../ipc/commands";
import { installMockBackend, type MockBackend, type MockBackendOptions } from "../../ipc/mock";
import { INVITATION } from "../../ipc/mock/rooms";
import { EVT_ROOM_UPDATE, type Room, type SingState } from "../../ipc/types";
import { resetNav, useNav } from "../nav";
import { connectRooms, isOpen, onRoomChange, placeOf, resetRoomsStore, useRooms } from "../rooms";
import { forgetRested, resetRoomStageStore, useRoomStage } from "../roomStage";

const ANA = { name: "Ana", character: null };
const st = () => useRooms.getState();
let off: (() => void) | null = null;

async function start(rooms: MockBackendOptions["rooms"] = { server: "ready", signsIn: true }) {
  const be = installMockBackend({ clock: "manual", karaoke: "songs", rooms });
  off = await connectRooms();
  return { be, tick: (ms: number) => be.manualClock.advanceAsync(ms) };
}
const called = (be: MockBackend, cmd: string) => be.calls.filter((call) => call.cmd === cmd);

beforeEach(() => {
  resetRoomsStore();
  resetRoomStageStore();
  resetNav();
});
afterEach(() => {
  vi.restoreAllMocks();
  off?.();
  off = null;
});

describe("the room", () => {
  it("nothing connects, nor asks for the server, until somebody wants to", async () => {
    const { be, tick } = await start();
    await tick(600_000);
    expect(be.calls.map((call) => call.cmd).filter((cmd) => cmd.startsWith("room"))).toEqual([
      "room",
    ]);
    expect(st()).toMatchObject({ room: null, server: null, entering: null });
  });

  it("is the one there was, when the window is opened again", async () => {
    const { tick } = await start();
    const opened = st().open(ANA);
    await tick(1000);
    await opened;
    const { roomId } = st().room!;
    off?.();
    resetRoomsStore();
    expect(isOpen(st().room)).toBe(false);
    off = await connectRooms();
    expect(st().room?.roomId).toBe(roomId);
    expect(isOpen(st().room)).toBe(true);
  });

  it("is opened, and follows what ymd says of it", async () => {
    const { be, tick } = await start();
    const seen: [string, string | undefined][] = [];
    onRoomChange((room, prev) => seen.push([room.phase.kind, prev?.phase.kind]));
    const opened = st().open(ANA);
    expect(st().entering).toBe("open");
    await tick(1000);
    await opened;
    expect(st()).toMatchObject({ entering: null, room: { host: true, phase: { kind: "in" } } });
    be.rooms.knock();
    expect(st().room!.knocks).toHaveLength(1);
    be.rooms.out("limit");
    expect(isOpen(st().room)).toBe(false);
    expect(seen).toEqual([
      ["in", undefined],
      ["in", "in"],
      ["out", "in"],
    ]);
  });

  it("an update that comes before the answer is the newer one", async () => {
    const { be, tick } = await start();
    const answer = api.roomOpen(ANA);
    await tick(1000);
    const older = await answer;
    vi.spyOn(api, "roomOpen").mockImplementationOnce(async () => {
      be.rooms.knock();
      return older;
    });
    await st().open(ANA);
    expect(st().room!.knocks).toHaveLength(1);
  });

  it("says why there is no way in, and can call again with the same invitation", async () => {
    const { be, tick } = await start();
    be.rooms.setEntryFails("room_not_found");
    const refused = st()
      .join(INVITATION, ANA)
      .catch((e: unknown) => e);
    await tick(1000);
    expect(await refused).toMatchObject({ code: "room_not_found" });
    expect(st()).toMatchObject({ room: null, entering: null });
    expect(st()).toMatchObject({ entryError: { code: "room_not_found" }, invited: true });
    be.rooms.setEntryFails(null);
    const again = st().callAgain(ANA);
    expect(st().entryError).toBeNull();
    await tick(1000);
    await again;
    expect(st().room!.phase.kind).toBe("waiting");
    expect(called(be, "room_join").map((call) => call.args?.invitation)).toEqual([
      INVITATION,
      INVITATION,
    ]);
    // It is a secret: no part of the store shows it.
    expect(JSON.stringify(st())).not.toContain(INVITATION.split("#")[1]);
  });

  it("whoever leaves is out at once, also while they were coming in", async () => {
    const { be, tick } = await start();
    const joined = st().join(INVITATION, ANA);
    await st().leave();
    await tick(1000);
    await joined;
    expect(st()).toMatchObject({ room: null, entering: null });
    // There is no invitation left to call again with.
    expect(st().invited).toBe(false);
    await st().callAgain(ANA);
    expect(called(be, "room_join")).toHaveLength(1);

    const opened = st().open(ANA);
    await tick(1000);
    await opened;
    const late: Room = structuredClone(st().room!);
    await st().leave();
    await emit(EVT_ROOM_UPDATE, late);
    expect(st().room).toBeNull();
    expect(called(be, "room_leave")).toHaveLength(2);
  });
});

describe("the server of the rooms", () => {
  it("is read once, and then it follows what ymd says", async () => {
    const { be, tick } = await start({ signsIn: true });
    await st().loadServer();
    await st().loadServer();
    expect(called(be, "room_server")).toHaveLength(1);
    expect(st().server?.state.kind).toBe("none");
    await st().makeServer();
    expect(st()).toMatchObject({ errand: "make", reached: "browser" });
    await tick(10_000);
    // What was done is still known once the permission is given back.
    expect(st()).toMatchObject({ server: { state: { kind: "ready" } }, reached: "starting" });
    await st().removeServer();
    expect(st()).toMatchObject({ errand: "remove", reached: "browser" });
    await tick(10_000);
    expect(st()).toMatchObject({ server: { state: { kind: "none" } }, reached: "account" });
  });

  it("knows which step failed while the permission is given back", async () => {
    const { be, tick } = await start({ signsIn: true });
    be.rooms.server.setFails("upload", "cloudflare_failed");
    be.rooms.server.hold("giving_back");
    await st().makeServer();
    await tick(10_000);
    expect(st()).toMatchObject({
      server: { state: { kind: "making", step: "giving_back" } },
      reached: "upload",
    });
  });

  it("passes on the account and the way of giving the permission", async () => {
    const { be } = await start({ signsIn: true });
    await st().makeServer("a2", true);
    expect(called(be, "room_server_make")[0].args).toEqual({ account: "a2", byHand: true });
    expect(st().server).toMatchObject({ byHand: true, state: { step: "token" } });
    expect(st().byHand).toBe(true);
  });

  it("bringing it up to date goes on being that when it is tried again", async () => {
    const { be, tick } = await start({ server: "outdated", signsIn: true });
    await st().updateServer();
    expect(called(be, "room_server_make")[0].args).toEqual({ account: null, byHand: false });
    useRooms.setState({ entryError: { code: "room_server_missing", detail: "" } });
    await st().makeServer("a1");
    // Why a room did not open before is of no use with another server.
    expect(st()).toMatchObject({ errand: "update", entryError: null });
    await tick(10_000);
    expect(st().server!.state).toMatchObject({ kind: "ready", outdated: false });
    st().settle();
    await st().makeServer();
    expect(st().errand).toBe("make");
  });

  it("canceling is another errand, and it keeps where it got to", async () => {
    const { be, tick } = await start({ signsIn: true });
    await st().makeServer();
    await tick(3000);
    const { reached } = st();
    be.rooms.server.hold("giving_back");
    await st().cancelServer();
    expect(called(be, "room_server_cancel")).toHaveLength(1);
    expect(reached).not.toBe("browser");
    expect(st()).toMatchObject({ errand: "cancel", reached });
  });

  it("says that ymd did not take what was asked, until it is settled", async () => {
    await start();
    const busy = { code: "unknown", detail: "busy" };
    vi.spyOn(api, "roomServerRemove").mockRejectedValueOnce(busy);
    await st().removeServer();
    expect(st()).toMatchObject({ errand: "remove", serverError: { detail: "busy" } });
    useRooms.setState({ entryError: { code: "room_limit", detail: "" } });
    st().settle();
    expect(st()).toMatchObject({ errand: null, serverError: null, entryError: null });
  });

  it("says that it could not be read", async () => {
    await start();
    const locked = { code: "unknown", detail: "the keychain is locked" };
    vi.spyOn(api, "roomServer").mockRejectedValueOnce(locked);
    await st().loadServer();
    expect(st()).toMatchObject({ server: null, serverError: { detail: "the keychain is locked" } });
    await st().loadServer();
    expect(st()).toMatchObject({ serverError: null, server: { state: { kind: "ready" } } });
  });
});

describe("where somebody is with the room", () => {
  it("at the door until they are let in, and inside also after it is over", async () => {
    const { be, tick } = await start();
    expect(placeOf(null)).toBeNull();
    const joined = st().join(INVITATION, ANA);
    await tick(1000);
    await joined;
    expect(placeOf(st().room)).toBe("door");
    const waiting = st().room!;
    expect(placeOf({ ...waiting, phase: { kind: "out", why: "refused", until: null } })).toBe(
      "door",
    );
    be.rooms.letIn();
    expect(placeOf(st().room)).toBe("inside");
    expect(placeOf({ ...st().room!, phase: { kind: "lost" } })).toBe("inside");
    // The server lost the room, and everybody has to call again.
    be.rooms.forgets();
    expect(st().room).toMatchObject({ me: 0, people: [], phase: { kind: "waiting" } });
    expect(placeOf(st().room)).toBe("door");
    const again = st().room!;
    expect(placeOf({ ...again, phase: { kind: "connecting" } })).toBe("door");
    expect(placeOf({ ...again, phase: { kind: "lost" } })).toBe("door");
    expect(placeOf({ ...again, phase: { kind: "out", why: "refused", until: null } })).toBe("door");
    be.rooms.letIn();
    be.rooms.out("put_out");
    expect(placeOf(st().room)).toBe("inside");
  });
});

describe("what was heard last in a room", () => {
  it("is known also of who opened the room, for whoever was there when they began", async () => {
    const { be, tick } = await start();
    const opened = st().join(INVITATION, ANA);
    await tick(1000);
    await opened;
    const sung = () => useRoomStage.getState().current!.sung;
    const { rooms } = be;
    rooms.letIn();
    rooms.hostSong();
    await tick(500);
    rooms.hostTurns([0, 2]);
    rooms.hostStart();
    expect(sung()).toBe(false);
    rooms.begin();
    await tick(5000);
    expect(sung()).toBe(false);
    rooms.loses(0);
    expect(sung()).toBe(true);
    rooms.returns(0);
    // What they had is not in the table of who sings here.
    expect(st().room!.turns[0]).toMatchObject({ state: "next", score: null });
    expect(sung()).toBe(true);
    rooms.begin();
    expect(sung()).toBe(true);
    // The one after them did not begin yet.
    rooms.finish();
    expect(sung()).toBe(false);
  });

  it("is not known of what happened while nobody here saw it", async () => {
    const { be, tick } = await start();
    const opened = st().join(INVITATION, ANA);
    await tick(1000);
    await opened;
    const sung = () => useRoomStage.getState().current!.sung;
    const { rooms } = be;
    /** nothing comes for a while */
    const blink = () => {
      rooms.lose();
      rooms.recover();
      return sung();
    };
    rooms.letIn();
    rooms.hostSong();
    await tick(500);
    rooms.hostTurns([2, 0]);
    rooms.hostStart();
    // Of the others ymd says what they had.
    expect(blink()).toBe(false);
    rooms.begin();
    expect(sung()).toBe(false);
    // They went on meanwhile.
    expect(blink()).toBe(true);
    rooms.finish();
    expect(sung()).toBe(false);
    expect(blink()).toBeNull();
    rooms.begin();
    expect(sung()).toBeNull();
    expect(blink()).toBe(true);
  });

  it("is forgotten with another song only if it was sung here", () => {
    const keep = (remote: boolean) => {
      const state = { runId: "sing-1", ms: 5000, remote } as SingState;
      useRoomStage.setState({ rested: { roomId: "room-1", turn: 1, state } });
      forgetRested();
      return useRoomStage.getState().rested !== null;
    };
    expect(keep(false)).toBe(false);
    // Whoever sang it goes on in their own computer.
    expect(keep(true)).toBe(true);
    resetRoomStageStore();
  });
});

describe("the way to the room", () => {
  it("is in Karaoke, and leaving the section goes back to the songs", () => {
    useNav.getState().openOnline("room");
    expect(useNav.getState()).toMatchObject({ route: "karaoke", karaoke: { kind: "room" } });
    useNav.getState().navigate("catalog");
    expect(useNav.getState().karaoke).toEqual({ kind: "songs" });
  });
});
