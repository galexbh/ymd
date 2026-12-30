// What the window remembers of the online room there is: ymd knows the rest.
import { create } from "zustand";
import type { Room, SingState } from "../ipc/types";

/** The last that was known of what is sung here in a room. */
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
  /** With it, whoever loses the connection while they sing finds their song where it was. */
  rested: Rested | null;
}

const FRESH: RoomStageState = {
  staged: false,
  others: 1,
  installing: false,
  refusedIn: null,
  renewedIn: null,
  rested: null,
};

export const useRoomStage = create<RoomStageState>(() => FRESH);

/** The own turn, if it is the one that comes now and it was left in the middle. */
export function restedIn({ roomId, me, turns }: Room): Rested | null {
  const { rested } = useRoomStage.getState();
  if (rested?.roomId !== roomId || rested.state.ms === 0) return null;
  const now = turns.find(({ state }) => state === "next" || state === "singing");
  return now?.turn === rested.turn && now.who === me ? rested : null;
}

/** ymd only keeps the place of a song until something else is opened, also a microphone to try it. */
export const forgetRested = () => useRoomStage.setState({ rested: null });

export const resetRoomStageStore = () => useRoomStage.setState(FRESH);
