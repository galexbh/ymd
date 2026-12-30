// The notice of who is at the door, in the running app.
import { act, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { INVITATION, ROOM_PEOPLE } from "../../ipc/mock/rooms";
import { useNav } from "../../store/nav";
import { useRooms } from "../../store/rooms";
import { useToasts } from "../../ui";
import type * as UpdateNotice from "../updateNotice";
import { calls, renderApp } from "./harness";

const notifySystem = vi.hoisted(() => vi.fn(async (_title: string, _body: string) => {}));
vi.mock("../updateNotice", async (orig) => ({
  ...(await orig<typeof UpdateNotice>()),
  notifySystem,
}));

const [, LUIS, SAM, NOA] = ROOM_PEOPLE;
const notices = () => useToasts.getState().toasts.map((toast) => toast.title);
const go = (where: "catalog" | "karaoke" | "queue") => act(() => useNav.getState().navigate(where));

/** The host left the room open, and looks at the Catálogo. */
async function start() {
  const app = await renderApp({ karaoke: "songs", rooms: { server: "ready" }, route: "catalog" });
  act(() => void useRooms.getState().open({ name: "Ana", character: null }));
  await app.tick(1000);
  const knock = (who: typeof LUIS) => {
    let call = 0;
    act(() => void (call = app.be.rooms.knock(who)));
    return call;
  };
  return { ...app, room: app.be.rooms, knock };
}

describe("the notice of who is at the door", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    notifySystem.mockClear();
  });

  it("says who it is, and goes to the room without opening the door", async () => {
    const { be, user, knock } = await start();
    expect(notices()).toEqual([]);
    knock(LUIS);
    expect(notices()).toEqual(["Luis quiere entrar a tu sala"]);
    // It waits for its answer.
    expect(useToasts.getState().toasts[0].timeout).toBe(0);
    await user.click(screen.getByRole("button", { name: "Ver" }));
    expect(useNav.getState()).toMatchObject({ route: "karaoke", karaoke: { kind: "room" } });
    expect(notices()).toEqual([]);
    expect(calls(be, "room_admit")).toHaveLength(0);
    expect(useRooms.getState().room!.knocks).toHaveLength(1);
  });

  it("is only one, and says how many there are", async () => {
    const { room, knock } = await start();
    const luis = knock(LUIS);
    const sam = knock(SAM);
    knock(NOA);
    expect(notices()).toEqual(["3 personas quieren entrar a tu sala"]);
    act(() => room.unknock(luis));
    expect(notices()).toEqual(["2 personas quieren entrar a tu sala"]);
    act(() => room.unknock(sam));
    expect(notices()).toEqual(["Noa quiere entrar a tu sala"]);
  });

  it("goes away when nobody is left at the door, or the room is over", async () => {
    const { room, knock } = await start();
    const luis = knock(LUIS);
    act(() => room.unknock(luis));
    expect(notices()).toEqual([]);
    knock(SAM);
    expect(notices()).toHaveLength(1);
    act(() => room.out("over"));
    expect(notices()).toEqual([]);
  });

  it("goes away when the host leaves the room", async () => {
    const { knock } = await start();
    knock(LUIS);
    await act(() => useRooms.getState().leave());
    expect(notices()).toEqual([]);
  });

  it("is not where the room says it, nor over the card of the songs", async () => {
    const { knock } = await start();
    act(() => useNav.getState().openOnline("room"));
    knock(LUIS);
    expect(notices()).toEqual([]);
    go("karaoke");
    expect(notices()).toEqual([]);
    expect(screen.getByText("Luis toca la puerta.")).toBeVisible();
    // Whoever goes on with something else is told again: somebody still waits.
    go("queue");
    expect(notices()).toEqual(["Luis quiere entrar a tu sala"]);
    go("catalog");
    expect(notices()).toHaveLength(1);
    act(() => useNav.getState().openOnline("room"));
    expect(notices()).toEqual([]);
  });

  it("is there while they get ready to sing something else in this computer", async () => {
    const { be, knock } = await start();
    const { itemId } = be.snapshot().karaoke.songs[0];
    act(() => useNav.getState().openSong("lyrics", itemId));
    knock(LUIS);
    expect(notices()).toEqual(["Luis quiere entrar a tu sala"]);
  });

  it("once it is closed, it only comes back with somebody new", async () => {
    const { room, user, knock } = await start();
    const luis = knock(LUIS);
    await user.click(screen.getByRole("button", { name: "Descartar aviso" }));
    expect(notices()).toEqual([]);
    go("queue");
    act(() => void room.enter(NOA));
    expect(notices()).toEqual([]);
    knock(SAM);
    expect(notices()).toEqual(["2 personas quieren entrar a tu sala"]);
    act(() => room.unknock(luis));
    expect(notices()).toEqual(["Sam quiere entrar a tu sala"]);
  });

  it("tells nothing outside of the window, nor of the invitation", async () => {
    vi.spyOn(document, "hasFocus").mockReturnValue(false);
    vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    const { knock, tick } = await start();
    knock(LUIS);
    await tick(1000);
    expect(notifySystem).not.toHaveBeenCalled();
    const [toast] = useToasts.getState().toasts;
    expect(toast.body).toBeUndefined();
    expect(JSON.stringify(toast)).not.toContain(INVITATION.split("#")[1]);
    expect(document.body.innerHTML).not.toContain(INVITATION.split("#")[1]);
  });

  it("does not come to a guest", async () => {
    const { be, tick } = await renderApp({ karaoke: "songs", route: "catalog" });
    act(() => void useRooms.getState().join(INVITATION, { name: "Luis", character: null }));
    await tick(1000);
    act(() => be.rooms.letIn());
    act(() => void be.rooms.knock(SAM));
    expect(notices()).toEqual([]);
  });
});

describe("the notice of the own turn", () => {
  const TURN = "Te toca cantar";

  /** Ana opened a room with Luis, who sings after them, and looks at the Catálogo. */
  async function plays() {
    const app = await start();
    const { be, room, tick } = app;
    const { itemId } = be.snapshot().karaoke.songs.find((one) => !one.missing)!;
    let luis = 0;
    act(() => void (luis = room.enter(LUIS)));
    await act(() => be.invoke("room_song", { itemId }));
    await tick(1000);
    act(() => room.copy(luis, { kind: "ready" }));
    await act(() => be.invoke("room_turns", { who: [0, luis], difficulty: "easy" }));
    await act(() => be.invoke("room_start", {}));
    return { ...app, itemId };
  }

  it("goes to the room, and is not there once the turn is over", async () => {
    const { be, user } = await plays();
    expect(notices()).toEqual([TURN]);
    expect(useToasts.getState().toasts[0].timeout).toBe(0);
    await user.click(screen.getByRole("button", { name: "Volver a la sala" }));
    expect(useNav.getState()).toMatchObject({ route: "karaoke", karaoke: { kind: "room" } });
    expect(notices()).toEqual([]);
    go("queue");
    expect(notices()).toEqual([TURN]);
    await act(() => be.invoke("room_pass", {}));
    expect(notices()).toEqual([]);
  });

  it("is not over the songs, where the card says it, but it is before another one", async () => {
    const { itemId } = await plays();
    go("karaoke");
    expect(notices()).toEqual([]);
    expect(screen.getByText("Te toca cantar.")).toBeVisible();
    act(() => useNav.getState().openSong("before", itemId));
    expect(notices()).toEqual([TURN]);
  });

  it("once it is closed, it comes back after a cut", async () => {
    const { room, user } = await plays();
    const close = () => user.click(screen.getByRole("button", { name: "Descartar aviso" }));
    await close();
    go("queue");
    act(() => void room.enter(SAM));
    expect(notices()).toEqual([]);
    act(() => room.lose());
    expect(notices()).toEqual([]);
    act(() => room.recover());
    expect(notices()).toEqual([TURN]);
  });

  it("is besides the one of who is at the door", async () => {
    const { knock, room } = await plays();
    const noa = knock(NOA);
    expect(notices()).toEqual([TURN, "Noa quiere entrar a tu sala"]);
    act(() => room.unknock(noa));
    expect(notices()).toEqual([TURN]);
  });

  it("comes to a guest too", async () => {
    const { be, tick } = await renderApp({ karaoke: "songs", route: "catalog" });
    act(() => void useRooms.getState().join(INVITATION, { name: "Luis", character: null }));
    await tick(1000);
    act(() => {
      be.rooms.letIn();
      be.rooms.hostSong("Taller Kirie - Noche de papel");
    });
    await tick(1000);
    act(() => {
      be.rooms.hostTurns([0, 1]);
      be.rooms.hostStart();
    });
    expect(notices()).toEqual([]);
    act(() => be.rooms.finish());
    expect(notices()).toEqual([TURN]);
  });
});
