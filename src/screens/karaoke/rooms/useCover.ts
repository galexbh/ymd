import type { RoomSong } from "../../../ipc/types";
import { useKaraoke } from "../../../store/karaoke";

/** The picture of the copy that there is here, if there is one. */
export const useCover = (song: RoomSong | null): string | null =>
  useKaraoke(
    (st) =>
      (song?.itemId != null && st.songs?.find((one) => one.itemId === song.itemId)?.thumbnail) ||
      null,
  );
