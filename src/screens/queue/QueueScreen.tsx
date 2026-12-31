import { useCallback, useState } from "react";
import { Pause, Play } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { Job } from "../../ipc/types";
import { Button, IconButton, SegmentedControl, SpeedFigure, Tooltip } from "../../ui";
import {
  isActive,
  isTerminal,
  jobTotals,
  pausable,
  sortedJobIds,
  useJobIds,
  useJobs,
} from "../../store/jobs";
import { useShallow } from "zustand/react/shallow";
import { FloatingBar } from "../shared/FloatingBar";
import { JobsLedger } from "../shared/JobsLedger";
import { ScreenHeader } from "../shared/ScreenHeader";
import { ScheduleBanner, ScheduleControl } from "./QueueSchedule";
import screen from "../shared/screen.module.css";
import { PendingNotice } from "./PendingNotice";
import s from "./queue.module.css";

type Filter = "all" | "active" | "queued" | "paused" | "done" | "failed";

const matches = (f: Filter, j: Job) => {
  switch (f) {
    case "all":
      return true;
    case "active":
      return isActive(j.stage);
    case "queued":
      return j.stage === "queued";
    case "paused":
      return j.stage === "paused";
    case "done":
      return j.stage === "done";
    case "failed":
      return j.stage === "error" || j.stage === "canceled";
  }
};

const FILTERS: Filter[] = ["all", "active", "queued", "paused", "done", "failed"];

export function QueueScreen() {
  const { t } = useTranslation();
  const [filter, setFilter] = useState<Filter>("all");
  // ids, counts and flags only: a progress event re-renders the speed and that one card
  const shown = useJobIds(useCallback((j: Job) => matches(filter, j), [filter]));
  const counts = useJobs(
    useShallow((st) => {
      const jobs = Object.values(st.jobs);
      return FILTERS.map((f) => jobs.filter((j) => matches(f, j)).length);
    }),
  );
  const anyFinished = useJobs((st) => Object.values(st.jobs).some((j) => isTerminal(j.stage)));

  return (
    <div className={screen.screen}>
      <ScreenHeader title={t("nav.queue")} description={t("queue.description")} />
      <ScheduleBanner />
      <PendingNotice />
      <div className={s.bar}>
        <SegmentedControl<Filter>
          label={t("queue.filter")}
          value={filter}
          onChange={setFilter}
          // pausing is the exception: its filter only takes room while there is something in it
          options={FILTERS.map((value, i) => ({
            value,
            label: t(`queue.filters.${value}`),
            count: counts[i],
          })).filter((o) => o.value !== "paused" || o.count > 0 || filter === "paused")}
        />
        <Button
          variant="secondary"
          disabled={!anyFinished}
          onClick={() => void useJobs.getState().clearFinished()}
        >
          {t("ledger.clearFinished")}
        </Button>
      </div>
      <JobsLedger
        ids={shown}
        caption={t("nav.queue")}
        empty={counts[0] > 0 ? "filtered" : "teach"}
      />
      <FloatingBar data-testid="queue-bar">
        <TotalSpeed />
        <PauseControl />
        <span className={s.divider} aria-hidden="true" />
        <ScheduleControl />
      </FloatingBar>
    </div>
  );
}

/**
 * «Pausar todo» and «Reanudar todo», each one while it has something to act on. Icons only: with
 * two labels the bar would not fit in the narrowest window.
 */
function PauseControl() {
  const { t } = useTranslation();
  const canPause = useJobs((st) =>
    Object.values(st.jobs).some((j) => pausable(j) && !st.pausing[j.id]),
  );
  const canResume = useJobs((st) => Object.values(st.jobs).some((j) => j.stage === "paused"));
  if (!canPause && !canResume) return null;
  const { pause, resume } = useJobs.getState();
  const idsOf = (filter: (j: Job) => boolean) => sortedJobIds(useJobs.getState().jobs, filter);
  return (
    <div className={s.pause}>
      {canPause && (
        <Tooltip content={t("queue.pauseAll")}>
          <IconButton
            icon={Pause}
            aria-label={t("queue.pauseAll")}
            onClick={() => void pause(idsOf(pausable))}
          />
        </Tooltip>
      )}
      {canResume && (
        <Tooltip content={t("queue.resumeAll")}>
          <IconButton
            icon={Play}
            aria-label={t("queue.resumeAll")}
            onClick={() => void resume(idsOf((j) => j.stage === "paused"))}
          />
        </Tooltip>
      )}
    </div>
  );
}

/** Total speed: the one part of the screen that follows every progress event. */
function TotalSpeed() {
  const { t } = useTranslation();
  const speed = useJobs((st) => {
    const x = jobTotals(st.jobs);
    return x.active ? x.speed : null;
  });
  return (
    <p className={s.speed} data-testid="queue-totals">
      {t("queue.speed")} <SpeedFigure bytesPerSecond={speed} />
    </p>
  );
}
