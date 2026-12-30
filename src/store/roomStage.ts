// What the window remembers of the online room there is: ymd knows the rest.
import { create } from "zustand";
import type { Room, RoomTurn, SingState } from "../ipc/types";

/** The last that was known of who has the turn in a room, here or somewhere else. */
interface Rested {
  roomId: string;
  turn: number;
  state: SingState;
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
  inside: null,
};

export const useRoomStage = create<RoomStageState>(() => FRESH);

/** The turn that everybody waits for, if it is of who is here. */
export function turnHere({ phase, playing, turns, me }: Room): RoomTurn | null {
  if (phase.kind !== "in" || !playing) return null;
  const now = turns.find(({ state }) => state === "next" || state === "singing");
  return now?.who === me ? now : null;
}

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
