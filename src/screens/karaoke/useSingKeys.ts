import { useEffect } from "react";
import type { Singer } from "./singer";

/** What has the focus and does something of its own with Space. A volume does not: whoever just
 * moved it still stops the song with it. */
const USES_SPACE = "button, input:not([type=range]), select, textarea, [role=dialog], dialog";

/** The keyboard while somebody sings, alone or in a room: Space stops the song and goes on with it,
 * Escape leaves, and what is of the whole screen is asked first. */
export function useSingKeys({
  player,
  phase,
  sings,
  isOfScreen,
  onEscape,
}: {
  player: Pick<Singer, "countIn" | "pause">;
  phase: string;
  /** the song is of whoever has this keyboard */
  sings: boolean;
  isOfScreen: (e: KeyboardEvent) => boolean;
  onEscape: () => void;
}) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey) return;
      if (isOfScreen(e)) return;
      if (e.key === "Escape") {
        e.preventDefault();
        onEscape();
      }
      if (e.key !== " " || !sings || (e.target as Element).closest?.(USES_SPACE)) return;
      e.preventDefault();
      if (e.repeat) return;
      if (phase === "paused") player.countIn();
      else if (phase === "playing" || phase === "counting") player.pause();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
}
