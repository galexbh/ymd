// The time that is left, told as people say it. It wakes up only when it is going to say something
// else.
import { useCallback, useSyncExternalStore } from "react";

const SECOND = 1000;
const MINUTE = 60 * SECOND;
/** With this little left, it stands out. */
export const SOON_MINUTES = 10;

/** Whole parts of `unit` that are left, counting the one that began. */
export const partsOf = (ms: number, unit: number) => Math.max(0, Math.ceil(ms / unit));
/** Until there is one less. */
export const nextChange = (ms: number, unit: number) => ((ms - 1) % unit) + 1;

/** What is left until then; null without a time, and 0 once it is over. */
function useParts(until: number | null, unit: number): number | null {
  const wait = useCallback(
    (changed: () => void) => {
      let timer: ReturnType<typeof setTimeout> | undefined;
      const next = () => {
        const left = (until ?? 0) - Date.now();
        if (left <= 0) return;
        timer = setTimeout(
          () => {
            changed();
            next();
          },
          nextChange(left, unit),
        );
      };
      next();
      return () => clearTimeout(timer);
    },
    [until, unit],
  );
  return useSyncExternalStore(wait, () =>
    until === null ? null : partsOf(until - Date.now(), unit),
  );
}

/** Minutes; `endsAt` is 0 until it is known. */
export const useMinutes = (endsAt: number) => useParts(endsAt || null, MINUTE);
/** Seconds, for a place that waits. */
export const useSeconds = (until: number | null) => useParts(until, SECOND);
