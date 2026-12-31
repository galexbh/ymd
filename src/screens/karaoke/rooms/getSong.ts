// The own copy of the song of the room, for whoever came. It takes the Separator to prepare it, and
// who never prepared one does not have it: pressing the same button brings both.
import { api } from "../../../ipc/commands";
import type { DepsReport } from "../../../ipc/types";
import { depById, isPresent, useDeps } from "../../../store/deps";
import { useRooms } from "../../../store/rooms";
import { useRoomStage } from "../../../store/roomStage";
import { personOf } from "./people";

/** How large the Separator is, if it has to be downloaded and ymd can. */
export function separatorSize(report: DepsReport | null): number | null {
  const separator = depById(report, "separator");
  return separator && !isPresent(separator) && separator.canInstall ? separator.size : null;
}

/** The song of the room, if it still has to be got here. */
function wanted(): string | null {
  const { room } = useRooms.getState();
  if (!room?.song || personOf(room, room.me)?.copy.kind !== "missing") return null;
  const { title, site, ms } = room.song;
  return JSON.stringify([room.roomId, title, site, ms]);
}

/** Gets the song, and before it what it takes to prepare it. Meanwhile the room can be left, or the
 * song can be another one: nobody asked for that one. */
export async function getSong(): Promise<void> {
  if (separatorSize(useDeps.getState().report) !== null) {
    const song = wanted();
    useRoomStage.setState({ installing: true });
    try {
      // Why it could not be, the notice says.
      if (!(await useDeps.getState().install("separator"))) return;
    } finally {
      useRoomStage.setState({ installing: false });
    }
    if (song === null || song !== wanted()) return;
  }
  await api.roomGetSong();
}
