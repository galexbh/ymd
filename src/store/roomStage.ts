// What the window remembers of the online room there is: ymd knows the rest.
import { create } from "zustand";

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
}

const FRESH: RoomStageState = {
  staged: false,
  others: 1,
  installing: false,
  refusedIn: null,
  renewedIn: null,
};

export const useRoomStage = create<RoomStageState>(() => FRESH);

export const resetRoomStageStore = () => useRoomStage.setState(FRESH);
