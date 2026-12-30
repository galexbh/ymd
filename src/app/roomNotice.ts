// What waits for whoever is in a room and looks at something else: somebody at the door, who only its
// host can let in, or their own turn to sing. A toast says so for as long as it waits, and there is
// never more than one of each. It opens no door, makes no sound and tells nothing outside of the
// window.
import i18n from "../i18n";
import type { Room } from "../ipc/types";
import { useNav } from "../store/nav";
import { useRooms } from "../store/rooms";
import { turnHere } from "../store/roomStage";
import { useToasts } from "../ui";

interface Notice {
  /** the number of each thing that waits */
  waits: (room: Room) => number[];
  title: (room: Room) => string;
  /** goes to the room */
  go: () => string;
}

const door: Notice = {
  waits: ({ host, knocks }) => (host ? knocks.map((knock) => knock.call) : []),
  title: ({ knocks }) =>
    i18n.t("karaoke.online.knock.title", { count: knocks.length, name: knocks[0].name }),
  go: () => i18n.t("karaoke.online.knock.look"),
};

/** Also when it was left in the middle, once the connection is back. */
const turn: Notice = {
  waits: (room) => {
    const own = turnHere(room);
    return own ? [own.turn] : [];
  },
  title: () => i18n.t("karaoke.online.turn"),
  go: () => i18n.t("karaoke.online.still.back"),
};

/** The room itself says it, and so does the card over the songs. */
function isSeen(): boolean {
  const { route, karaoke } = useNav.getState();
  return route === "karaoke" && (karaoke.kind === "room" || karaoke.kind === "songs");
}

function connect({ waits, title, go }: Notice): () => void {
  let shown: { id: number; waiting: number[] } | null = null;
  /** what a notice that was closed told */
  let closed: number[] = [];

  const take = () => {
    const last = shown;
    shown = null;
    if (last) useToasts.getState().dismiss(last.id);
  };
  const look = () => {
    const { room } = useRooms.getState();
    const waiting = room ? waits(room) : [];
    const { toasts } = useToasts.getState();
    if (shown && !toasts.some((toast) => toast.id === shown!.id)) {
      closed = shown.waiting;
      shown = null;
    }
    closed = closed.filter((one) => waiting.includes(one));
    // What comes after it was closed is news, and then everything counts.
    if (!room || isSeen() || waiting.every((one) => closed.includes(one))) return take();
    if (shown?.waiting.join() === waiting.join()) return;
    take();
    shown = {
      waiting,
      id: useToasts.getState().push({
        tone: "info",
        title: title(room),
        // It waits for its answer.
        timeout: 0,
        actions: [{ label: go(), onClick: () => useNav.getState().openOnline("room") }],
      }),
    };
  };
  const offs = [useRooms.subscribe(look), useNav.subscribe(look)];
  return () => {
    offs.forEach((off) => off());
    take();
  };
}

/** Wires both notices to the room and to where whoever is in it looks. Returns the cleanup. */
export function connectRoomNotice(): () => void {
  const offs = [connect(door), connect(turn)];
  return () => offs.forEach((off) => off());
}
