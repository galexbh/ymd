import { useId } from "react";
import { useTranslation } from "react-i18next";
import type { LyricLine, SingDifficulty, SongMark } from "../../ipc/types";
import { Button } from "../../ui";
import { formatPoints } from "./points";
import { Sheet } from "./Sheet";
import { lead, ranking, type Take } from "./ranking";
import { Stars } from "./stage/Marks";
import s from "./sing.module.css";

/** Between one and the next. */
export function NextTurn({
  name,
  before,
  onStart,
  onSkip,
}: {
  name: string;
  /** who has just sung, and what they did: null if it was without a microphone */
  before: { name: string; take: Take };
  onStart: () => void;
  onSkip: () => void;
}) {
  const { t } = useTranslation();
  const { take } = before;
  const about = useId();
  return (
    <Sheet title={t("karaoke.turn.title", { name })} about={about}>
      {take && (
        <p id={about}>
          {t("karaoke.turn.did", {
            name: before.name,
            points: formatPoints(take.points),
            hits: take.hits,
          })}
        </p>
      )}
      <div className={s.answers}>
        <Button data-autofocus variant="primary" onClick={onStart}>
          {t("karaoke.turn.start")}
        </Button>
        <Button onClick={onSkip}>{t("karaoke.turn.skip")}</Button>
      </div>
    </Sheet>
  );
}

/** What each one did, once nobody is left. */
export function Results({
  cast,
  takes,
  lines,
  difficulty,
  mark,
  onAgain,
  onLeave,
}: {
  cast: string[];
  takes: Take[];
  lines: LyricLine[];
  difficulty: SingDifficulty;
  /** the best one of the song in this difficulty */
  mark: SongMark | undefined;
  onAgain: () => void;
  onLeave: () => void;
}) {
  const { t } = useTranslation();
  const ranked = ranking(cast, takes);
  const by = lead(ranked);
  const about = useId();
  // A song can be beaten twice in a row, and only the last one stays.
  const record = ranked.find((one) => one.record);
  return (
    <Sheet title={t("karaoke.results.title")} about={`${about}-wins ${about}`}>
      {by !== null && (
        <p id={`${about}-wins`} className={s.wins}>
          {by === 0
            ? t("karaoke.results.tie")
            : t("karaoke.results.wins", { name: ranked[0].name, points: formatPoints(by) })}
        </p>
      )}
      <ol id={about} className={s.results}>
        {ranked.map((one) => {
          const best = one.best === null ? undefined : lines[one.best];
          return (
            <li key={one.seat} value={one.place}>
              <span className={s.singer}>
                <b>{one.name}</b>
                <Stars points={one.points} size={14} />
              </span>
              <span className={s.total}>{formatPoints(one.points)}</span>
              <span className={s.how}>
                {t("karaoke.results.hits", { hits: one.hits })}{" "}
                {best &&
                  t("karaoke.results.best", {
                    line: best.words.map((word) => word.text).join(" "),
                  })}
              </span>
              {one === record && <span className={s.record}>{t("karaoke.results.record")}</span>}
            </li>
          );
        })}
      </ol>
      {!record && mark && (
        <p>
          {t("karaoke.results.mark", {
            difficulty: t(`karaoke.before.${difficulty}`),
            points: formatPoints(mark.points),
            name: mark.name,
          })}
        </p>
      )}
      <div className={s.answers}>
        <Button data-autofocus variant="primary" onClick={onAgain}>
          {t("karaoke.screen.once")}
        </Button>
        <Button onClick={onLeave}>{t("karaoke.screen.other")}</Button>
      </div>
    </Sheet>
  );
}
