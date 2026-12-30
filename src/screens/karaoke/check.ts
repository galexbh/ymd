// A microphone that is being tried, for the screen that is open: how loud somebody is heard, or how
// late. As with a song, it is told that somebody is still there only while the window can be seen,
// and it closes when nobody looks.
import { useEffect, useEffectEvent } from "react";
import { api, toCommandError } from "../../ipc/commands";
import { events } from "../../ipc/events";
import type { CommandError, SoundCheck, SoundCheckKind } from "../../ipc/types";
import { forgetRested } from "../../store/roomStage";
import { ALIVE_MS } from "./singer";

/** Opens one, and tells how it goes. Returns what closes it. */
function tryOut(
  kind: SoundCheckKind,
  microphone: string | null,
  hear: (check: SoundCheck) => void,
  fail: (error: CommandError) => void,
): () => void {
  let gone = false;
  let runId: string | null = null;
  let deaf = () => {};
  /** what came before the answer that says which one it is, by run */
  const early = new Map<string, SoundCheck>();
  const beat = setInterval(() => {
    if (runId) void api.karaokeOrder(runId, { do: "alive" }).catch(() => {});
  }, ALIVE_MS);
  const receive = (check: SoundCheck) => {
    if (gone) return;
    if (runId === null) early.set(check.runId, check);
    else if (check.runId === runId) {
      if (check.phase === "ended" || check.phase === "error") clearInterval(beat);
      hear(check);
    }
  };
  const stop = (id: string) => void api.karaokeOrder(id, { do: "stop" }).catch(() => {});
  void (async () => {
    try {
      deaf = await events.onKaraokeCheck(receive);
      if (gone) return deaf();
      forgetRested();
      const check = await api.karaokeCheck({ kind, microphone });
      if (gone) return stop(check.runId);
      runId = check.runId;
      receive(early.get(runId) ?? check);
      early.clear();
    } catch (e) {
      clearInterval(beat);
      if (!gone) fail(toCommandError(e));
    }
  })();
  return () => {
    gone = true;
    clearInterval(beat);
    deaf();
    if (runId) stop(runId);
  };
}

/**
 * Keeps one open for as long as the screen is there and the window can be seen. With `on` false
 * there is none. Another \`attempt\` opens it again. When the window comes back, only a level starts
 * by itself: nobody expects tones.
 */
export function useSoundCheck(
  {
    kind,
    microphone,
    on,
    attempt,
  }: {
    kind: SoundCheckKind;
    microphone: string | null;
    on: boolean;
    attempt: number;
  },
  tell: {
    hear: (check: SoundCheck) => void;
    fail: (error: CommandError) => void;
    hide: () => void;
  },
) {
  const hear = useEffectEvent(tell.hear);
  const fail = useEffectEvent(tell.fail);
  const hide = useEffectEvent(tell.hide);
  useEffect(() => {
    if (!on) return;
    let close: (() => void) | null = null;
    const follow = () => {
      if (!document.hidden) {
        close ??= tryOut(
          kind,
          microphone,
          (check) => hear(check),
          (error) => fail(error),
        );
      } else if (close) {
        close();
        close = kind === "level" ? null : () => {};
        hide();
      }
    };
    follow();
    document.addEventListener("visibilitychange", follow);
    return () => {
      document.removeEventListener("visibilitychange", follow);
      close?.();
    };
  }, [kind, microphone, on, attempt]);
}
