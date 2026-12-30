import { emit } from "@tauri-apps/api/event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../../ipc/commands";
import { installMockBackend, type MockBackend, type MockBackendOptions } from "../../ipc/mock";
import { INVITATION } from "../../ipc/mock/rooms";
import { EVT_ROOM_UPDATE, type Room } from "../../ipc/types";
import { resetNav, useNav } from "../nav";
import { connectRooms, isOpen, onRoomChange, resetRoomsStore, useRooms } from "../rooms";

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
    be.rooms.setEntryFails(null);
    const again = st().callAgain(ANA);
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

describe("the way to the room", () => {
  it("is in Karaoke, and leaving the section goes back to the songs", () => {
    useNav.getState().openOnline("room");
    expect(useNav.getState()).toMatchObject({ route: "karaoke", karaoke: { kind: "room" } });
    useNav.getState().navigate("catalog");
    expect(useNav.getState().karaoke).toEqual({ kind: "songs" });
  });
});
