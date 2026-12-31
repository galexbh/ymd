// The online rooms: the one there is, and the server of the person, which rooms open in. Both are
// what ymd says of them. Nothing here connects by itself: only opening a room, coming into one, or
// what is done with the server.
import { create } from "zustand";
import { api, toCommandError } from "../ipc/commands";
import { events } from "../ipc/events";
import type { CommandError, Room, RoomMe, RoomServer, RoomServerStep } from "../ipc/types";
import { settleListeners } from "./listen";
import { noteInside, noteTurn } from "./roomStage";

type RoomListener = (room: Room, prev: Room | null) => void;
const listeners = new Set<RoomListener>();

/** Called on every update of the room, after the store has it. Returns the cleanup. */
export function onRoomChange(fn: RoomListener): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

/** What was last asked of the server: to have one for a room, to bring it up to date, to take it away,
 * or to stop. ymd tells how it goes, and not which one it is. */
export type ServerErrand = "make" | "update" | "remove" | "cancel";

interface RoomsState {
  /** The one there is, or the one that ended and nobody left yet. */
  room: Room | null;
  /** It is being opened, or its door is being looked for. */
  entering: "open" | "join" | null;
  /** why the last try of coming in was of no use */
  entryError: CommandError | null;
  /** there is an invitation to call again with */
  invited: boolean;
  /** null until somebody needs it: ymd asks the keychain for it */
  server: RoomServer | null;
  /** it could not be read, or ymd did not take what was asked of it */
  serverError: CommandError | null;
  /** null once it is told how it ended */
  errand: ServerErrand | null;
  /** Where the errand got to before the permission was given back, which is always done: also when
   * it failed or was canceled. */
  reached: RoomServerStep | null;
  /** the permission for it is one that the person copies */
  byHand: boolean;

  /** Reads the room there is. */
  load: () => Promise<void>;
  /** Reads the server there is, unless it is known. */
  loadServer: () => Promise<void>;
  /** Puts it there, or goes on with bringing it up to date; while an account is being chosen, it is
   * that one. */
  makeServer: (account?: string | null, byHand?: boolean) => Promise<void>;
  updateServer: () => Promise<void>;
  removeServer: (byHand?: boolean) => Promise<void>;
  /** Stops, or forgets what failed. */
  cancelServer: () => Promise<void>;
  /** Everybody knows how the last errand and the last try ended. */
  settle: () => void;
  open: (me: RoomMe) => Promise<void>;
  /** Calls at the door. The invitation is a secret: it is kept for `callAgain`, and not shown. */
  join: (invitation: string, me: RoomMe) => Promise<void>;
  /** Calls again at the door of the last room. */
  callAgain: (me: RoomMe) => Promise<void>;
  /** Leaves the room, or stops coming into it. */
  leave: () => Promise<void>;
}

/** The invitation to the last room that somebody came into from here. */
let last: string | null = null;
/** The last time that somebody came in or left: what an older one was waiting for is of no use. */
let attempt = 0;
/** What still comes of a room that was left is of no use either. */
let left: string | null = null;

const EMPTY = {
  room: null,
  entering: null,
  entryError: null,
  invited: false,
  server: null,
  serverError: null,
  errand: null,
  reached: null,
  byHand: false,
};

function applyRoom(room: Room): void {
  if (room.roomId === left) return;
  const last = useRooms.getState().room;
  const prev = last?.roomId === room.roomId ? last : null;
  noteInside(room);
  noteTurn(room, prev);
  useRooms.setState({ room });
  listeners.forEach((fn) => fn(room, prev));
}

function applyServer(server: RoomServer): void {
  const { state } = server;
  if (state.kind !== "making") return useRooms.setState({ server, serverError: null });
  const { reached } = useRooms.getState();
  useRooms.setState({
    ...{ server, serverError: null, byHand: server.byHand },
    reached: state.step === "giving_back" ? reached : state.step,
  });
}

export const useRooms = create<RoomsState>((set, get) => {
  const enter = async (entering: "open" | "join", comes: () => Promise<Room>) => {
    const at = ++attempt;
    set({ room: null, entering, entryError: null, invited: entering === "join" });
    try {
      const room = await comes();
      // An update can come before the answer, and it is newer.
      if (at === attempt && get().room?.roomId !== room.roomId) applyRoom(room);
    } catch (e) {
      // Whoever left already knows.
      if (at !== attempt) return;
      set({ entryError: toCommandError(e) });
      throw e;
    } finally {
      if (at === attempt) set({ entering: null });
    }
  };
  const ask = async (errand: ServerErrand, asked: () => Promise<unknown>) => {
    set({ errand, serverError: null, entryError: null });
    try {
      await asked();
    } catch (e) {
      set({ serverError: toCommandError(e) });
    }
  };
  return {
    ...EMPTY,

    load: async () => {
      try {
        const room = await api.room();
        if (!room || get().room || room.roomId === left) return;
        noteInside(room);
        noteTurn(room, null);
        set({ room });
      } catch (e) {
        console.error("ymd: could not read the room there is", toCommandError(e).detail);
      }
    },

    loadServer: async () => {
      if (get().server) return;
      try {
        const server = await api.roomServer();
        if (!get().server) applyServer(server);
      } catch (e) {
        set({ serverError: toCommandError(e) });
      }
    },

    makeServer: (account = null, byHand = false) =>
      ask(get().errand === "update" ? "update" : "make", () => api.roomServerMake(account, byHand)),

    updateServer: () => ask("update", () => api.roomServerMake(null, false)),

    removeServer: (byHand = false) => ask("remove", () => api.roomServerRemove(byHand)),

    cancelServer: () => ask("cancel", api.roomServerCancel),

    settle: () => set({ errand: null, entryError: null, serverError: null }),

    open: (me) => {
      last = null;
      return enter("open", () => api.roomOpen(me));
    },

    join: (invitation, me) => {
      last = invitation;
      return enter("join", () => api.roomJoin(invitation, me));
    },

    callAgain: async (me) => {
      if (last !== null) await get().join(last, me);
    },

    leave: async () => {
      attempt++;
      last = null;
      left = get().room?.roomId ?? left;
      // The window does not wait for the server to know.
      set({ room: null, entering: null, entryError: null, invited: false });
      await api.roomLeave();
    },
  };
});

export async function connectRooms(): Promise<() => void> {
  const offs = await settleListeners([
    events.onRoomUpdate(applyRoom),
    events.onRoomServer(applyServer),
  ]);
  await useRooms.getState().load();
  return () => offs.forEach((off) => off());
}

export function resetRoomsStore() {
  listeners.clear();
  attempt++;
  [last, left] = [null, null];
  useRooms.setState(EMPTY);
}

/** Whether there is a room to come back to, and not one that is over. */
export const isOpen = (room: Room | null): boolean => room !== null && room.phase.kind !== "out";

/** Where somebody is with the room there is: at its door, or inside. Whoever was never let in stays at
 * the door, also when it is over; and whoever was inside is there again if the server lost the room. */
export function placeOf(room: Room | null): "door" | "inside" | null {
  if (!room) return null;
  const { host, me, phase } = room;
  if (host || phase.kind === "in") return "inside";
  const calls = phase.kind === "waiting" || phase.kind === "connecting";
  const refused = phase.kind === "out" && (phase.why === "refused" || phase.why === "full");
  return calls || refused || me === 0 ? "door" : "inside";
}
