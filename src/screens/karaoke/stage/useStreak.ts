import { useState, useSyncExternalStore } from "react";
import type { Singer } from "../singer";
import { NO_STREAK, follow, type Streak } from "./streak";

/** The lines in a row that went well. It hears every notice of ymd, so no line is lost. */
export function useStreak(singer: Singer): Streak {
  const [read] = useState(() => {
    let streak = NO_STREAK;
    return () => {
      const { state } = singer.view;
      // It opens again after a long pause, and goes on where it was.
      if (state) streak = follow(streak, state.score?.last ?? null);
      return streak;
    };
  });
  return useSyncExternalStore(singer.onFrame, read);
}
