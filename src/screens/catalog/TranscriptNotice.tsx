import { useTranslation } from "react-i18next";
import { currentLocale } from "../../i18n";
import { showInFolder } from "../../ipc/native";
import type { HistoryItem, TranscriptJob } from "../../ipc/types";
import { depById, isPresent, isReady, useDeps } from "../../store/deps";
import { useTranscripts } from "../../store/transcripts";
import { ErrorNotice, Notice, formatBytes } from "../../ui";
import { useErrorFixes } from "../shared/errorFixes";
import { AddonNotice, ConflictNotice, InCatalogNotice } from "./Notices";

/** What a transcript can't go on without: the transcriber, the translator or languages of it. */
function MissingNotice({
  id,
  run,
  item,
  onChooseLanguage,
  onDismiss,
  backToRow,
}: {
  id: "transcriber" | "translator";
  run: TranscriptJob;
  item: HistoryItem;
  onChooseLanguage: () => void;
  onDismiss: () => void;
  backToRow: () => void;
}) {
  const { t } = useTranslation();
  const addon = useDeps((st) => depById(st.report, id));
  const { pairs, size } = run.missing ?? { pairs: [], size: addon?.size };
  const waiting = useTranscripts((st) => st.waiting[item.id] === run.runId);
  const { retry, installAndRetry, giveUp } = useTranscripts.getState();
  return (
    <AddonNotice
      id={id}
      about={item.title}
      title={
        id === "translator" && isPresent(addon)
          ? t("transcript.install.language")
          : t(`error.${id}_missing.title`)
      }
      working={waiting ? t(`transcript.install.working.${id}`) : null}
      ready={
        isReady(addon, pairs)
          ? {
              title: t(`transcript.install.ready.${id}`),
              label: t(id === "translator" ? "transcript.translate" : "transcript.action"),
              onClick: () => void retry(run).catch(() => {}),
            }
          : null
      }
      other={{ label: t("fix.chooseLanguage"), onClick: onChooseLanguage }}
      onInstall={() => void installAndRetry(run).catch(() => {})}
      onGiveUp={() => void giveUp(run).catch(() => {})}
      onDismiss={onDismiss}
      backToRow={backToRow}
    >
      {id === "transcriber" && run.skipped && <p>{t(`error.${run.skipped}.title`)}.</p>}
      <p>
        {t(`transcript.install.body.${id === "translator" && !pairs.length ? "unknown" : id}`, {
          size: formatBytes(size, currentLocale()),
        })}
      </p>
      {id === "translator" && <p>{t("transcript.install.saved")}</p>}
    </AddonNotice>
  );
}

/** A transcript that failed or found files in its way: what happened and what to do. */
export function TranscriptNotice({
  run,
  item,
  onChooseLanguage,
  backToRow,
}: {
  run: TranscriptJob;
  item: HistoryItem;
  onChooseLanguage: () => void;
  /** Moves the focus to the entry, since answering takes this notice away. */
  backToRow: () => void;
}) {
  const { t } = useTranslation();
  const fixes = useErrorFixes();
  const { retry, resolve, cancel } = useTranscripts.getState();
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
  const dismiss = () => {
    backToRow();
    void cancel(run.runId);
  };
  if (code === "transcriber_missing" || code === "translator_missing") {
    return (
      <MissingNotice
        id={code === "translator_missing" ? "translator" : "transcriber"}
        run={run}
        item={item}
        onChooseLanguage={onChooseLanguage}
        onDismiss={dismiss}
        backToRow={backToRow}
      />
    );
  }
  const again = () => {
    backToRow();
    void retry(run).catch(() => {});
  };
  if (code === "in_catalog") {
    return (
      <InCatalogNotice about={item.title} names={run.conflicts} onRetry={again} onDismiss={dismiss}>
        {run.onlyVideo && <p>{t("transcript.captioned.saved")}</p>}
      </InCatalogNotice>
    );
  }
  const retries = code === "file_changed" || code === "no_speech" ? undefined : again;
  const folder = {
    label: t("common.openFolder"),
    primary: true,
    onClick: () => void showInFolder(item.filepath).catch(() => {}),
  };
  if (run.onlyVideo && code !== "video_failed") {
    // What each code says to do is about a download, or about a text that is not saved.
    const place = code === "folder_not_writable" || code === "disk_full";
    return (
      <Notice
        tone="error"
        title={t(`error.${code}.title`)}
        about={item.title}
        detail={detail}
        actions={
          place ? [folder, { label: t("common.retry"), onClick: again }] : fixes(code, retries)
        }
        onDismiss={dismiss}
      >
        {t("transcript.captioned.saved")}
      </Notice>
    );
  }
  if (code === "transcribe_failed" && run.source === "local") {
    // What yt-dlp can't fix.
    return (
      <Notice
        tone="error"
        title={t("error.transcribe_failed.title")}
        about={item.title}
        detail={detail}
        actions={[{ label: t("common.retry"), primary: true, onClick: again }]}
        onDismiss={dismiss}
      >
        {t("transcript.localFailed")}
      </Notice>
    );
  }
  const choose = { label: t("fix.chooseLanguage"), onClick: onChooseLanguage };
  if (code === "same_language") {
    // Not a failure: there was nothing to translate.
    return (
      <Notice
        title={t("error.same_language.title")}
        about={item.title}
        actions={[choose]}
        onDismiss={dismiss}
      >
        {t("error.same_language.action")}
      </Notice>
    );
  }
  const actions =
    code === "no_captions" || code === "language_unsupported"
      ? [{ ...choose, primary: true }]
      : fixes(code, retries, item.url ?? undefined);
  if (code === "translate_failed") actions.push(choose);
  if (code === "folder_not_writable") {
    actions.forEach((a) => (a.primary = false));
    actions.unshift(folder);
  }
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
