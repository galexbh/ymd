// The online room, for whoever is in it: the wings while nobody sings, the stage when somebody does,
// and why it is over.
import { useState } from "react";
import type { Room } from "../../../ipc/types";
import { useRooms } from "../../../store/rooms";
import { Backstage } from "./Backstage";
import { Over } from "./Over";
import { Performance } from "./Performance";
import { canFollow, tableOf } from "./table";

export function RoomScreen() {
  const room = useRooms((st) => st.room);
  if (!room) return null;
  switch (room.phase.kind) {
    case "out":
      return <Over room={room} />;
    case "in":
    case "lost":
      return <Inside key={room.roomId} room={room} />;
    default:
      // Whoever is at the door is not in yet.
      return null;
  }
}

function Inside({ room }: { room: Room }) {
  const [seen, setSeen] = useState(() => ({ room, table: tableOf(null, room) }));
  if (seen.room !== room) setSeen({ room, table: tableOf(seen.table, room) });
  /** Back in the wings, another song is what comes next. */
  const [picks, setPicks] = useState(false);
  const { table } = seen;
  // Without a copy that goes along there is nothing to hear: they wait in the wings.
  if (table && (!table.playing || canFollow(room))) {
    return (
      <Performance
        room={room}
        table={table}
        onBack={(picks) => {
          setPicks(picks);
          setSeen({ room, table: null });
        }}
      />
    );
  }
  return <Backstage room={room} picks={picks} />;
}
