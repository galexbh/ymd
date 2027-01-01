import { useState } from "react";
import { Captions, Clock, FileText, Languages } from "lucide-react";
import { useTranslation } from "react-i18next";
import { openItem } from "../../../ipc/native";
import type { DepId, TranscriptJob, TranscriptStage } from "../../../ipc/types";
import { depById, useDeps } from "../../../store/deps";
import { useTranscripts } from "../../../store/transcripts";
import { TranscribeDialog } from "../TranscribeDialog";
import { TranscriptNotice } from "../TranscriptNotice";
import { RunStatus } from "./RunStatus";
import { isStopped, type Work, type WorkRow } from "./work";

type Going = Exclude<TranscriptStage, "conflict" | "done" | "error" | "canceled">;

/** The text of a file, its translation and the video that has them on. */
export function useTranscriptWork({ item, backToRow }: WorkRow): Work {
  const { t } = useTranslation();
  const run = useTranscripts((st) => st.byItem[item.id]);
  const [asking, setAsking] = useState(false);
  // Without a site there have to be programs for it, and not every system has them.
  const writes = useDeps((st) => {
    const has = (id: DepId) => !!depById(st.report, id)?.canInstall;
    const fromText = item.transcript && (item.kind === "video" || has("translator"));
    return item.url !== null || has("transcriber") || fromText;
  });

  /** What it is doing, and why it takes its time. */
  const status = (run: TranscriptJob) => {
    const { title } = run;
    const stage = run.stage as Going;
    const translating = stage === "translating";
    const waiting = stage === "queued" && run.onlyVideo;
    return (
      <RunStatus
        title={title}
        icon={stage === "queued" ? Clock : translating ? Languages : Captions}
        stage={t(waiting ? "transcript.captioned.queued" : `transcript.stage.${stage}`)}
        progress={run.progress}
        label={t(
          stage === "burning"
            ? "transcript.captioned.progressNamed"
            : `transcript.${translating ? "translationNamed" : "progressNamed"}`,
          { title },
        )}
      >
        {run.skipped &&
          !run.onlyVideo &&
          (run.skipped === "no_captions"
            ? t("transcript.noCaptions")
            : t(`error.${run.skipped}.title`))}
      </RunStatus>
    );
  };

  const going = run && !isStopped(run) ? run : null;
  return {
    id: "transcript",
    // With its text saved, only the video is canceled.
    name: going?.onlyVideo ? "transcript.captioned" : "transcript",
    going: going && {
      isQueued: going.stage === "queued",
      status: status(going),
      stop: () => void useTranscripts.getState().cancel(going.runId),
    },
    notice: isStopped(run) && (
      <TranscriptNotice
        run={run}
        item={item}
        onChooseLanguage={() => {
          // The dialog gives the focus back to where it was.
          backToRow();
          setAsking(true);
        }}
        backToRow={backToRow}
      />
    ),
    made: item.transcript && {
      label: t("transcript.open"),
      icon: FileText,
      onSelect: () => void openItem({ kind: "transcript", id: item.id }).catch(() => {}),
    },
    start: item.exists &&
      writes && {
        label: t("transcript.action"),
        icon: Captions,
        onSelect: () => setAsking(true),
      },
    dialog: <TranscribeDialog item={item} open={asking} onClose={() => setAsking(false)} />,
  };
}
