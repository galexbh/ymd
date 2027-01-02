import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { CommandError, JobError } from "../../ipc/types";
import { useSinging } from "../../store/singing";
import { Button, Dialog, ErrorNotice, ProgressBar } from "../../ui";
import { useSoundCheck } from "./check";
import s from "./before.module.css";

const UNSAID: CommandError = { code: "karaoke_failed", detail: "" };

/** Plays some tones and looks for them in the microphone, to know how late a voice comes. */
export function DelayDialog({
  microphone,
  onClose,
}: {
  microphone: string | null;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [working, setWorking] = useState(false);
  const [progress, setProgress] = useState(0);
  const [found, setFound] = useState<number | null>(null);
  const [error, setError] = useState<CommandError | JobError | null>(null);
  const [attempt, setAttempt] = useState(0);
  const stop = (why: CommandError | JobError | null) => {
    setWorking(false);
    setError(why);
  };
  useSoundCheck(
    { kind: "delay", microphone, clean: false, on: working, attempt },
    {
      hear: (check) => {
        setProgress(check.progress);
        if (check.phase === "error") stop(check.error ?? UNSAID);
        if (check.phase !== "ended") return;
        stop(null);
        if (check.delay === null) return;
        useSinging.getState().setDelay(check.delay);
        setFound(check.delay);
      },
      fail: stop,
      hide: () => stop(null),
    },
  );
  const start = () => {
    setError(null);
    setFound(null);
    setProgress(0);
    setAttempt((n) => n + 1);
    setWorking(true);
  };
  const tried = found !== null || error !== null;
  return (
    <Dialog
      open
      onClose={onClose}
      title={t("karaoke.delay.title")}
      footer={
        <>
          <Button variant={found === null ? "ghost" : "primary"} onClick={onClose}>
            {found === null ? t("common.cancel") : t("karaoke.delay.close")}
          </Button>
          <Button
            data-autofocus
            variant={found === null ? "primary" : "secondary"}
            loading={working}
            onClick={start}
          >
            {tried ? t("karaoke.delay.again") : t("karaoke.delay.start")}
          </Button>
        </>
      }
    >
      <p>{t("karaoke.delay.about")}</p>
      <p className={s.hint}>{t("karaoke.delay.headphones")}</p>
      {working && <ProgressBar fraction={progress} label={t("karaoke.delay.working")} />}
      {found !== null && (
        <p className={s.found} role="status">
          {t("karaoke.delay.done", { ms: found })}
        </p>
      )}
      {error && <ErrorNotice code={error.code} detail={error.detail || undefined} />}
    </Dialog>
  );
}
