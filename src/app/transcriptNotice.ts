// What a transcript has to say when it ends or needs an answer: see `runNotice.ts`.
import i18n from "../i18n";
import type { TranscriptJob } from "../ipc/types";
import { useHistory } from "../store/history";
import { onTranscriptChange, useTranscripts } from "../store/transcripts";
import type { NoticeAction } from "../ui";
import { openItem } from "../ipc/native";
import { onCatalog, tellRun, type RunNotice } from "./runNotice";

/** The original is saved, and only its translation is missing. */
const isUntranslated = ({ error }: TranscriptJob) =>
  error?.code === "translator_missing" ||
  error?.code === "translate_failed" ||
  error?.code === "same_language";

/** What a run tells, or null while there is nothing to tell. */
export function transcriptNotice(job: TranscriptJob): RunNotice | null {
  const { title } = job;
  switch (job.stage) {
    case "done":
      return {
        tone: "success",
        title: i18n.t(
          job.video
            ? "toast.captionedDone"
            : job.translateTo
              ? "toast.translationDone"
              : "toast.transcriptDone",
        ),
        body: title,
      };
    case "conflict":
      return { tone: "warning", title: i18n.t("toast.transcriptConflict"), body: title };
    case "error":
      return {
        tone: job.error?.code === "same_language" ? "info" : "error",
        title: i18n.t(
          job.onlyVideo
            ? "toast.captionedFailed"
            : isUntranslated(job)
              ? "toast.untranslated"
              : "toast.transcriptFailed",
          { title },
        ),
        body: i18n.t(`error.${job.error?.code ?? "transcribe_failed"}.title`),
      };
    default:
      return null;
  }
}

/** What can be done with what a finished run made. */
function openers(job: TranscriptJob): NoticeAction[] {
  const { itemId: id } = job;
  if (!job.video) {
    const open = () => void openItem({ kind: "transcript", id }).catch(() => {});
    return [{ label: i18n.t("transcript.open"), onClick: open }];
  }
  const language = job.translateTo ?? job.language;
  const open = (folder: boolean) => () =>
    void openItem({ kind: "captionedVideo", id, language, folder }).catch(() => {});
  return [
    { label: i18n.t("transcript.captioned.open"), onClick: open(false) },
    { label: i18n.t("common.openFolder"), onClick: open(true) },
  ];
}

function announce(job: TranscriptJob, prev: TranscriptJob | undefined) {
  // The row gains its «Abrir texto», and does not wait for the video.
  if (job.onlyVideo && !prev?.onlyVideo && onCatalog()) void useHistory.getState().refresh();
  const notice = transcriptNotice(job);
  if (!notice || prev?.stage === job.stage) return;
  // It goes on by itself, with the languages it turned out to need.
  if (useTranscripts.getState().waiting[job.itemId] === job.runId) return;
  tellRun(notice, job.stage, openers(job));
  if (((job.stage === "done" && !job.video) || isUntranslated(job)) && onCatalog()) {
    void useHistory.getState().refresh();
  }
}

/** Wires the notices to the transcripts store. Returns the cleanup. */
export const connectTranscriptNotice = () => onTranscriptChange(announce);
