// The window's X with the own room open. Hidden in the tray, ymd would keep it open, and it spends
// the free hours of the person's account: they say whether it ends (`app://closing-with-room`).
import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "../ipc/commands";
import { events } from "../ipc/events";
import type { Room } from "../ipc/types";
import { useRooms } from "../store/rooms";
import { Button, Dialog } from "../ui";

/** The room that would stay open behind the window, if there is one. */
const hosted = (room: Room | null) =>
  room?.host && room.phase.kind !== "out" ? room.roomId : null;

const hide = () => void api.hideWindow().catch(() => undefined);

export function ClosingWithRoom() {
  const { t } = useTranslation();
  const about = useId();
  const [asked, setAsked] = useState<string | null>(null);
  // If it ends while it is asked, there is nothing to ask.
  const open = useRooms((st) => asked !== null && hosted(st.room) === asked);

  useEffect(() => {
    let alive = true;
    let off: (() => void) | null = null;
    const ask = async () => {
      // The one that is being opened may not be known here yet.
      await useRooms.getState().load();
      const room = hosted(useRooms.getState().room);
      // It was just left from here, and ymd did not know yet.
      if (room === null) hide();
      setAsked(room);
    };
    void events
      .onClosingWithRoom(() => void ask())
      .then((un) => {
        if (alive) off = un;
        else un();
      })
      .catch(() => undefined);
    return () => {
      alive = false;
      off?.();
    };
  }, []);

  const answer = (closes: boolean) => {
    setAsked(null);
    // The window does not wait for the server to know.
    if (closes)
      void useRooms
        .getState()
        .leave()
        .catch(() => undefined);
    hide();
  };
  return (
    <Dialog
      open={open}
      onClose={() => setAsked(null)}
      title={t("karaoke.room.behind.title")}
      describedBy={about}
      footer={
        <>
          <Button data-autofocus variant="ghost" onClick={() => answer(false)}>
            {t("karaoke.room.behind.keep")}
          </Button>
          <Button variant="primary" onClick={() => answer(true)}>
            {t("karaoke.room.close")}
          </Button>
        </>
      }
    >
      <p id={about}>{t("karaoke.room.behind.body")}</p>
    </Dialog>
  );
}
