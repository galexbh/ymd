// When there is no more room: why, and what can be done now.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toCommandError } from "../../../ipc/commands";
import type { CommandError, Room, RoomOut } from "../../../ipc/types";
import { useCharacters } from "../../../store/characters";
import { useRooms } from "../../../store/rooms";
import { Button, ErrorNotice } from "../../../ui";
import { useErrorFixes } from "../../shared/errorFixes";
import { ScreenHeader } from "../../shared/ScreenHeader";
import { leaveRoom } from "./ask";
import { hostOf, performerOf, personOf } from "./people";
import { QUIET, Wings } from "./Wings";
import s from "./room.module.css";

/** Those that never let somebody in, and that of the server, have screens of their own. */
type Why = Exclude<RoomOut, "over" | "refused" | "full" | "limit"> | "closed" | "time";
/** What the clocks of two computers can differ in. */
const SKEW_MS = 30_000;

/** Whoever opened a room, and closed it, is not here to be told. */
const whyOf = ({ phase, host, endsAt }: Room, now: number): Why => {
  const why = phase.kind === "out" ? phase.why : "lost";
  if (why === "put_out" || why === "rude" || why === "replaced" || why === "lost") return why;
  return host || (endsAt > 0 && now >= endsAt - SKEW_MS) ? "time" : "closed";
};

export function Over({ room }: { room: Room }) {
  const { t } = useTranslation();
  const performers = useCharacters((st) => st.performers);
  const fixes = useErrorFixes();
  const [now] = useState(() => Date.now());
  const [error, setError] = useState<CommandError | null>(null);
  const { host } = room;
  const why = whyOf(room, now);
  const name = hostOf(room)?.name ?? "";
  const mine = personOf(room, room.me);
  const says =
    why === "time" || why === "lost"
      ? t(`karaoke.room.over.${why}.${host ? "body" : "guest"}`, { name })
      : t(`karaoke.room.over.${why}.body`, { name });
  /** the way back, where there is one */
  const again = async () => {
    if (!mine) return;
    setError(null);
    const { open, callAgain } = useRooms.getState();
    const me = { name: mine.name, character: mine.character };
    try {
      await (host ? open(me) : callAgain(me));
    } catch (e) {
      setError(toCommandError(e));
    }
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
            who: mine ? performerOf(mine.id, mine.character, performers) : null,
          },
        }}
      />
      <div className={s.told}>
        <div role="status">
          <h2>{t(`karaoke.room.over.${why}.title`)}</h2>
          <p>{says}</p>
        </div>
        {error && (
          <ErrorNotice
            code={error.code}
            detail={error.detail || undefined}
            actions={fixes(error.code)}
          />
        )}
        <div className={s.actions}>
          {goesOn && (
            <Button variant="primary" onClick={() => void again()}>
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
