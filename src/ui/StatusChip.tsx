import { useEffect, useRef, useState, type HTMLAttributes } from "react";
import {
  Ban,
  CircleAlert,
  CircleCheck,
  Clock,
  Combine,
  Download,
  FileCog,
  Pause,
  type LucideIcon,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import type { JobStage } from "../ipc/types";
import s from "./StatusChip.module.css";
import { cx } from "./cx";
import { Icon } from "./Icon";

/** a little longer than --dur-land */
export const LAND_CLEAR_MS = 400;

const STAGE_ICON: Record<JobStage, LucideIcon> = {
  queued: Clock,
  downloading: Download,
  merging: Combine,
  postprocessing: FileCog,
  paused: Pause,
  done: CircleCheck,
  error: CircleAlert,
  canceled: Ban,
};

export interface StatusChipProps extends HTMLAttributes<HTMLSpanElement> {
  /** picks the colour, and the icon and word unless given */
  stage: JobStage;
  /** overrides the stage word, e.g. a dependency state */
  label?: string;
  icon?: LucideIcon;
}

/**
 * State as an icon plus a word, never colour alone. When the stage changes to "done" while
 * mounted the check pops once; a row that mounts already archived stays still.
 */
export function StatusChip({ stage, label, icon, className, ...rest }: StatusChipProps) {
  const { t } = useTranslation();
  const prev = useRef(stage);
  const [landing, setLanding] = useState(false);

  useEffect(() => {
    const landed = stage === "done" && prev.current !== "done";
    prev.current = stage;
    if (!landed) return;
    setLanding(true);
    // cleared by timer (not animationend) so reduced motion never leaves it set
    const id = setTimeout(() => setLanding(false), LAND_CLEAR_MS);
    return () => clearTimeout(id);
  }, [stage]);

  return (
    <span
      className={cx(s.chip, s[stage], landing && s.landing, className)}
      data-stage={stage}
      {...rest}
    >
      <Icon icon={icon ?? STAGE_ICON[stage]} size={14} />
      <span className="visually-hidden">{t("ui.status.prefix")} </span>
      <span>{label ?? t(`stage.${stage}`)}</span>
    </span>
  );
}
