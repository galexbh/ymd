// Who has sung, and who goes next. Each one sings the whole song.
import type { SingScore } from "../../ipc/types";

/** What somebody did, or null if they did not sing it with a microphone. */
export type Take = Pick<SingScore, "points" | "hits" | "best" | "record"> | null;

export interface Ranked extends NonNullable<Take> {
  name: string;
}

/** From the most points; with the same ones, in the order in which they sang. */
export function ranking(cast: string[], takes: Take[]): Ranked[] {
  const all = takes.flatMap((take, i) => (take ? [{ ...take, name: cast[i] }] : []));
  return all.sort((a, b) => b.points - a.points);
}

/** By how many points the first one wins; null when nobody does, and 0 for a tie. */
export function lead(ranked: Ranked[]): number | null {
  return ranked.length < 2 ? null : ranked[0].points - ranked[1].points;
}
