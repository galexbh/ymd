import type { ReactNode } from "react";
import { CircleAlert, CircleCheck, Info, TriangleAlert, X, type LucideIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { create } from "zustand";
import type { ErrorCode } from "../ipc/types";
import s from "./Overlay.module.css";
import { Button, IconButton, type ButtonVariant } from "./Button";
import { cx } from "./cx";
import { Icon } from "./Icon";

export type NoticeTone = "info" | "success" | "warning" | "error";

const TONE_ICON: Record<NoticeTone, LucideIcon> = {
  info: Info,
  success: CircleCheck,
  warning: TriangleAlert,
  error: CircleAlert,
};

export interface NoticeAction {
  label: string;
  onClick: () => void;
  primary?: boolean;
  /** it is being done */
  loading?: boolean;
  /** instead of the one `primary` gives, for an action that must not stand out as the advice */
  variant?: ButtonVariant;
}

export interface NoticeProps {
  tone?: NoticeTone;
  title: ReactNode;
  /** what it is about, for screen readers: several notices of a list can be on screen at once */
  about?: string;
  children?: ReactNode;
  /** raw technical detail, shown small in mono (never the only content) */
  detail?: string;
  actions?: NoticeAction[];
  onDismiss?: () => void;
  className?: string;
  /** announce politely (default) or assertively (errors) */
  live?: boolean;
}

/** Inline message with an optional next step; errors name the recovery. */
export function Notice({
  tone = "info",
  title,
  about,
  children,
  detail,
  actions,
  onDismiss,
  className,
  live = true,
}: NoticeProps) {
  const { t } = useTranslation();
  const named = (label: string) => (about ? `${label}: ${about}` : undefined);
  return (
    <div
      className={cx(s.notice, s[tone], className)}
      role={live ? (tone === "error" ? "alert" : "status") : undefined}
    >
      <Icon icon={TONE_ICON[tone]} size={18} />
      <div className={s.noticeMain}>
        <div className={s.noticeText}>
          <p className={s.noticeTitle}>
            {about && <span className="visually-hidden">{about}: </span>}
            {title}
          </p>
          {children && <div className={s.noticeBody}>{children}</div>}
          {detail && <p className={s.noticeDetail}>{detail}</p>}
        </div>
        {actions && actions.length > 0 && (
          <div className={s.noticeActions}>
            {actions.map((a) => (
              <Button
                key={a.label}
                size="sm"
                variant={
                  a.variant ?? (a.primary ? (tone === "error" ? "secondary" : "primary") : "ghost")
                }
                loading={a.loading}
                aria-label={named(a.label)}
                onClick={a.onClick}
              >
                {a.label}
              </Button>
            ))}
          </div>
        )}
      </div>
      {onDismiss && (
        <IconButton
          icon={X}
          size="sm"
          className={s.noticeClose}
          aria-label={named(t("ui.notice.dismiss")) ?? t("ui.notice.dismiss")}
          onClick={onDismiss}
        />
      )}
    </div>
  );
}

/** Notice for an IPC/job error: translated title + next step, raw detail below. */
export function ErrorNotice({
  code,
  about,
  detail,
  actions,
  onDismiss,
  className,
}: {
  code: ErrorCode;
  about?: string;
  detail?: string;
  actions?: NoticeAction[];
  onDismiss?: () => void;
  className?: string;
}) {
  const { t } = useTranslation();
  return (
    <Notice
      tone="error"
      title={t(`error.${code}.title`)}
      about={about}
      detail={detail}
      actions={actions}
      onDismiss={onDismiss}
      className={className}
    >
      {t(`error.${code}.action`)}
    </Notice>
  );
}

// ───────────── toasts ─────────────

export interface Toast {
  id: number;
  tone: NoticeTone;
  title: string;
  body?: string;
  actions?: NoticeAction[];
  /** ms; errors stay until dismissed */
  timeout?: number;
}

interface ToastState {
  toasts: Toast[];
  push: (t: Omit<Toast, "id">) => number;
  dismiss: (id: number) => void;
}

let nextId = 1;
/** At most this many toasts on screen; older ones are evicted. */
export const MAX_TOASTS = 4;
/** auto-dismiss timers, per toast id; cleared when a toast leaves early */
const toastTimers = new Map<number, ReturnType<typeof setTimeout>>();

const forgetTimer = (id: number) => {
  const timer = toastTimers.get(id);
  if (timer === undefined) return;
  clearTimeout(timer);
  toastTimers.delete(id);
};

export const useToasts = create<ToastState>((set, get) => ({
  toasts: [],
  push: (toast) => {
    const id = nextId++;
    const all = [...get().toasts, { ...toast, id }];
    const kept = all.slice(-MAX_TOASTS);
    for (const gone of all.slice(0, all.length - kept.length)) forgetTimer(gone.id);
    set({ toasts: kept });
    const timeout = toast.timeout ?? (toast.tone === "error" ? 0 : 5000);
    if (timeout > 0) {
      toastTimers.set(
        id,
        setTimeout(() => {
          toastTimers.delete(id);
          get().dismiss(id);
        }, timeout),
      );
    }
    return id;
  },
  dismiss: (id) => {
    forgetTimer(id);
    set({ toasts: get().toasts.filter((x) => x.id !== id) });
  },
}));

/** Pending auto-dismiss timers (tests). */
export function pendingToastTimers(): number {
  return toastTimers.size;
}

/** Mount once near the app root. With `high` they come at the top: what is below is not covered. */
export function ToastRegion({ high = false }: { high?: boolean }) {
  const toasts = useToasts((s) => s.toasts);
  const dismiss = useToasts((s) => s.dismiss);
  return (
    <div
      className={s.toastRegion}
      data-high={high || undefined}
      aria-live="polite"
      aria-relevant="additions"
    >
      {toasts.map((x) => (
        <Notice
          key={x.id}
          tone={x.tone}
          title={x.title}
          live={false}
          className={s.toast}
          onDismiss={() => dismiss(x.id)}
          actions={x.actions?.map((a) => ({
            ...a,
            onClick: () => {
              a.onClick();
              dismiss(x.id);
            },
          }))}
        >
          {x.body}
        </Notice>
      ))}
    </div>
  );
}
