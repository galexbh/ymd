import { currentLocale } from "../../i18n";

/** 8169 as «8 169» in Spanish, where a comma or a point could be read as decimals, and as «8,169» in
 * English. */
export function formatPoints(points: number): string {
  const text = Math.round(points).toLocaleString("en");
  return currentLocale() === "es" ? text.replace(",", "\u202f") : text;
}
