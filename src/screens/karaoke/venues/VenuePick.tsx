import { ImageOff } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useSinging } from "../../../store/singing";
import { Icon } from "../../../ui";
import { useVenue, useVenueName } from "./chosen";
import { VenuePicture } from "./VenuePicture";
import s from "./venues.module.css";

/** The stage that is chosen. Pressing it is to choose another one. */
export function VenuePick({ onPick }: { onPick: () => void }) {
  const { t } = useTranslation();
  const on = useSinging((st) => st.stage);
  const venue = useVenue();
  const called = useVenueName();
  const name = on ? called(venue) : t("karaoke.venues.none");
  return (
    <div className={s.field}>
      <h2 className={s.label}>{t("karaoke.venues.one")}</h2>
      <button
        type="button"
        className={s.pick}
        aria-label={t("karaoke.venues.change", { name })}
        aria-haspopup="dialog"
        onClick={onPick}
      >
        <span className={s.small}>
          {on ? <VenuePicture key={venue.id} venue={venue} /> : <Icon icon={ImageOff} size={20} />}
        </span>
        <span className={s.name}>{name}</span>
        <span className={s.other}>{t("karaoke.venues.other")}</span>
      </button>
    </div>
  );
}
