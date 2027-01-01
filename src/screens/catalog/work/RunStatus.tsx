import type { ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import { currentLocale } from "../../../i18n";
import { Icon, formatPercent } from "../../../ui";
import s from "../catalog.module.css";

/** What is being done with a file, in place of its path. */
export function RunStatus({
  title,
  icon,
  stage,
  progress,
  label,
  children,
}: {
  title: string;
  icon: LucideIcon;
  stage: string;
  progress: number | null;
  /** accessible name of the progress */
  label: string;
  children?: ReactNode;
}) {
  return (
    <>
      <span className={s.running}>
        <Icon icon={icon} size={13} />
        <span>
          <span role="status">
            <span className="visually-hidden">{title}: </span>
            {stage}
          </span>
          {progress !== null && (
            // not in the status: it would be read out at every step
            <span
              role="progressbar"
              aria-label={label}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={Math.round(progress * 100)}
            >
              {` · ${formatPercent(progress, currentLocale())}`}
            </span>
          )}
        </span>
      </span>
      {children && <span className={s.aside}>{children}</span>}
    </>
  );
}
