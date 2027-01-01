import { useTranslation } from "react-i18next";
import { showInFolder } from "../../ipc/native";
import { currentLocale } from "../../i18n";
import type { HistoryItem, SeparationJob } from "../../ipc/types";
import { depById, isPresent, useDeps } from "../../store/deps";
import { useSeparations } from "../../store/separations";
import { ErrorNotice, Notice, formatBytes, type NoticeAction } from "../../ui";
import { useErrorFixes } from "../shared/errorFixes";
import { AddonNotice, ConflictNotice, InCatalogNotice } from "./Notices";
import { useSeparationOptions } from "./useSeparationOptions";

interface Props {
  run: SeparationJob;
  item: HistoryItem;
  /** Moves the focus to the entry, since answering takes this notice away. */
  backToRow: () => void;
}

/** A separation that failed or found files in its way: what happened and what to do. */
export function SeparationNotice({ run, item, backToRow }: Props) {
  const { t } = useTranslation();
  const fixes = useErrorFixes();
  const { start, retry, resolve, cancel } = useSeparations.getState();
  if (run.stage === "conflict") {
    return (
      <ConflictNotice
        about={item.title}
        names={run.conflicts}
        onAnswer={(replace) => void resolve(run.runId, replace)}
        backToRow={backToRow}
      />
    );
  }
  if (!run.error) return null;
  const { code, detail } = run.error;
  if (code === "separator_missing") {
    return <MissingNotice run={run} item={item} backToRow={backToRow} />;
  }
  const dismiss = () => {
    backToRow();
    void cancel(run.runId);
  };
  const again = () => {
    backToRow();
    void retry(run).catch(() => {});
  };
  if (code === "in_catalog") {
    return (
      <InCatalogNotice
        about={item.title}
        names={run.conflicts}
        onRetry={again}
        onDismiss={dismiss}
      />
    );
  }
  if (code === "separate_failed" && run.quality === "best") {
    const fast = () => {
      backToRow();
      void start({ itemId: item.id, outputs: run.outputs, quality: "fast" }).catch(() => {});
    };
    return (
      <Notice
        tone="error"
        title={t("error.separate_failed.title")}
        about={item.title}
        detail={detail}
        actions={[
          { label: t("common.retry"), primary: true, onClick: again },
          { label: t("separate.useFast"), onClick: fast },
        ]}
        onDismiss={dismiss}
      >
        {t("separate.bestFailed")}
      </Notice>
    );
  }
  const folder: NoticeAction = {
    label: t("common.openFolder"),
    primary: true,
    onClick: () => void showInFolder(item.filepath).catch(() => {}),
  };
  const useless = code === "file_changed" || code === "no_audio";
  // It is saved next to the file: another folder in Ajustes changes nothing.
  const place = code === "folder_not_writable" || code === "disk_full";
  const actions = place
    ? [folder, { label: t("common.retry"), onClick: again }]
    : fixes(code, useless ? undefined : again, item.url ?? undefined);
  return (
    <ErrorNotice
      code={code}
      about={item.title}
      detail={detail}
      actions={actions}
      onDismiss={dismiss}
    />
  );
}

function MissingNotice({ run, item, backToRow }: Props) {
  const { t } = useTranslation();
  const present = useDeps((st) => isPresent(depById(st.report, "separator")));
  const waiting = useSeparations((st) => st.waiting[item.id] === run.runId);
  const best = useSeparationOptions(item.id, present && !waiting).options?.best;
  const { retry, installAndRetry, giveUp, cancel } = useSeparations.getState();
  const ready = present && (run.quality === "fast" || best === "ready");
  return (
    <AddonNotice
      id="separator"
      about={item.title}
      title={present ? t("separate.install.best") : t("error.separator_missing.title")}
      working={waiting ? t("separate.install.working") : null}
      ready={
        ready
          ? {
              title: t("separate.install.ready"),
              label: t("separate.start"),
              onClick: () => void retry(run).catch(() => {}),
            }
          : null
      }
      onInstall={() => void installAndRetry(run).catch(() => {})}
      onGiveUp={() => void giveUp(run).catch(() => {})}
      onDismiss={() => {
        backToRow();
        void cancel(run.runId);
      }}
      backToRow={backToRow}
    >
      <p>{t("separate.install.body", { size: formatBytes(run.missing, currentLocale()) })}</p>
    </AddonNotice>
  );
}
