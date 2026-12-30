// Why somebody is still outside of a room, as they are told.
import type { TFunction } from "i18next";
import type { ErrorCode, RoomOut } from "../../../../ipc/types";

export type Refusal = "refused" | "full" | "gone" | "unreachable" | "lost" | "failed";

const BY_ROOM: Partial<Record<RoomOut, Refusal>> = {
  refused: "refused",
  full: "full",
  over: "gone",
  lost: "lost",
};
const BY_ERROR: Partial<Record<ErrorCode, Refusal>> = {
  room_not_found: "gone",
  room_invitation: "gone",
  room_unreachable: "unreachable",
};

export const refusalOf = (why: RoomOut): Refusal => BY_ROOM[why] ?? "failed";
export const refusalBy = (code: ErrorCode): Refusal => BY_ERROR[code] ?? "failed";

export function refusalText(t: TFunction, why: Refusal): { title: string; body: string } {
  const code = { gone: "room_not_found", unreachable: "room_unreachable" } as const;
  return why === "gone" || why === "unreachable"
    ? { title: t(`error.${code[why]}.title`), body: t(`error.${code[why]}.action`) }
    : { title: t(`karaoke.online.door.${why}`), body: t(`karaoke.online.door.${why}Hint`) };
}
