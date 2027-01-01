import { useState } from "react";
import { Clock, Split } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { SeparationJob, SeparationStage } from "../../../ipc/types";
import { depById, isPresent, useDeps } from "../../../store/deps";
import { useSeparations } from "../../../store/separations";
import { formatEta } from "../../../ui";
import { SeparateDialog } from "../SeparateDialog";
import { SeparationNotice } from "../SeparationNotice";
import { RunStatus } from "./RunStatus";
import { isStopped, type Work, type WorkRow } from "./work";

type Going = Exclude<SeparationStage, "conflict" | "done" | "error" | "canceled">;

/** The voice of a file on one side, and the music on the other. */
export function useSeparationWork({ item, backToRow }: WorkRow): Work {
  const { t } = useTranslation();
  // Without the add-on nothing of it shows.
  const separator = useDeps((st) => isPresent(depById(st.report, "separator")));
  const run = useSeparations((st) => st.byItem[item.id]);
  const [asking, setAsking] = useState(false);

  /** What it is doing, and how much is left. */
  const status = ({ title, stage, progress, eta }: SeparationJob) => (
    <RunStatus
      title={title}
      icon={stage === "queued" ? Clock : Split}
      stage={t(`separate.stage.${stage as Going}`)}
      progress={progress}
      label={t("separate.progressNamed", { title })}
    >
      {eta !== null && t("separate.left", { time: formatEta(eta) })}
    </RunStatus>
  );

  const going = run && !isStopped(run) ? run : null;
  return {
    id: "separation",
    name: "separate",
    going: going && {
      isQueued: going.stage === "queued",
      status: status(going),
      stop: () => void useSeparations.getState().cancel(going.runId),
    },
    notice: isStopped(run) && <SeparationNotice run={run} item={item} backToRow={backToRow} />,
    start: separator &&
      item.exists && {
        label: t("separate.action"),
        icon: Split,
        onSelect: () => setAsking(true),
      },
    dialog: <SeparateDialog item={item} open={asking} onClose={() => setAsking(false)} />,
  };
}
