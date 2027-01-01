// The window where the stage is chosen.
import { useEffect, useMemo } from "react";
import { ImageOff } from "lucide-react";
import { useTranslation } from "react-i18next";
import { api } from "../../../ipc/commands";
import { TRIED, type VenueFault, type VenuePiece } from "../../../ipc/types";
import { useSinging } from "../../../store/singing";
import { VENUES, forgetSeen, smallOf, useVenues } from "../../../store/venues";
import { Icon, cx } from "../../../ui";
import type { Kind, PictureProps } from "../shelf/kind";
import { Frame } from "../shelf/parts";
import { ShelfDialog } from "../shelf/ShelfDialog";
import { Trying } from "../shelf/Trying";
import { Choice } from "../shelf/Yours";
import { nameOf, useVenue } from "./chosen";
import { VenuePicture } from "./VenuePicture";
import s from "./venues.module.css";

const KIND: Kind = {
  name: "venues",
  use: useVenues,
  included: VENUES.map((one) => ({ id: one.id, name: (t) => nameOf(t, one) })),
  template: api.karaokeVenueTemplate,
  send: api.karaokeVenueSend,
  report: api.karaokeVenueReport,
  Picture,
  Trying: TryingVenue,
  fault: (t, trial) => {
    const fault = trial.fault as VenueFault;
    const piece = t(`karaoke.venues.piece.${(trial.piece as VenuePiece) ?? "some"}`);
    const Piece = piece.charAt(0).toLocaleUpperCase() + piece.slice(1);
    return {
      title: t(`karaoke.venues.fault.${fault}.title`, { piece, Piece }),
      body: t(`karaoke.venues.fault.${fault}.body`),
    };
  },
  look: { grid: s.grid, one: s.one, empty: cx(s.view, s.large) },
};

/** What is chosen to sing without a stage. */
const NOWHERE = "";

export function VenuesDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const { stage, choose } = useSinging();
  const now = useVenue();
  useEffect(() => () => forgetSeen(useSinging.getState().venue), []);
  return (
    <ShelfDialog
      kind={KIND}
      about={t("karaoke.venues.about")}
      chosen={stage ? now.id : NOWHERE}
      onChoose={(id) => choose({ stage: true, venue: id })}
      onClose={onClose}
    >
      {/* The stage that there was is still the one to come back to. */}
      <Choice
        name={t("karaoke.venues.none")}
        note={t("karaoke.venues.noneHint")}
        chosen={!stage}
        picture={() => (
          <Frame className={s.view} chosen={!stage}>
            <Bare />
          </Frame>
        )}
        onChoose={() => choose({ stage: false })}
      />
    </ShelfDialog>
  );
}

/** A stage, put together in small. */
function Picture({ id, from = "here", chosen, looked, large = false }: PictureProps) {
  const here = useVenues((st) => st.usable.find((one) => one.id === id));
  const there = useVenues((st) => st.gallery?.find(({ one }) => one.id === id)?.one);
  const art = useMemo(() => {
    if (here && from === "here") return here.art;
    return there && (() => smallOf(there));
  }, [here, there, from]);
  return (
    <Frame className={cx(s.view, large && s.large)} chosen={chosen}>
      {art ? <VenuePicture art={art} looked={looked} /> : <Icon icon={ImageOff} size={28} />}
    </Frame>
  );
}

/** The first one who sings does it on the stage of the folder. */
function TryingVenue({ still }: { still: boolean }) {
  const first = useSinging((st) => st.characters[0] ?? null);
  const cast = useMemo(() => [first], [first]);
  return <Trying still={still} cast={cast} venue={TRIED} />;
}

/** Nothing but a line of lyrics and some notes. */
const Bare = () => (
  <span className={s.bare} aria-hidden="true">
    <i />
    <i />
    <i />
  </span>
);
