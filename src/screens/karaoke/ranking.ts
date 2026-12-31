// Who has sung, and who goes next. Each one sings the whole song.
import type { SingScore } from "../../ipc/types";

/** What somebody did, or null if they did not sing it with a microphone. */
export type Take = Pick<SingScore, "points" | "hits" | "best" | "record"> | null;

export interface Ranked extends NonNullable<Take> {
  name: string;
  /** their place among those who sing */
  seat: number;
  /** from 1; those with the same points share it, and the next one goes after all of them */
  place: number;
}

/** From the most points; with the same ones, in the order in which they sang. */
export function ranking(cast: string[], takes: Take[]): Ranked[] {
  const all = takes.flatMap((take, i) => (take ? [{ ...take, name: cast[i], seat: i }] : []));
  const better = (points: number) => all.filter((one) => one.points > points).length;
  return all
    .map((one) => ({ ...one, place: 1 + better(one.points) }))
    .sort((a, b) => a.place - b.place);
}

/** Whoever won, or everybody who shares the first place. */
export const firstOf = (ranked: Ranked[]): Ranked[] => ranked.filter(({ place }) => place === 1);

/** By how many points the first one wins; null when nobody does, and 0 for a tie. */
export function lead(ranked: Ranked[]): number | null {
  return ranked.length < 2 ? null : ranked[0].points - ranked[1].points;
}
