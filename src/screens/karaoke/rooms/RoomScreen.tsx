import { useRooms } from "../../../store/rooms";

/** The online room, for whoever is in it. */
export function RoomScreen() {
  const room = useRooms((st) => st.room);
  return room && <section data-testid="room" data-phase={room.phase.kind} />;
}
