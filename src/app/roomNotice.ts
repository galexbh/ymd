// Somebody is at the door of the room, and only its host can let them in: a toast says so while the
// host looks at something else. It is there as long as somebody waits, and there is never more than
// one. It opens no door, makes no sound and tells nothing outside of the window.
import i18n from "../i18n";
import type { RoomKnock } from "../ipc/types";
import { useNav } from "../store/nav";
import { useRooms } from "../store/rooms";
import { useToasts } from "../ui";

const NOBODY: RoomKnock[] = [];

/** The room itself says it, and so does the card over the songs. */
function isSeen(): boolean {
  const { route, karaoke } = useNav.getState();
  return route === "karaoke" && (karaoke.kind === "room" || karaoke.kind === "songs");
}

function waiting(): RoomKnock[] {
  const { room } = useRooms.getState();
  // Nobody is at the door of a room that is over.
  return room?.host ? room.knocks : NOBODY;
}

/** Wires the notice to the room and to where the host is. Returns the cleanup. */
export function connectRoomNotice(): () => void {
  let shown: { id: number; calls: number[] } | null = null;
  /** the ones of a notice that the host closed */
  let closed: number[] = [];

  const take = () => {
    const last = shown;
    shown = null;
    if (last) useToasts.getState().dismiss(last.id);
  };
  const look = () => {
    const knocks = waiting();
    const calls = knocks.map((knock) => knock.call);
    const { toasts } = useToasts.getState();
    if (shown && !toasts.some((toast) => toast.id === shown!.id)) {
      closed = shown.calls;
      shown = null;
    }
    closed = closed.filter((call) => calls.includes(call));
    // Whoever comes after it was closed is news, and then everybody counts.
    if (isSeen() || calls.every((call) => closed.includes(call))) return take();
    if (shown?.calls.join() === calls.join()) return;
    take();
    const values = { count: knocks.length, name: knocks[0].name };
    shown = {
      calls,
      id: useToasts.getState().push({
        tone: "info",
        title: i18n.t("karaoke.online.knock.title", values),
        // It waits for its answer.
        timeout: 0,
        actions: [
          {
            label: i18n.t("karaoke.online.knock.look"),
            onClick: () => useNav.getState().openOnline("room"),
          },
        ],
      }),
    };
  };
  const offs = [useRooms.subscribe(look), useNav.subscribe(look)];
  return () => {
    offs.forEach((off) => off());
    take();
  };
}
