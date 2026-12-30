import { useState, useSyncExternalStore } from "react";
import type { SingTurn } from "../../ipc/types";
import { Singer, type SingerView, type Volume } from "./singer";

/** The player of a song for as long as the screen is there. It opens nothing by itself. */
export function useSinger(
  itemId: number,
  volume: Volume,
  turn: SingTurn | null = null,
): [Singer, SingerView] {
  const [singer] = useState(() => new Singer(itemId, volume, turn));
  const view = useSyncExternalStore(singer.subscribe, () => singer.view);
  return [singer, view];
}

/** Something of the place where the song is, such as its second. Only a change draws again. */
export const usePlace = <T extends number | boolean | null>(
  singer: Singer,
  pick: (ms: number) => T,
): T => useSyncExternalStore(singer.onFrame, () => pick(singer.heard()));
