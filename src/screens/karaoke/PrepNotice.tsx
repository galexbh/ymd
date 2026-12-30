import { useTranslation } from "react-i18next";
import { currentLocale } from "../../i18n";
import type { KaraokePrep } from "../../ipc/types";
import { depById, isInstalling, isPresent, useDeps } from "../../store/deps";
import { isMissing, needsOf, useKaraoke } from "../../store/karaoke";
import { ErrorNotice, formatBytes } from "../../ui";
import { AddonNotice } from "../catalog/Notices";
import { useErrorFixes } from "../shared/errorFixes";

interface Props {
  run: KaraokePrep;
  /** the page of the song, for the errors of the site */
  url?: string;
  onChooseLyrics: () => void;
  /** Moves the focus, since answering takes this notice away. */
  backToRow: () => void;
}

/** A song that could not be prepared: what happened and what to do. */
export function PrepNotice({ run, url, onChooseLyrics, backToRow }: Props) {
  const { t } = useTranslation();
  const fixes = useErrorFixes();
  const request = useKaraoke((st) => st.asked[run.itemId]);
  const { prepare, cancel, installAndRetry, giveUp } = useKaraoke.getState();
  const waiting = useKaraoke((st) => st.waiting[run.itemId] === run.runId);
  const needs = needsOf(run);
  const ready = useDeps((st) => needs.every((id) => isPresent(depById(st.report, id))));
  // Of those that can be missing, the one that has something to say.
  const id = useDeps(
    (st) =>
      needs.find((one) => isInstalling(st.progress[one])) ??
      needs.find((one) => st.errors[one]) ??
      needs.find((one) => !isPresent(depById(st.report, one))) ??
      "karaoke",
  );
  if (!run.error) return null;
  const { code, detail } = run.error;
  const useOther = code === "no_lyrics" || code === "no_voice" || code === "lyrics_too_long";
  const dismiss = () => {
    backToRow();
    void cancel(run.runId);
  };
  const choose = () => {
    // The dialog gives the focus back to where it was.
    backToRow();
    onChooseLyrics();
  };
  // Without the lyrics it was asked for with, they are asked for again.
  const retry = () => (request ? void prepare(request).catch(() => {}) : onChooseLyrics());
  if (isMissing(run)) {
    return (
      <AddonNotice
        id={id}
        about={run.title}
        title={t(`error.${id}_missing.title`)}
        working={waiting ? t("karaoke.install.working") : null}
        ready={
          ready
            ? {
                title: t("karaoke.install.ready"),
                label: t("karaoke.prepare.start"),
                onClick: retry,
              }
            : null
        }
        onInstall={() => void installAndRetry(run).catch(() => {})}
        onGiveUp={() => void giveUp(run).catch(() => {})}
        onDismiss={dismiss}
        backToRow={backToRow}
      >
        <p>{t("karaoke.install.body", { size: formatBytes(run.missing, currentLocale()) })}</p>
      </AddonNotice>
    );
  }
  const again = () => {
    backToRow();
    retry();
  };
  /** what they have is not what the room sings, and it is said without more */
  const another = code === "room_other_version";
  const useless =
    another || code === "file_changed" || code === "no_audio" || code === "song_too_long";
  const other = { label: t("karaoke.install.chooseLyrics"), primary: true, onClick: choose };
  return (
    <ErrorNotice
      code={code}
      about={run.title}
      detail={another ? undefined : detail}
      actions={useOther ? [other] : fixes(code, useless ? undefined : again, url)}
      onDismiss={dismiss}
    />
  );
}
