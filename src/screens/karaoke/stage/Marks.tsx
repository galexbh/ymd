import { Star } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Icon } from "../../../ui";
import { BLOOM_AT, STARS, starsOf } from "./streak";
import s from "./stage.module.css";

/** From none to five, by the points. */
export function Stars({ points, size = 18 }: { points: number; size?: number }) {
  const { t } = useTranslation();
  const count = starsOf(points);
  return (
    <span
      className={s.stars}
      role="img"
      aria-label={t("karaoke.show.stars", { count, total: STARS.length })}
    >
      {STARS.map((needed, i) => (
        <span key={needed} data-on={i < count || undefined}>
          <Icon icon={Star} size={size} />
        </span>
      ))}
    </span>
  );
}

const PETALS = [0, 72, 144, 216, 288];

/** The flower of the stage: it is not one of the icons of the app. */
const Flower = () => (
  <svg viewBox="-12 -12 24 24" aria-hidden="true">
    {PETALS.map((turn) => (
      <ellipse key={turn} cy={-6.6} rx={4.5} ry={5.2} transform={`rotate(${turn})`} />
    ))}
    <circle r={3} />
  </svg>
);

/** A flower for each line in a row that went well, until the stage blooms. */
export function Flowers({ count }: { count: number }) {
  const { t } = useTranslation();
  return (
    <span className={s.streak} role="img" aria-label={t("karaoke.show.streak", { count })}>
      {Array.from({ length: BLOOM_AT }, (_, i) => (
        <span key={i} data-on={i < count || undefined}>
          <Flower />
        </span>
      ))}
      <span className={s.times}>{count}</span>
    </span>
  );
}
