// What a separation has to say when it ends or needs an answer: see `runNotice.ts`.
import i18n from "../i18n";
import type { SeparationJob } from "../ipc/types";
import { onSeparationChange, useSeparations } from "../store/separations";
import { openItem } from "../ipc/native";
import { tellRun, type RunNotice } from "./runNotice";

/** What a run tells, or null while there is nothing to tell. */
export function separationNotice(job: SeparationJob): RunNotice | null {
  const { title } = job;
  switch (job.stage) {
    case "done":
      return { tone: "success", title: i18n.t("toast.separationDone"), body: title };
    case "conflict":
      return { tone: "warning", title: i18n.t("toast.transcriptConflict"), body: title };
    case "error":
      return {
        tone: "error",
        title: i18n.t("toast.separationFailed", { title }),
        body: i18n.t(`error.${job.error?.code ?? "separate_failed"}.title`),
      };
    default:
      return null;
  }
}

function announce(job: SeparationJob, prev: SeparationJob | undefined) {
  const notice = separationNotice(job);
  if (!notice || prev?.stage === job.stage) return;
  // It goes on by itself, with the model that was missing.
  if (useSeparations.getState().waiting[job.itemId] === job.runId) return;
  const open = (folder: boolean) => () =>
    void openItem({
      kind: "separation",
      id: job.itemId,
      output: job.outputs[0],
      folder,
    }).catch(() => {});
  tellRun(notice, job.stage, [
    { label: i18n.t("common.open"), onClick: open(false) },
    { label: i18n.t("common.openFolder"), onClick: open(true) },
  ]);
}

/** Wires the notices to the separations store. Returns the cleanup. */
export const connectSeparationNotice = () => onSeparationChange(announce);
