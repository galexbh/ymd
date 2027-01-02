import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { CommandError, JobError } from "../../ipc/types";
import { ErrorNotice } from "../../ui";
import { useSoundCheck } from "./check";
import s from "./before.module.css";

type State = "opening" | "open" | "heard" | "closed" | CommandError | JobError;

/** How loud a microphone hears, for as long as it is on the screen. It moves thirty times a second,
 * so it is drawn on the page and not through React. */
export function MicLevel({
  microphone,
  clean,
  on,
  onRetry,
}: {
  microphone: string | null;
  /** without its noise, as it is going to be heard in the song */
  clean: boolean;
  on: boolean;
  /** the button that was pressed is going away */
  onRetry: () => void;
}) {
  const { t } = useTranslation();
  const [state, setState] = useState<State>("opening");
  const [attempt, setAttempt] = useState(0);
  const meter = useRef<HTMLDivElement>(null);
  const draw = (level: number) => {
    meter.current?.style.setProperty("--level", level.toFixed(3));
    meter.current?.setAttribute("aria-valuenow", String(Math.round(level * 100)));
  };
  useSoundCheck(
    { kind: "level", microphone, clean, on, attempt },
    {
      hear: ({ phase, level, heard, error }) => {
        draw(level);
        if (phase === "error") setState(error ?? { code: "microphone_failed", detail: "" });
        else if (phase === "ended") setState("closed");
        else if (phase === "opening") setState("opening");
        else setState(heard ? "heard" : "open");
      },
      fail: setState,
      hide: () => {
        draw(0);
        setState("opening");
      },
    },
  );
  const again = () => {
    onRetry();
    setState("opening");
    setAttempt((n) => n + 1);
  };
  if (typeof state === "object") {
    return (
      <ErrorNotice
        code={state.code}
        detail={state.detail || undefined}
        actions={[{ label: t("karaoke.before.retry"), primary: true, onClick: again }]}
      />
    );
  }
  const says = { opening: "opening", open: "say", heard: "heard", closed: "closed" } as const;
  return (
    <>
      <div
        ref={meter}
        className={s.meter}
        role="meter"
        aria-label={t("karaoke.before.level")}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={0}
        data-testid="mic-level"
      />
      <p className={s.hint} role="status">
        {t(`karaoke.before.${says[state]}`)}{" "}
        {state === "closed" && (
          <button type="button" className={s.link} onClick={again}>
            {t("karaoke.before.retry")}
          </button>
        )}
      </p>
    </>
  );
}
