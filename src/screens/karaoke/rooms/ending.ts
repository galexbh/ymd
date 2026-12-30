// Why there is no more room, for whoever was in it.
import type { TFunction } from "i18next";
import type { Room, RoomOut } from "../../../ipc/types";
import { hostOf } from "./people";

/** Those that never let somebody in, and that of the server, have screens of their own. */
export type Ending = Exclude<RoomOut, "over" | "refused" | "full" | "limit"> | "closed" | "time";
/** What the clocks of two computers can differ in. */
const SKEW_MS = 30_000;

/** Whoever opened a room, and closed it, is not here to be told. */
export function endingOf({ phase, host, endsAt }: Room, now: number): Ending {
  const why = phase.kind === "out" ? phase.why : "lost";
  if (why === "put_out" || why === "rude" || why === "replaced" || why === "lost") return why;
  return host || (endsAt > 0 && now >= endsAt - SKEW_MS) ? "time" : "closed";
}

export function endingText(t: TFunction, room: Room, why: Ending): { title: string; body: string } {
  const name = hostOf(room)?.name ?? "";
  const body =
    why === "time" || why === "lost"
      ? t(`karaoke.room.over.${why}.${room.host ? "body" : "guest"}`, { name })
      : t(`karaoke.room.over.${why}.body`, { name });
  return { title: t(`karaoke.room.over.${why}.title`), body };
}
