// The window's X with the own room open: hidden in the tray, ymd would keep it open.
import { act, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { api } from "../../ipc/commands";
import { INVITATION } from "../../ipc/mock/rooms";
import { useRooms } from "../../store/rooms";
import { calls, renderApp } from "./harness";

const TITLE = "¿Cerrar también tu sala?";
const question = () => screen.queryByRole("dialog", { name: TITLE });
const answer = (name: string) => within(question()!).getByRole("button", { name });

/** The host left the room open, and looks at the Catálogo. */
async function start(settings = {}) {
  const app = await renderApp({
    karaoke: "songs",
    rooms: { server: "ready" },
    route: "catalog",
    settings: { language: "es", ...settings },
  });
  act(() => void useRooms.getState().open({ name: "Ana", character: null }));
  await app.tick(1000);
  expect(useRooms.getState().room).toMatchObject({ host: true, phase: { kind: "in" } });
  const x = async () => {
    let goesOn = false;
    act(() => void (goesOn = app.be.simulateWindowClose()));
    await app.tick(0);
    return goesOn;
  };
  const hides = () => calls(app.be, "hide_window").length;
  return { ...app, x, hides };
}

describe("the window's X with the own room open", () => {
  it("asks before hiding, and closes the room", async () => {
    const { be, user, tick, x, hides } = await start();
    expect(await x()).toBe(true);
    expect(question()).toHaveAccessibleDescription(
      "Si la dejas abierta, sigue gastando tu tiempo gratis de hoy.",
    );
    expect(hides()).toBe(0);
    // It is over for everybody: it takes more than an Enter.
    expect(answer("Dejarla abierta")).toHaveFocus();

    await user.click(answer("Cerrar la sala"));
    await tick(0);
    expect(question()).toBeNull();
    expect(calls(be, "room_leave")).toHaveLength(1);
    expect(useRooms.getState().room).toBeNull();
    expect(hides()).toBe(1);
    expect(be.snapshot().settings.trayHintShown).toBe(true);

    // Without a room, the X only hides.
    expect(await x()).toBe(true);
    expect(question()).toBeNull();
  });

  it("leaves it open if that is what they want", async () => {
    const { be, user, tick, x, hides } = await start();
    await x();
    await user.click(answer("Dejarla abierta"));
    await tick(0);
    expect(question()).toBeNull();
    expect(calls(be, "room_leave")).toHaveLength(0);
    expect(useRooms.getState().room).not.toBeNull();
    expect(hides()).toBe(1);
  });

  it("goes back to ymd without doing anything", async () => {
    const { be, user, x, hides } = await start();
    await x();
    await user.keyboard("{Escape}");
    expect(question()).toBeNull();
    expect(calls(be, "room_leave")).toHaveLength(0);
    expect(hides()).toBe(0);
  });

  it("does not ask for a room that is over, nor for the next one", async () => {
    const { be, tick, x, hides } = await start();
    await x();
    act(() => be.rooms.out("over"));
    expect(question()).toBeNull();
    await act(() => useRooms.getState().leave());
    act(() => void useRooms.getState().open({ name: "Ana", character: null }));
    await tick(1000);
    expect(useRooms.getState().room).toMatchObject({ host: true, phase: { kind: "in" } });
    expect(question()).toBeNull();
    expect(hides()).toBe(0);
  });

  it("asks for the one that is being opened, which the window does not know yet", async () => {
    const { user, tick, x, hides } = await start();
    act(() => useRooms.setState({ room: null }));
    await x();
    expect(question()).not.toBeNull();
    expect(hides()).toBe(0);
    await user.click(answer("Cerrar la sala"));
    await tick(0);
    expect(useRooms.getState().room).toBeNull();
    expect(hides()).toBe(1);
  });

  it("hides at once if the room was just left from here", async () => {
    const { be, tick, x, hides } = await start();
    const { room } = useRooms.getState();
    // ymd did not get to it yet, neither for the X nor when it is asked which one there is.
    const still = vi.spyOn(api, "room").mockResolvedValueOnce(room);
    await act(() => useRooms.getState().leave());
    vi.spyOn(be.rooms, "isHosting").mockReturnValueOnce(true);
    await x();
    await tick(0);
    expect(still).toHaveBeenCalledOnce();
    still.mockRestore();
    expect(useRooms.getState().room).toBeNull();
    expect(question()).toBeNull();
    expect(hides()).toBe(1);
    expect(calls(be, "room_leave")).toHaveLength(1);
  });

  it("does not ask when the X quits ymd, which ends the room", async () => {
    const { x } = await start({ closeToTray: false });
    expect(await x()).toBe(false);
    expect(question()).toBeNull();
  });

  it("asks a guest nothing: it is not their account", async () => {
    const { be, tick } = await renderApp({ karaoke: "songs", route: "catalog" });
    act(() => void useRooms.getState().join(INVITATION, { name: "Luis", character: null }));
    await tick(1000);
    act(() => be.rooms.letIn());
    await tick(0);
    expect(useRooms.getState().room).toMatchObject({ host: false, phase: { kind: "in" } });
    act(() => void be.simulateWindowClose());
    await tick(0);
    expect(question()).toBeNull();
    expect(be.snapshot().settings.trayHintShown).toBe(true);
  });
});
