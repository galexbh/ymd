// What the notices under a row share, whatever was being done with the file.
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { NoticeAction } from "../../ui";
import { Notice, ProgressDeterminate } from "../../ui";
import { type AddonId, isInstalling, useDeps } from "../../store/deps";
import { depName } from "../shared/labels";
import s from "./catalog.module.css";

/** An add-on, or a model of it, is missing: how large it is, and the way to install it and go on. */
export function AddonNotice({
  id,
  about,
  title,
  working,
  ready,
  other,
  onInstall,
  onGiveUp,
  onDismiss,
  backToRow,
  children,
}: {
  id: AddonId;
  about: string;
  title: string;
  /** what it says while it installs; null when it is not installing for this run */
  working: string | null;
  /** it was installed meanwhile, for another file or from Add-ons */
  ready: { title: string; label: string; onClick: () => void } | null;
  other?: NoticeAction;
  onInstall: () => void;
  onGiveUp: () => void;
  onDismiss: () => void;
  /** Moves the focus to the entry, since answering takes this notice away. */
  backToRow: () => void;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const name = depName(t, id);
  const progress = useDeps((st) => st.progress[id]);
  const failed = useDeps((st) => st.errors[id]);
  const from = (go: () => void) => () => {
    backToRow();
    go();
  };
  if (working) {
    const live = isInstalling(progress) ? progress : null;
    return (
      <Notice
        title={working}
        about={about}
        actions={[{ label: t("common.cancel"), onClick: from(onGiveUp) }]}
      >
        {/* It changes all the time: only the title is read out. */}
        <div aria-live="off">
          <ProgressDeterminate
            label={t(`deps.phase.${live?.phase ?? "resolving"}`, { name })}
            value={live?.received ?? 0}
            max={live?.total ?? null}
          />
        </div>
      </Notice>
    );
  }
  if (ready) {
    return (
      <Notice
        tone="success"
        title={ready.title}
        about={about}
        actions={[{ label: ready.label, primary: true, onClick: from(ready.onClick) }]}
        onDismiss={onDismiss}
      />
    );
  }
  if (failed) {
    return (
      <Notice
        tone="error"
        title={t("deps.failed", { name })}
        about={about}
        detail={failed.detail}
        actions={[{ label: t("common.retry"), primary: true, onClick: from(onInstall) }]}
        onDismiss={onDismiss}
      >
        {t("transcript.install.failed")}
      </Notice>
    );
  }
  const install = {
    label: t("transcript.install.action"),
    primary: true,
    onClick: from(onInstall),
  };
  return (
    <Notice
      title={title}
      about={about}
      actions={other ? [install, other] : [install]}
      onDismiss={onDismiss}
    >
      {children}
    </Notice>
  );
}

/** There are files with those names: one question for all of them. */
export function ConflictNotice({
  about,
  names,
  onAnswer,
  backToRow,
}: {
  about: string;
  names: string[];
  onAnswer: (replace: boolean) => void;
  backToRow: () => void;
}) {
  const { t } = useTranslation();
  const count = names.length;
  const answer = (replace: boolean) => () => {
    backToRow();
    onAnswer(replace);
  };
  return (
    <Notice
      tone="warning"
      title={t("transcript.conflict.title", { count })}
      about={about}
      actions={[
        {
          label: t("transcript.conflict.replace"),
          variant: "secondary",
          onClick: answer(true),
        },
        { label: t("transcript.conflict.discard"), onClick: answer(false) },
      ]}
    >
      <p>{t("transcript.conflict.body", { count })}</p>
      <Names names={names} />
    </Notice>
  );
}

/** A file of the catalog has the name of what was going to be saved. There is nothing to ask: it is
 * not replaced. */
export function InCatalogNotice({
  about,
  names,
  onRetry,
  onDismiss,
  children,
}: {
  about: string;
  names: string[];
  onRetry: () => void;
  onDismiss: () => void;
  children?: ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <Notice
      tone="error"
      title={t("error.in_catalog.title")}
      about={about}
      actions={[{ label: t("common.retry"), primary: true, onClick: onRetry }]}
      onDismiss={onDismiss}
    >
      {children}
      <p>{t("error.in_catalog.action")}</p>
      <Names names={names} />
    </Notice>
  );
}

const Names = ({ names }: { names: string[] }) => (
  <ul className={s.conflicts}>
    {names.map((name) => (
      <li key={name}>{name}</li>
    ))}
  </ul>
);
