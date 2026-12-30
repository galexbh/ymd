// How a room says names and times.
import type { TFunction } from "i18next";
import { currentLocale } from "../../../i18n";
import type { RoomPerson } from "../../../ipc/types";
import { formatDuration, formatPercent } from "../../../ui";

/** It is newer than what the types of the project know. */
type Lists = { ListFormat: new (locale: string) => { format: (names: string[]) => string } };

/** «Ana, Luis y Sam». */
export const listed = (names: string[]): string =>
  new (Intl as unknown as Lists).ListFormat(currentLocale()).format(names);

export const clock = (ms: number) => formatDuration(Math.round(ms / 1000));

/** yt-dlp does not write these two as they do. */
const SITES: Record<string, string> = { Youtube: "YouTube", Soundcloud: "SoundCloud" };
export const siteName = (site: string) => SITES[site] ?? site;

/** What is left of the room, as people say it. */
export function leftText(t: TFunction, minutes: number): string {
  const [hours, rest] = [Math.floor(minutes / 60), minutes % 60];
  if (hours === 0) return t("karaoke.room.left.minutes", { count: rest });
  if (rest === 0) return t("karaoke.room.left.hours", { count: hours });
  return t("karaoke.room.left.both", { hours, minutes: rest });
}

/** What `missingText` says with a number that does not stop changing, without it. */
export function missingAloud(t: TFunction, [one, ...more]: RoomPerson[]): string | null {
  if (!one || more.length > 0) return null;
  const { name, copy, awayUntil } = one;
  if (awayUntil !== null) return t("karaoke.room.sing.gone", { name });
  const goes = copy.kind === "preparing" && copy.progress !== null;
  return goes ? t("karaoke.room.desk.preparing", { name }) : null;
}

/** Who is needed yet, and why. */
export function missingText(t: TFunction, missing: RoomPerson[], away: number | null): string {
  const [{ name, copy, awayUntil }, ...more] = missing;
  if (more.length > 0) {
    return t("karaoke.room.desk.many", { names: listed(missing.map((one) => one.name)) });
  }
  if (awayUntil !== null) {
    return t("karaoke.room.desk.away", { name, time: formatDuration(away ?? 0) });
  }
  if (copy.kind === "preparing" && copy.progress !== null) {
    const percent = formatPercent(copy.progress, currentLocale());
    return t("karaoke.room.desk.progress", { name, percent });
  }
  // Whoever is ready is not missing.
  return t(`karaoke.room.desk.${copy.kind === "ready" ? "checking" : copy.kind}`, { name });
}
