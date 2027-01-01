import { memo, useId, useState } from "react";
import {
  AudioLines,
  ChevronDown,
  ChevronUp,
  ExternalLink,
  FolderOpen,
  Inbox,
  Pause,
  Play,
  RotateCcw,
  Trash2,
  Video,
  X,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import type { Clip, Job, JobId } from "../../ipc/types";
import {
  BytesFigure,
  EmptyState,
  ErrorNotice,
  EtaFigure,
  Figure,
  Icon,
  IconButton,
  Kbd,
  Notice,
  ProgressBar,
  SpeedFigure,
  StatusChip,
  Tag,
  Thumb,
  Tooltip,
  bytesParts,
  formatBytes,
  formatFiledDate,
  formatPercent,
} from "../../ui";
import { currentLocale } from "../../i18n";
import { isActive, isTerminal, pausable, useJobs } from "../../store/jobs";
import { useSettings } from "../../store/settings";
import { openItem, showInFolder } from "../../ipc/native";
import { useErrorFixes } from "./errorFixes";
import { formatClipRange } from "../../store/clip";
import { presetName, presetOf } from "./labels";
import { SeqFigure } from "./SeqFigure";
import s from "./jobs.module.css";
import screen from "./screen.module.css";

export interface JobsLedgerProps {
  /** job ids, in display order (see `useJobIds`); each card reads its own job from the store */
  ids: JobId[];
  caption: string;
  /** what to show when there are no jobs */
  empty?: "teach" | "filtered";
}

/** Memoized: re-renders only when the list (ids/order) changes, never on a progress update. */
export const JobsLedger = memo(function JobsLedger({
  ids,
  caption,
  empty = "teach",
}: JobsLedgerProps) {
  const { t } = useTranslation();
  if (ids.length === 0) {
    return empty === "teach" ? (
      <EmptyState icon={Inbox} title={t("ledger.empty.title")}>
        <p>{t("ledger.empty.body")}</p>
        <p className={s.hint}>
          <Kbd>Ctrl</Kbd> <Kbd>V</Kbd> {t("ledger.empty.paste")}
        </p>
      </EmptyState>
    ) : (
      <p className={screen.muted}>{t("ledger.empty.filtered")}</p>
    );
  }
  return (
    <ul className={s.list} aria-label={caption} data-testid="jobs-ledger">
      {ids.map((id) => (
        <JobCard key={id} id={id} />
      ))}
    </ul>
  );
});

/** «1:30–2:45»: the job downloads only that section of the video. */
function ClipTag({ clip }: { clip: Clip }) {
  const { t } = useTranslation();
  const range = formatClipRange(clip);
  return (
    <Tag mono title={t("ledger.clip", { range })} data-testid="job-clip">
      {range}
    </Tag>
  );
}

/** One download; subscribes to its own job only, so other jobs' progress never reaches it. */
const JobCard = memo(function JobCard({ id }: { id: JobId }) {
  const job = useJobs((st) => st.jobs[id]);
  // a card the list has not dropped yet (removed in the same tick) renders nothing
  return job ? <JobCardView job={job} /> : null;
});

/** "33,4 de 90,3 MiB · 9,9 MiB/s · Resta 0:06"; each part only once it is known. */
function LiveFigures({ job }: { job: Job }) {
  const { t } = useTranslation();
  const locale = currentLocale();
  const got = bytesParts(job.downloadedBytes ?? 0, locale);
  const total = job.totalBytes == null ? null : bytesParts(job.totalBytes, locale);
  return (
    <span className={s.live}>
      <span>
        <Figure value={got.value} unit={total?.unit === got.unit ? undefined : got.unit} />
        {total && (
          <>
            {" "}
            {t("ui.progress.of")} <Figure value={total.value} unit={total.unit} />
          </>
        )}
      </span>
      {job.speed != null && (
        <span>
          <SpeedFigure bytesPerSecond={job.speed} />
        </span>
      )}
      {job.eta != null && (
        <span>
          {t("ledger.col.eta")} <EtaFigure seconds={job.eta} />
        </span>
      )}
    </span>
  );
}

function JobCardView({ job }: { job: Job }) {
  const { t } = useTranslation();
  const locale = currentLocale();
  const presets = useSettings((st) => st.settings?.presets);
  const preset = presetOf(presets, job.presetId);
  const actionError = useJobs((st) => st.actionErrors[job.id]);
  const fixes = useErrorFixes();
  const [open, setOpen] = useState(true);
  const detailId = useId();
  const failed = job.stage === "error" && job.error;
  const active = isActive(job.stage);
  // paused, or back in the queue: what it has is still there, and so is its bar
  const started = !active && !isTerminal(job.stage) && job.downloadedBytes !== null;
  const playlist = job.playlistCount !== null && job.playlistCount > 1;
  const title = job.title ?? job.url;
  const kindIcon = job.kind === "audio" ? AudioLines : Video;

  const fraction =
    job.stage === "merging" || job.stage === "postprocessing"
      ? 1
      : playlist
        ? job.progress
        : job.totalBytes
          ? (job.downloadedBytes ?? 0) / job.totalBytes
          : null;
  const valueText =
    job.totalBytes != null
      ? `${formatBytes(job.downloadedBytes ?? 0, locale)} ${t("ui.progress.of")} ${formatBytes(job.totalBytes, locale)}`
      : undefined;

  return (
    <li className={`card ${s.job}`} data-testid={`queue-item-${job.id}`} data-stage={job.stage}>
      <div className={s.main}>
        <Thumb src={job.thumbnail} width="6rem" fallback={kindIcon} className={s.thumb} />
        <div className={s.body}>
          <div className={s.titleLine}>
            <span className={s.title} title={title}>
              {title}
            </span>
            {playlist && (
              <Figure
                className={s.part}
                value={`${job.playlistIndex ?? 1}/${job.playlistCount}`}
                aria-label={t("ledger.playlistPart", {
                  index: job.playlistIndex ?? 1,
                  count: job.playlistCount,
                })}
              />
            )}
            {job.clip && <ClipTag clip={job.clip} />}
            {(active || started) && (
              <Figure className={s.pct} value={formatPercent(fraction, locale)} />
            )}
          </div>
          {(active || started) && (
            <ProgressBar
              fraction={fraction}
              stage={job.stage}
              label={t("ledger.progressOf", { title })}
              valueText={valueText}
            />
          )}
          <div className={s.meta}>
            <StatusChip stage={job.stage} />
            <SeqFigure seq={job.seq} prefixed />
            <span className={s.format}>
              <Icon icon={kindIcon} size={14} />
              {preset ? presetName(t, preset) : t(`receive.${job.kind}`)}
            </span>
            {job.stage !== "downloading" && !started && job.totalBytes != null && (
              <BytesFigure bytes={job.totalBytes} />
            )}
            {(job.stage === "downloading" || started) && <LiveFigures job={job} />}
            {job.stage === "done" && job.finishedAt && (
              <time className={s.date} dateTime={job.finishedAt}>
                {formatFiledDate(job.finishedAt, locale)}
              </time>
            )}
          </div>
        </div>
        <JobActions
          job={job}
          title={title}
          detail={failed ? { id: detailId, open, toggle: () => setOpen(!open) } : null}
        />
      </div>
      {failed && open && (
        <div className={s.detail} id={detailId}>
          <ErrorNotice
            code={job.error!.code}
            detail={job.error!.detail}
            actions={fixes(job.error!.code, () => void useJobs.getState().retry(job.id), job.url)}
          />
        </div>
      )}
      {job.notFiled && (
        <div className={s.detail}>
          <Notice tone="warning" title={t(`ledger.notFiled.${playlist ? "list" : "file"}`)} />
        </div>
      )}
      {job.noAlbum && (
        <div className={s.detail}>
          <Notice tone="warning" title={t("ledger.noAlbum")} />
        </div>
      )}
      {actionError && (
        <div className={s.detail}>
          <Notice tone="warning" title={t("ledger.actionFailed")} detail={actionError.detail} />
        </div>
      )}
    </li>
  );
}

function JobActions({
  job,
  title,
  detail,
}: {
  job: Job;
  title: string;
  /** the error detail below the card, when there is one to fold */
  detail: { id: string; open: boolean; toggle: () => void } | null;
}) {
  const { t } = useTranslation();
  const pausing = useJobs((st) => job.id in st.pausing);
  const { cancel, pause, resume, retry, remove } = useJobs.getState();
  const paused = job.stage === "paused";
  return (
    <div className={s.actions}>
      {detail && (
        <Tooltip
          align="end"
          content={detail.open ? t("ledger.hideDetail") : t("ledger.showDetail")}
        >
          <IconButton
            icon={detail.open ? ChevronUp : ChevronDown}
            aria-label={detail.open ? t("ledger.hideDetail") : t("ledger.showDetail")}
            aria-expanded={detail.open}
            aria-controls={detail.id}
            onClick={detail.toggle}
          />
        </Tooltip>
      )}
      {(paused || pausable(job)) && (
        // one button for both, so the keyboard focus stays on it
        <Tooltip align="end" content={t(paused ? "ledger.action.resume" : "ledger.action.pause")}>
          <IconButton
            icon={paused ? Play : Pause}
            aria-label={t(paused ? "ledger.action.resumeNamed" : "ledger.action.pauseNamed", {
              title,
            })}
            loading={pausing}
            onClick={() => void (paused ? resume : pause)([job.id])}
          />
        </Tooltip>
      )}
      {!isTerminal(job.stage) && (
        <Tooltip align="end" content={t("ledger.action.cancel")}>
          <IconButton
            icon={X}
            aria-label={t("ledger.action.cancelNamed", { title })}
            onClick={() => void cancel(job.id)}
          />
        </Tooltip>
      )}
      {(job.stage === "error" || job.stage === "canceled") && (
        <Tooltip align="end" content={t("common.retry")}>
          <IconButton
            icon={RotateCcw}
            aria-label={t("ledger.action.retryNamed", { title })}
            onClick={() => void retry(job.id)}
          />
        </Tooltip>
      )}
      {job.stage === "done" && job.filepath && (
        <>
          <Tooltip align="end" content={t("ledger.action.open")}>
            <IconButton
              icon={ExternalLink}
              aria-label={t("ledger.action.openNamed", { title })}
              onClick={() => void openItem({ kind: "job", id: job.id }).catch(() => {})}
            />
          </Tooltip>
          <Tooltip align="end" content={t("ledger.action.reveal")}>
            <IconButton
              icon={FolderOpen}
              aria-label={t("ledger.action.revealNamed", { title })}
              onClick={() => void showInFolder(job.filepath!).catch(() => {})}
            />
          </Tooltip>
        </>
      )}
      {isTerminal(job.stage) && (
        <Tooltip align="end" content={t("ledger.action.remove")}>
          <IconButton
            icon={Trash2}
            aria-label={t("ledger.action.removeNamed", { title })}
            onClick={() => void remove(job.id)}
          />
        </Tooltip>
      )}
    </div>
  );
}
