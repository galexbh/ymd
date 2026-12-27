// What a transcript has to say when it ends or needs an answer. In the window, a toast: always
// with the finished text, and only away from the Catálogo when something is pending, because
// there the row itself says it. In the background, a system notification under the same rules as
// the downloads (`jobNotice.ts`).
import i18n from "../i18n";
import type { TranscriptJob } from "../ipc/types";
import { useHistory } from "../store/history";
import { useNav } from "../store/nav";
import { useSettings } from "../store/settings";
import { onTranscriptChange, useTranscripts } from "../store/transcripts";
import { useToasts, type NoticeTone } from "../ui";
import { windowFocused } from "./jobNotice";
import { openItem } from "./native";
import { notifySystem } from "./updateNotice";

/** The original is saved, and only its translation is missing. */
const isUntranslated = ({ error }: TranscriptJob) =>
  error?.code === "translator_missing" ||
  error?.code === "translate_failed" ||
  error?.code === "same_language";

/** What a run tells, or null while there is nothing to tell. */
export function transcriptNotice(
  job: TranscriptJob,
): { tone: NoticeTone; title: string; body: string } | null {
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
  const onCatalog = useNav.getState().route === "catalog";
  if (job.stage === "done" || !onCatalog) {
    useToasts.getState().push({
      ...notice,
      // A question waits for its answer.
      timeout: job.stage === "conflict" ? 0 : undefined,
      actions: [
        job.stage === "done"
          ? {
              label: i18n.t("transcript.open"),
              onClick: () => void openItem({ kind: "transcript", id: job.itemId }).catch(() => {}),
            }
          : {
              label: i18n.t("toast.openCatalog"),
              onClick: () => useNav.getState().navigate("catalog"),
            },
      ],
    });
  }
  // The row gains its «Abrir texto».
  if ((job.stage === "done" || isUntranslated(job)) && onCatalog)
    void useHistory.getState().refresh();
  if (!windowFocused() && (useSettings.getState().settings?.notifyDownloads ?? true)) {
    void notifySystem(notice.title, notice.body).catch(() => {});
  }
}

/** Wires the notices to the transcripts store. Returns the cleanup. */
export const connectTranscriptNotice = () => onTranscriptChange(announce);
