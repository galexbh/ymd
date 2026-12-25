import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { JobStage } from "../ipc/types";
import { currentLocale } from "../i18n";
import s from "./ProgressBar.module.css";
import { cx } from "./cx";
import { formatBytes, formatPercent } from "./format";

/**
 * Exact fraction of a bar: value/max clamped to 0..1, or null when the total
 * is unknown. No easing and no rounding: the fill is the real share.
 */
export function progressFraction(
  value: number | null | undefined,
  max: number | null | undefined,
): number | null {
  if (value == null || max == null || !Number.isFinite(value) || !Number.isFinite(max) || max <= 0)
    return null;
  return Math.min(1, Math.max(0, value / max));
}

export interface ProgressBarProps {
  /** bytes (or units) done */
  value?: number | null;
  /** bytes (or units) in total; null = unknown */
  max?: number | null;
  /** alternative to value/max when only a 0..1 share is known */
  fraction?: number | null;
  stage?: JobStage;
  /** accessible name */
  label?: string;
  /** spoken value, e.g. "12.3 MiB of 40 MiB" */
  valueText?: string;
  className?: string;
}

/** A plain bar whose fill is exactly the downloaded share; the figures sit beside it. */
export function ProgressBar({
  value,
  max,
  fraction: fractionProp,
  stage,
  label,
  valueText,
  className,
}: ProgressBarProps) {
  const { t } = useTranslation();
  let fraction =
    fractionProp !== undefined
      ? fractionProp == null
        ? null
        : Math.min(1, Math.max(0, fractionProp))
      : progressFraction(value, max);
  if (stage === "done" || stage === "merging" || stage === "postprocessing") fraction = 1;
  const indeterminate = fraction === null;
  const pct = indeterminate ? undefined : fraction! * 100;

  return (
    <div
      role="progressbar"
      aria-label={label ?? t("ui.progress.label")}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={pct === undefined ? undefined : Math.round(pct * 10) / 10}
      aria-valuetext={valueText ?? (indeterminate ? t("ui.progress.unknownTotal") : undefined)}
      data-stage={stage}
      className={cx(
        s.bar,
        indeterminate && s.indeterminate,
        stage === "error" && s.error,
        (stage === "canceled" || stage === "paused" || stage === "queued") && s.still,
        className,
      )}
    >
      {!indeterminate && <span className={s.fill} style={{ width: `${pct}%` }} />}
    </div>
  );
}

export interface ProgressDeterminateProps {
  label: ReactNode;
  /** bytes received */
  value: number | null;
  /** bytes total; null = unknown */
  max: number | null;
  failed?: boolean;
  className?: string;
}

/** Labelled progress with exact figures, for dependency installs. */
export function ProgressDeterminate({
  label,
  value,
  max,
  failed,
  className,
}: ProgressDeterminateProps) {
  const { t } = useTranslation();
  const locale = currentLocale();
  const fraction = progressFraction(value, max);
  const figures =
    max != null
      ? `${formatBytes(value ?? 0, locale)} ${t("ui.progress.of")} ${formatBytes(max, locale)}`
      : formatBytes(value, locale);
  return (
    <div className={cx(s.progress, className)}>
      <div className={s.progressHead}>
        <span className={s.progressLabel}>{label}</span>
        <span className={cx(s.progressFigures, "figure")}>
          {figures}
          {fraction !== null && ` · ${formatPercent(fraction, locale)}`}
        </span>
      </div>
      <ProgressBar
        value={value}
        max={max}
        stage={failed ? "error" : undefined}
        label={typeof label === "string" ? label : undefined}
        valueText={figures}
      />
    </div>
  );
}
