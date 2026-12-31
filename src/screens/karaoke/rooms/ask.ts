// What is asked of a room is not waited for: how it goes comes with the room itself. Only what could
// not be done is told.
import { useCallback } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { toCommandError } from "../../../ipc/commands";
import type { ErrorCode } from "../../../ipc/types";
import { useNav } from "../../../store/nav";
import { useRooms } from "../../../store/rooms";
import { useToasts } from "../../../ui";

/** What it says goes away by itself: whoever reads it can try again. */
const TOLD_MS = 8000;
/** the last one that was told */
let told: number | null = null;

/** Where nobody knows why, what ymd says is of a download, and here there is none. */
export const troubleText = (t: TFunction, code: ErrorCode): { title: string; body: string } =>
  code === "unknown"
    ? { title: t("karaoke.room.trouble.title"), body: t("karaoke.room.trouble.body") }
    : { title: t(`error.${code}.title`), body: t(`error.${code}.action`) };

/** Something else is asked for, and what was told of the one before is of no more use. */
export function settle(): void {
  if (told !== null) useToasts.getState().dismiss(told);
  told = null;
}

/** One at a time: the last one is what matters. */
export function tell(text: { title: string; body: string }): void {
  settle();
  told = useToasts.getState().push({ tone: "error", timeout: TOLD_MS, ...text });
}

export const complain = (t: TFunction, e: unknown): void =>
  tell(troubleText(t, toCommandError(e).code));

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
  return useCallback(
    (order) => {
      settle();
      void order.catch((e: unknown) => complain(t, e));
    },
    [t],
  );
}
