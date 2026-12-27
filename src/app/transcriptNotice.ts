// What a transcript has to say when it ends or needs an answer: see `runNotice.ts`.
import i18n from "../i18n";
import type { TranscriptJob } from "../ipc/types";
import { useHistory } from "../store/history";
import { onTranscriptChange, useTranscripts } from "../store/transcripts";
import { openItem } from "./native";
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
        title: i18n.t(job.translateTo ? "toast.translationDone" : "toast.transcriptDone"),
        body: title,
      };
    case "conflict":
      return { tone: "warning", title: i18n.t("toast.transcriptConflict"), body: title };
    case "error":
      return {
        tone: job.error?.code === "same_language" ? "info" : "error",
        title: i18n.t(isUntranslated(job) ? "toast.untranslated" : "toast.transcriptFailed", {
          title,
        }),
        body: i18n.t(`error.${job.error?.code ?? "transcribe_failed"}.title`),
      };
    default:
      return null;
  }
}

function announce(job: TranscriptJob, prev: TranscriptJob | undefined) {
  const notice = transcriptNotice(job);
  if (!notice || prev?.stage === job.stage) return;
  // It goes on by itself, with the languages it turned out to need.
  if (useTranscripts.getState().waiting[job.itemId] === job.runId) return;
  tellRun(notice, job.stage, [
    {
      label: i18n.t("transcript.open"),
      onClick: () => void openItem({ kind: "transcript", id: job.itemId }).catch(() => {}),
    },
  ]);
  // The row gains its «Abrir texto».
  if ((job.stage === "done" || isUntranslated(job)) && onCatalog()) {
    void useHistory.getState().refresh();
  }
}

/** Wires the notices to the transcripts store. Returns the cleanup. */
export const connectTranscriptNotice = () => onTranscriptChange(announce);
