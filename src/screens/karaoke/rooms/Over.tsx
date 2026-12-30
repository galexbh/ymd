// When there is no more room: why, and what can be done now.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { Room } from "../../../ipc/types";
import { useCharacters } from "../../../store/characters";
import { useNav } from "../../../store/nav";
import { useRooms } from "../../../store/rooms";
import { Button } from "../../../ui";
import { ScreenHeader } from "../../shared/ScreenHeader";
import { leaveRoom } from "./ask";
import { endingOf, endingText } from "./ending";
import { hostOf, performerOf, personOf } from "./people";
import { QUIET, Wings } from "./Wings";
import s from "./room.module.css";

export function Over({ room }: { room: Room }) {
  const { t } = useTranslation();
  const performers = useCharacters((st) => st.performers);
  const [now] = useState(() => Date.now());
  const { host } = room;
  const why = endingOf(room, now);
  const { title, body } = endingText(t, room, why);
  const name = hostOf(room)?.name ?? "";
  const mine = personOf(room, room.me);
  /** the way back, where there is one: the screens of the way in say how it goes */
  const again = () => {
    if (!mine) return;
    const { callAgain, settle } = useRooms.getState();
    if (host) {
      leaveRoom();
      settle();
    } else void callAgain({ name: mine.name, character: mine.character }).catch(() => {});
    useNav.getState().openOnline(host ? "create" : "enter");
  };
  const goesOn = !!mine && (host ? why === "time" || why === "lost" : why === "lost");
  return (
    <div className={s.page} data-testid="room" data-phase="out" data-why={why}>
      <ScreenHeader
        title={host ? t("karaoke.room.mine") : t("karaoke.room.of", { name })}
        back={{ label: t("karaoke.back"), onClick: leaveRoom }}
      />
      <Wings
        className={s.picture}
        scene={{
          ...QUIET,
          view: "outside",
          outside: {
            lamp: false,
            who: mine ? performerOf(mine, performers) : null,
          },
        }}
      />
      <div className={s.told}>
        <div role="status">
          <h2>{title}</h2>
          <p>{body}</p>
        </div>
        <div className={s.actions}>
          {goesOn && (
            <Button variant="primary" onClick={again}>
              {t(`karaoke.room.over.${host ? "create" : "knock"}`)}
            </Button>
          )}
          <Button variant={goesOn ? "ghost" : "primary"} onClick={leaveRoom}>
            {t("karaoke.back")}
          </Button>
        </div>
      </div>
    </div>
  );
}
