// A room of the running app, for the tests: nobody does anything by themselves, and the clock is the
// real one, that the tests move by hand.
import { act, fireEvent, screen } from "@testing-library/react";
import { vi } from "vitest";
import { calls, renderApp, type Harness } from "../../../../app/__tests__/harness";
import { api } from "../../../../ipc/commands";
import { INVITATION } from "../../../../ipc/mock/rooms";
import type { RoomPerson } from "../../../../ipc/types";
import { useKaraoke } from "../../../../store/karaoke";
import { useNav } from "../../../../store/nav";
import { useRooms } from "../../../../store/rooms";

export const wait = (ms = 0) => act(() => vi.advanceTimersByTimeAsync(ms).then(() => {}));
export const button = (name: string | RegExp) => screen.getByRole("button", { name });
export const press = (name: string | RegExp) => fireEvent.click(button(name));
export const none = (name: string | RegExp) => screen.queryByRole("button", { name }) === null;
export const key = (name: string) => fireEvent.keyDown(document.activeElement!, { key: name });

export interface InRoom {
  be: Harness["be"];
  /** what the others do */
  others: (does: (rooms: Harness["be"]["rooms"]) => unknown) => Promise<void>;
  /** what was asked of the room with that command */
  asked: (cmd: string) => Record<string, unknown>[];
  people: () => RoomPerson[];
}

export async function enterRoom({
  host = true,
  before = (_: Harness["be"]) => {},
} = {}): Promise<InRoom> {
  const { be } = await renderApp({
    ...{ clock: "real", karaoke: "songs", route: "karaoke" },
    rooms: { server: "ready" },
  });
  before(be);
  await screen.findByRole("button", { name: /^Taller Kirie/ });
  vi.useFakeTimers();
  const { open, join } = useRooms.getState();
  act(() => {
    useNav.getState().openOnline("room");
    void (host
      ? open({ name: "Ana", character: { id: "kiri", version: 0 } })
      : join(INVITATION, { name: "Luis", character: { id: "amate", version: 0 } }));
  });
  await wait(800);
  if (!host) act(() => be.rooms.letIn());
  await wait();
  return {
    be,
    others: async (does) => {
      act(() => void does(be.rooms));
      await wait();
    },
    asked: (cmd) => calls(be, cmd).map((one) => one.args ?? {}),
    people: () => be.snapshot().rooms.room!.people,
  };
}

/** The host chooses a song that everybody has. */
export async function withSong({ others, people }: InRoom, title = "Noche de papel") {
  const song = useKaraoke.getState().songs!.find((one) => one.title.includes(title))!;
  await act(() => api.roomSong(song.itemId));
  await wait(500);
  await others((rooms) => {
    for (const { id } of people()) rooms.copy(id, { kind: "ready" });
  });
}

/** Ana opened it, and Luis and Sam are in it, with the song. */
export async function readyRoom(guests = 2): Promise<InRoom> {
  const room = await enterRoom();
  await room.others((rooms) => {
    for (let i = 0; i < guests; i++) rooms.enter();
  });
  await withSong(room);
  return room;
}
