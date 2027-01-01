// The stage where they sing: the one that was chosen or, if it is not there, the theater of paper.
import { useTranslation } from "react-i18next";
import { useSinging } from "../../../store/singing";
import { THEATER, VENUES, type Venue } from "../../../store/venues";

export function useVenue(): Venue {
  const chosen = useSinging((st) => st.venue);
  return VENUES.find((one) => one.id === chosen) ?? THEATER;
}

/** What a stage is called, in the language of ymd. */
export function useVenueName(): (venue: Venue) => string {
  const { t } = useTranslation();
  return ({ id }) => t(`karaoke.venues.included.${id as "theater" | "patio" | "terrace"}`);
}
