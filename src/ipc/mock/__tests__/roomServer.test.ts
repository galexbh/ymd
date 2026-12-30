import { describe, expect, it } from "vitest";
import { api } from "../../commands";
import { events } from "../../events";
import type { RoomServer } from "../../types";
import { installMockBackend, type MockBackendOptions } from "..";
import { MOCK_PERMISSION, ROOM_ACCOUNTS, ROOM_SERVER } from "../roomServer";

/** The server, and where it went, in order. */
async function watch(rooms: MockBackendOptions["rooms"] = {}) {
  const be = installMockBackend({ clock: "manual", rooms });
  const went: string[] = [];
  let last: RoomServer = await api.roomServer();
  await events.onRoomServer((server) => {
    last = server;
    const { state } = server;
    const at = "step" in state ? `${state.kind} ${state.step}` : state.kind;
    if (went[went.length - 1] !== at) went.push(at);
  });
  const tick = (ms: number) => be.manualClock.advanceAsync(ms);
  return { be, went, tick, now: () => last, cloud: be.rooms.server };
}
const MADE = ["account", "address", "upload", "starting", "giving_back"].map((s) => `making ${s}`);

describe("mock backend: the server of the rooms", () => {
  it("goes in the account of the person step by step, and says where", async () => {
    const { went, tick, now } = await watch({ signsIn: true });
    expect(now()).toMatchObject({ state: { kind: "none" }, signsIn: true, page: null });
    await api.roomServerMake();
    expect(now()).toMatchObject({
      state: { step: "browser" },
      byHand: false,
      page: expect.stringContaining("https://dash.cloudflare.com/"),
    });
    await tick(4500);
    expect(now()).toMatchObject({ account: ROOM_ACCOUNTS[0], address: ROOM_SERVER });
    await tick(3000);
    expect(went).toEqual(["making browser", ...MADE, "ready"]);
    expect(now()).toMatchObject({
      state: { name: ROOM_SERVER, outdated: false },
      ...{ account: null, address: null, leftover: false },
    });
  });

  it("with several accounts, it waits for one of them", async () => {
    const { tick, now, cloud } = await watch({ signsIn: true });
    cloud.setAccounts(ROOM_ACCOUNTS);
    await api.roomServerMake();
    await tick(60_000);
    expect(now()).toMatchObject({ state: { step: "choice" }, accounts: ROOM_ACCOUNTS });
    await expect(api.roomServerMake("another")).rejects.toMatchObject({ code: "unknown" });
    await api.roomServerMake("a2");
    expect(now()).toMatchObject({ state: { step: "address" }, account: ROOM_ACCOUNTS[1] });
    expect(now().accounts).toEqual([]);
    // Asked for from the start, there is nothing to choose.
    await tick(5000);
    await api.roomServerMake("a3");
    await tick(3000);
    expect(now().account).toEqual(ROOM_ACCOUNTS[2]);
  });

  it("without a button, the person copies a permission, and has to delete it", async () => {
    const { went, tick, now } = await watch();
    await api.roomServerMake();
    // Nobody copies anything until the page is open.
    await tick(60_000);
    expect(went).toEqual(["making token"]);
    await api.openLink(now().page!);
    await tick(10_000);
    expect(went).toEqual(["making token", ...MADE, "ready"]);
    expect(now()).toMatchObject({ byHand: true, leftover: true });
    expect(now().page).toMatch(/\/api-tokens$/);
    await api.roomServerForgetPermission();
    expect(now()).toMatchObject({ leftover: false, page: null });
  });

  it("the permission can be pasted, if it is one and somebody waits for it", async () => {
    const { tick, now } = await watch({ signsIn: true });
    const paste = api.roomServerPaste;
    await expect(paste(MOCK_PERMISSION)).rejects.toMatchObject({ code: "unknown" });
    await api.roomServerMake(null, true);
    await expect(paste("hello")).rejects.toMatchObject({ code: "cloudflare_permission" });
    await paste(` ${MOCK_PERMISSION}\n`);
    await tick(10_000);
    expect(now().state.kind).toBe("ready");
  });

  it("gives the permission back before it says what failed", async () => {
    const { went, tick, now, cloud } = await watch({ signsIn: true });
    cloud.setFails("upload", "cloudflare_failed");
    await api.roomServerMake();
    await tick(10_000);
    expect(went.slice(-3)).toEqual(["making upload", "making giving_back", "failed upload"]);
    expect(now()).toMatchObject({
      state: { error: { code: "cloudflare_failed" } },
      ...{ account: ROOM_ACCOUNTS[0], address: ROOM_SERVER },
    });
    await api.roomServerCancel();
    expect(now()).toMatchObject({ state: { kind: "none" }, account: null });
    // Without one, there is nothing to give back.
    cloud.setFails("browser", "cloudflare_denied");
    await api.roomServerMake();
    await tick(3000);
    expect(went.slice(-2)).toEqual(["making browser", "failed browser"]);
  });

  it("can be canceled, and keeps the server there was", async () => {
    const { went, tick, now } = await watch({ signsIn: true, server: "outdated" });
    expect(now().state).toMatchObject({ kind: "ready", outdated: true });
    await api.roomServerMake();
    await api.roomServerCancel();
    expect(now().state.kind).toBe("ready");
    await api.roomServerMake();
    await tick(3000);
    await api.roomServerCancel();
    expect(went[went.length - 1]).toBe("making giving_back");
    await tick(1000);
    expect(now()).toMatchObject({ state: { outdated: true }, account: null });
  });

  it("is brought up to date, and taken away", async () => {
    const { went, tick, now, cloud } = await watch({ signsIn: true, server: "outdated" });
    // It goes where it was, without asking.
    cloud.setAccounts(ROOM_ACCOUNTS);
    await api.roomServerMake();
    await tick(10_000);
    expect(now().state).toMatchObject({ kind: "ready", outdated: false });
    went.length = 0;
    cloud.setKeepsPermission(true);
    await api.roomServerRemove();
    await tick(10_000);
    expect(went).toEqual(["making browser", "making account", "making giving_back", "none"]);
    expect(now()).toMatchObject({ byHand: false, leftover: true });
    await expect(api.roomServerRemove()).rejects.toMatchObject({ code: "room_server_missing" });
  });

  it("stays in a step for as long as a test wants", async () => {
    const { tick, now, cloud } = await watch({ signsIn: true });
    cloud.hold("upload");
    await api.roomServerMake();
    await tick(60_000);
    expect(now().state).toEqual({ kind: "making", step: "upload" });
    cloud.hold(null);
    await tick(5000);
    expect(now().state.kind).toBe("ready");
  });
});
