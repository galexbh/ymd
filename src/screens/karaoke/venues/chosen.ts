// The stage where they sing: the one that was chosen or, if it is not there or can't be read, the
// theater of paper.
import { useEffect } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { useSinging } from "../../../store/singing";
import { THEATER, useVenues, type Venue } from "../../../store/venues";

/** The one that was chosen or, with an `id`, that one. */
export function useVenue(id?: string): Venue {
  const chosen = useSinging((st) => st.venue);
  const venues = useVenues((st) => st.usable);
  useEffect(() => void useVenues.getState().load(), []);
  return venues.find((one) => one.id === (id ?? chosen)) ?? THEATER;
}

/** What a stage is called: those of ymd, in its language. */
export const nameOf = (t: TFunction, { id, name }: Venue): string =>
  name ?? t(`karaoke.venues.included.${id as "theater" | "patio" | "terrace"}`);

export function useVenueName(): (venue: Venue) => string {
  const { t } = useTranslation();
  return (venue) => nameOf(t, venue);
}
