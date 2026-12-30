// What the window remembers of an online room while it is sung in it: ymd knows the rest.
import { create } from "zustand";

interface RoomStageState {
  /** The stage is on screen, and it takes the whole window. */
  staged: boolean;
  /** How loud the others are heard, from 0 to 1, for as long as ymd is open. */
  others: number;
}

const FRESH: RoomStageState = { staged: false, others: 1 };

export const useRoomStage = create<RoomStageState>(() => FRESH);

export const resetRoomStageStore = () => useRoomStage.setState(FRESH);
