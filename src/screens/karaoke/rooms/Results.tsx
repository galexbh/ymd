import { useId } from "react";
import { useTranslation } from "react-i18next";
import type { Performer } from "../../../store/characters";
import { Button, cx } from "../../../ui";
import { formatPoints } from "../points";
import { lead, type Ranked } from "../ranking";
import { Sheet } from "../Sheet";
import { Stars } from "../stage/Marks";
import { Portrait } from "../stage/Portrait";
import k from "../sing.module.css";
import s from "./singing.module.css";

/** With more than these the list may not fit, and it has to be reached to move it. */
const FIT = 4;

/** What each one did, once nobody is left. Whoever opened the room chooses what comes next. */
export function RoomResults({
  ranked,
  mine,
  faces,
  host,
  owner,
  onAnother,
  onAgain,
  onBack,
}: {
  ranked: Ranked[];
  /** the place of the own turn in the table, or −1 */
  mine: number;
  /** who acts for each one, by their place in the table */
  faces: Performer[];
  host: boolean;
  /** who opened it */
  owner: string;
  onAnother: () => void;
  onAgain: () => void;
  onBack: () => void;
}) {
  const { t } = useTranslation();
  const by = lead(ranked);
  const about = useId();
  const [first] = ranked;
  const wins = () => {
    if (by === 0) return t("karaoke.results.tie");
    const points = formatPoints(by ?? 0);
    return first.seat === mine
      ? t("karaoke.room.results.youWin", { points })
      : t("karaoke.results.wins", { name: first.name, points });
  };
  return (
    <Sheet title={t("karaoke.results.title")} about={`${about}-wins ${about}`}>
      {by !== null && (
        <p id={`${about}-wins`} className={k.wins}>
          {wins()}
        </p>
      )}
      <ol
        id={about}
        className={cx(k.results, s.table)}
        tabIndex={ranked.length > FIT ? 0 : undefined}
      >
        {ranked.map((one) => (
          <li key={one.seat} value={one.place}>
            <span className={s.place}>{one.place}</span>
            <span className={s.face}>
              <Portrait character={faces[one.seat]} size={30} />
            </span>
            <span className={k.singer}>
              <b>{one.name}</b>
              {one.seat === mine && <span className={s.you}>{t("karaoke.room.line.you")}</span>}
              <Stars points={one.points} size={14} />
            </span>
            <span className={k.total}>{formatPoints(one.points)}</span>
          </li>
        ))}
      </ol>
      {host ? (
        <div className={k.answers}>
          <Button data-autofocus variant="primary" onClick={onAnother}>
            {t("karaoke.room.results.another")}
          </Button>
          <Button onClick={onAgain}>{t("karaoke.room.results.again")}</Button>
          <Button variant="ghost" onClick={onBack}>
            {t("karaoke.room.results.toRoom")}
          </Button>
        </div>
      ) : (
        <>
          <p>{t("karaoke.room.results.next", { name: owner })}</p>
          <div className={k.answers}>
            <Button data-autofocus onClick={onBack}>
              {t("karaoke.room.results.toRoom")}
            </Button>
          </div>
        </>
      )}
    </Sheet>
  );
}
