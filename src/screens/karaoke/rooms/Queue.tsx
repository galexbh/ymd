import { useTranslation } from "react-i18next";
import type { RoomTurn } from "../../../ipc/types";
import type { Performer } from "../../../store/characters";
import { formatDuration } from "../../../ui";
import { formatPoints } from "../points";
import { Portrait } from "../stage/Portrait";
import { useSeconds } from "./left";
import s from "./singing.module.css";

/** Those who sing, in their order: who did it, who does it now, and who waits. */
export function Queue({
  turns,
  at,
  begun,
  away,
  me,
  faces,
}: {
  turns: RoomTurn[];
  /** the place of the one who sings; −1 at the end */
  at: number;
  /** they are singing already */
  begun: boolean;
  /** they lost the connection, and are waited for until then */
  away: number | null;
  me: number;
  /** who acts for each one of them */
  faces: Performer[];
}) {
  const { t } = useTranslation();
  const seconds = useSeconds(away);
  const says = ({ who, state, score }: RoomTurn, i: number) => {
    const mine = who === me;
    if (i === at) {
      if (away !== null) return formatDuration(seconds ?? 0);
      if (!begun) return t("karaoke.room.queue.now");
      return t(`karaoke.room.queue.${mine ? "youSing" : "sings"}`);
    }
    if (state === "left") return t("karaoke.room.queue.passed");
    if (score) return formatPoints(score.points);
    return t(`karaoke.room.queue.${mine ? "youWait" : "waits"}`);
  };
  return (
    <ol
      className={s.queue}
      aria-label={t("karaoke.room.queue.label")}
      data-many={turns.length > 4 || undefined}
    >
      {turns.map((turn, i) => (
        <li
          key={turn.who}
          data-now={i === at || undefined}
          aria-current={i === at || undefined}
          title={`${turn.name}: ${says(turn, i)}`}
        >
          <span className={s.face}>
            <Portrait character={faces[i]} size={26} />
          </span>
          <span className={s.queueText}>
            <b>{turn.who === me ? t("karaoke.room.queue.you") : turn.name}</b>
            <span>{says(turn, i)}</span>
          </span>
        </li>
      ))}
    </ol>
  );
}
