// What the window remembers of the online room there is: ymd knows the rest.
import { create } from "zustand";
import type { Room, RoomTurn, SingState } from "../ipc/types";

/** The last that was known of who has the turn in a room, here or somewhere else. */
interface Rested {
  roomId: string;
  turn: number;
  state: SingState;
}

/** Whose turn it was the last time that ymd said it. */
interface Current {
  roomId: string;
  turn: number;
  singing: boolean;
  /** Something of it was sung before what they sing now. Null when nobody here knows. */
  sung: boolean | null;
}

interface RoomStageState {
  /** The stage is on screen, and it takes the whole window. */
  staged: boolean;
  /** How loud the others are heard, from 0 to 1, for as long as ymd is open. */
  others: number;
  /** The song of the room waits for an add-on that is being installed. */
  installing: boolean;
  /** `Room.roomId` of the one where somebody was refused, who can call again. */
  refusedIn: string | null;
  /** `Room.roomId` of the one that has a new invitation, until it is copied. */
  renewedIn: string | null;
  /** With it, whoever loses the connection while they sing finds their song where it was, and so do
   * those who heard them. */
  rested: Rested | null;
  current: Current | null;
  /** The last room of somebody else that they were let into, and who opened it: ymd forgets that when
   * the server loses the room. */
  inside: { roomId: string; owner: string } | null;
}

const FRESH: RoomStageState = {
  staged: false,
  others: 1,
  installing: false,
  refusedIn: null,
  renewedIn: null,
  rested: null,
  current: null,
  inside: null,
};

export const useRoomStage = create<RoomStageState>(() => FRESH);

/** The turn that is sung, or is going to be. */
const currentOf = ({ playing, turns }: Room): RoomTurn | undefined =>
  playing ? turns.find(({ state }) => state === "next" || state === "singing") : undefined;

/** The turn that everybody waits for, if it is of who is here. */
export function turnHere(room: Room): RoomTurn | null {
  const now = room.phase.kind === "in" ? currentOf(room) : undefined;
  return now?.who === room.me ? now : null;
}

/** Whoever loses the connection while they sing has their turn again as if it had not begun. ymd says
 * what they had, but not of whoever opened the room: then only who was there knows. */
export function noteTurn(room: Room, prev: Room | null): void {
  const now = currentOf(room);
  if (!now) return;
  const { roomId } = room;
  const { current } = useRoomStage.getState();
  const same = current?.roomId === roomId && current.turn === now.turn ? current : null;
  const singing = now.state === "singing";
  // Without a table right before this one, something can have happened meanwhile.
  const seen = prev?.phase.kind === "in" && prev.turns.length > 0;
  const sungOf = () => {
    if (!singing && now.score) return true;
    if (same?.singing && !(singing && seen)) return true;
    if (same && (seen || same.sung)) return same.sung;
    return seen || (!singing && now.who !== 0) ? false : null;
  };
  useRoomStage.setState({ current: { roomId, turn: now.turn, singing, sung: sungOf() } });
}

/** Whether something of that turn was sung before what they sing now; null when it is not known. */
export const sungIn = (roomId: string, turn: number | undefined) => (st: RoomStageState) =>
  st.current?.roomId === roomId && st.current.turn === turn ? st.current.sung : null;

/** The own turn, if it is the one that comes now and it was left in the middle. */
export function restedIn(room: Room): Rested | null {
  const { rested } = useRoomStage.getState();
  if (rested?.roomId !== room.roomId || rested.state.ms === 0) return null;
  return turnHere(room)?.turn === rested.turn ? rested : null;
}

/** ymd only keeps the place of a song of this computer until another one is opened. */
export const forgetRested = () =>
  useRoomStage.setState(({ rested }) => (rested?.state.remote ? {} : { rested: null }));

/** Whoever opened the room is the first one in it. */
export function noteInside({ roomId, host, phase, people }: Room): void {
  const owner = people.find(({ id }) => id === 0)?.name;
  if (host || phase.kind !== "in" || !owner) return;
  const { inside } = useRoomStage.getState();
  if (inside?.roomId === roomId && inside.owner === owner) return;
  useRoomStage.setState({ inside: { roomId, owner } });
}

/** Who has to let them in again, if they were in that room before. */
export const ownerOf = (room: Room | null) => (st: RoomStageState) =>
  room && st.inside?.roomId === room.roomId ? st.inside.owner : null;

export const resetRoomStageStore = () => useRoomStage.setState(FRESH);
