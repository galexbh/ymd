// The window where the stage is chosen: the ones that there are, and none at all.
import { useId } from "react";
import { Check } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useSinging } from "../../../store/singing";
import { VENUES, type Venue } from "../../../store/venues";
import { Button, Dialog, Icon, cx } from "../../../ui";
import { useLooked } from "../characters/looks";
import c from "../characters/characters.module.css";
import { useVenue, useVenueName } from "./chosen";
import { VenuePicture } from "./VenuePicture";
import s from "./venues.module.css";

export function VenuesDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const about = useId();
  const called = useVenueName();
  const { stage, choose } = useSinging();
  const now = useVenue();
  return (
    <Dialog
      open
      onClose={onClose}
      className={c.window}
      title={t("karaoke.venues.title")}
      footer={
        <Button variant="primary" onClick={onClose}>
          {t("karaoke.characters.done")}
        </Button>
      }
    >
      <p id={about} className={c.about}>
        {t("karaoke.venues.about")}
      </p>
      <div role="radiogroup" aria-labelledby={about} className={s.grid}>
        {VENUES.map((venue) => (
          <Choice
            key={venue.id}
            venue={venue}
            name={called(venue)}
            note={t("karaoke.characters.included")}
            chosen={stage && venue === now}
            onChoose={() => choose({ stage: true, venue: venue.id })}
          />
        ))}
        {/* The stage that there was is still the one to come back to. */}
        <Choice
          venue={null}
          name={t("karaoke.venues.none")}
          note={t("karaoke.venues.noneHint")}
          chosen={!stage}
          onChoose={() => choose({ stage: false })}
        />
      </div>
    </Dialog>
  );
}

function Choice({
  venue,
  name,
  note,
  chosen,
  onChoose,
}: {
  /** null to sing without one */
  venue: Venue | null;
  name: string;
  note: string;
  chosen: boolean;
  onChoose: () => void;
}) {
  const own = useId();
  const [looked, watch] = useLooked();
  return (
    <div className={cx("card", c.card)} data-chosen={chosen || undefined} {...watch}>
      <label className={c.choice} title={`${name} · ${note}`}>
        <input
          type="radio"
          name="venue"
          className={c.radio}
          checked={chosen}
          data-autofocus={chosen || undefined}
          aria-labelledby={`${own}-name`}
          aria-describedby={`${own}-note`}
          onChange={onChoose}
        />
        <span className={s.view}>
          {venue ? <VenuePicture venue={venue} looked={looked} /> : <Bare />}
          {chosen && (
            <span className={c.check}>
              <Icon icon={Check} size={14} />
            </span>
          )}
        </span>
        <span id={`${own}-name`} className={c.name}>
          {name}
        </span>
        <span id={`${own}-note`} className={c.note}>
          {note}
        </span>
      </label>
    </div>
  );
}

/** Nothing but a line of lyrics and some notes. */
const Bare = () => (
  <span className={s.bare} aria-hidden="true">
    <i />
    <i />
    <i />
  </span>
);
