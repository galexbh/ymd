// What is asked of a room is not waited for: how it goes comes with the room itself. Only what could
// not be done is told.
import { useCallback } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { toCommandError } from "../../../ipc/commands";
import { useNav } from "../../../store/nav";
import { useRooms } from "../../../store/rooms";
import { useToasts } from "../../../ui";

export function complain(t: TFunction, e: unknown): void {
  const { code } = toCommandError(e);
  const [title, body] = [t(`error.${code}.title`), t(`error.${code}.action`)];
  useToasts.getState().push({ tone: "error", title, body });
}

/** Back to Karaoke, without the room. The one of whoever opened it is over for everybody. */
export function leaveRoom(): void {
  useNav.getState().navigate("karaoke");
  // The window does not wait for the server, and it does not matter if it can't be told.
  void useRooms
    .getState()
    .leave()
    .catch(() => {});
}

export function useAsk(): (order: Promise<unknown>) => void {
  const { t } = useTranslation();
  return useCallback((order) => void order.catch((e: unknown) => complain(t, e)), [t]);
}
