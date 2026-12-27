import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import {
  AudioLines,
  BrushCleaning,
  Captions,
  ChevronLeft,
  ChevronRight,
  CircleAlert,
  Clock,
  Download,
  ExternalLink,
  FileText,
  FolderOpen,
  Languages,
  Library,
  Search,
  SearchX,
  Trash2,
  Video,
  X,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import type { HistoryItem, MediaKind, TranscriptJob, TranscriptStage } from "../../ipc/types";
import {
  BytesFigure,
  Button,
  Dialog,
  EmptyState,
  ErrorNotice,
  Figure,
  Icon,
  IconButton,
  Ledger,
  LedgerBody,
  LedgerCell,
  LedgerHead,
  LedgerHeaderCell,
  LedgerRow,
  Notice,
  ProgressDeterminate,
  SegmentedControl,
  Skeleton,
  TextField,
  Thumb,
  Tooltip,
  formatBytes,
  formatFiledDate,
  formatPercent,
} from "../../ui";
import { currentLocale } from "../../i18n";
import { openItem, showInFolder } from "../../app/native";
import { PAGE_SIZE, useHistory } from "../../store/history";
import { useNav } from "../../store/nav";
import { useReceive } from "../../store/receive";
import { type AddonId, depById, isInstalling, isPresent, isReady, useDeps } from "../../store/deps";
import { useTranscripts } from "../../store/transcripts";
import { useErrorFixes } from "../shared/errorFixes";
import { ScreenHeader } from "../shared/ScreenHeader";
import { depName, historyPresetName } from "../shared/labels";
import { SeqFigure } from "../shared/SeqFigure";
import screen from "../shared/screen.module.css";
import { focusUrlField } from "../receive/ingest";
import { TranscribeDialog } from "./TranscribeDialog";
import s from "./catalog.module.css";

type KindFilter = "all" | MediaKind;

export function CatalogScreen() {
  const { t } = useTranslation();
  const h = useHistory();
  const [query, setQuery] = useState(h.search);
  const [confirm, setConfirm] = useState<"all" | "missing" | null>(null);
  const [clearing, setClearing] = useState(false);

  useEffect(() => {
    void useHistory.getState().refresh();
  }, []);

  // debounce the search box
  useEffect(() => {
    if (query === useHistory.getState().search) return;
    const id = setTimeout(() => useHistory.getState().setSearch(query), 250);
    return () => clearTimeout(id);
  }, [query]);

  const missingOnly = confirm === "missing";
  const filtered = !!h.search.trim() || h.kind !== null;
  const first = h.page * PAGE_SIZE;
  const last = Math.min(h.total, first + h.items.length);

  return (
    <div className={screen.screen}>
      <ScreenHeader
        title={t("nav.catalog")}
        description={t("catalog.description")}
        actions={
          <>
            {h.missing > 0 && (
              <Button
                variant="ghost"
                leadingIcon={BrushCleaning}
                onClick={() => setConfirm("missing")}
              >
                {t("catalog.clearMissing", { count: h.missing })}
              </Button>
            )}
            <Button
              variant="ghost"
              leadingIcon={Trash2}
              disabled={h.total === 0 && !filtered}
              onClick={() => setConfirm("all")}
            >
              {t("catalog.clearAll")}
            </Button>
          </>
        }
      />

      <div className={screen.toolbar}>
        <TextField
          fieldClassName={screen.grow}
          label={t("catalog.search")}
          hideLabel
          type="search"
          leadingIcon={Search}
          placeholder={t("catalog.searchPlaceholder")}
          value={query}
          data-testid="catalog-search"
          onChange={(e) => setQuery(e.target.value)}
        />
        <SegmentedControl<KindFilter>
          label={t("catalog.kind")}
          value={h.kind ?? "all"}
          onChange={(k) => h.setKind(k === "all" ? null : k)}
          options={[
            { value: "all", label: t("catalog.kinds.all") },
            { value: "video", label: t("receive.video"), icon: Video },
            { value: "audio", label: t("receive.audio"), icon: AudioLines },
          ]}
        />
      </div>

      {h.status === "error" && h.error && (
        <ErrorNotice
          code={h.error.code}
          detail={h.error.detail}
          actions={[{ label: t("common.retry"), primary: true, onClick: () => void h.refresh() }]}
        />
      )}

      {(h.status === "idle" || h.status === "loading") && h.items.length === 0 ? (
        <Skeleton count={6} columns={[10, 44, 12, 8, 10]} />
      ) : h.items.length === 0 && h.status === "ready" ? (
        filtered ? (
          <EmptyState icon={SearchX} title={t("catalog.noResults.title")}>
            <p>{t("catalog.noResults.body")}</p>
          </EmptyState>
        ) : (
          <EmptyState
            icon={Library}
            title={t("catalog.empty.title")}
            actions={
              <Button
                variant="secondary"
                onClick={() => {
                  useNav.getState().navigate("receive");
                  focusUrlField();
                }}
              >
                {t("catalog.empty.action")}
              </Button>
            }
          >
            <p>{t("catalog.empty.body")}</p>
          </EmptyState>
        )
      ) : (
        h.items.length > 0 && (
          <>
            <Ledger caption={t("nav.catalog")} data-testid="catalog-ledger">
              <LedgerHead>
                <tr>
                  <LedgerHeaderCell>{t("catalog.col.title")}</LedgerHeaderCell>
                  <LedgerHeaderCell className={s.cSeq}>{t("ledger.col.seq")}</LedgerHeaderCell>
                  <LedgerHeaderCell className={s.cDate}>{t("catalog.col.date")}</LedgerHeaderCell>
                  <LedgerHeaderCell className={s.cPreset}>
                    {t("catalog.col.preset")}
                  </LedgerHeaderCell>
                  <LedgerHeaderCell numeric className={s.cSize}>
                    {t("catalog.col.size")}
                  </LedgerHeaderCell>
                  <LedgerHeaderCell className={s.cActions}>
                    <span className="visually-hidden">{t("ledger.col.actions")}</span>
                  </LedgerHeaderCell>
                </tr>
              </LedgerHead>
              <LedgerBody>
                {h.items.map((item) => (
                  <CatalogRow key={item.id} item={item} />
                ))}
              </LedgerBody>
            </Ledger>
            <nav className={s.pager} aria-label={t("catalog.pages")}>
              <span className={screen.muted}>
                <Figure value={`${first + 1}–${last}`} /> {t("catalog.of")}{" "}
                <Figure value={h.total} />
              </span>
              <IconButton
                icon={ChevronLeft}
                aria-label={t("catalog.prev")}
                disabled={h.page === 0}
                onClick={() => h.setPage(h.page - 1)}
              />
              <IconButton
                icon={ChevronRight}
                aria-label={t("catalog.next")}
                disabled={last >= h.total}
                onClick={() => h.setPage(h.page + 1)}
              />
            </nav>
          </>
        )
      )}

      <Dialog
        open={confirm !== null}
        onClose={() => setConfirm(null)}
        title={t(missingOnly ? "catalog.confirmMissing.title" : "catalog.confirm.title")}
        footer={
          <>
            <Button variant="ghost" onClick={() => setConfirm(null)}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="danger"
              loading={clearing}
              onClick={async () => {
                setClearing(true);
                try {
                  const store = useHistory.getState();
                  await (missingOnly ? store.clearMissing() : store.clearAll());
                } finally {
                  setClearing(false);
                  setConfirm(null);
                }
              }}
            >
              {t(missingOnly ? "catalog.confirmMissing.action" : "catalog.confirm.action")}
            </Button>
          </>
        }
      >
        <p>
          {missingOnly
            ? t("catalog.confirmMissing.body", { count: h.missing })
            : t("catalog.confirm.body")}
        </p>
      </Dialog>
    </div>
  );
}

/** The width that hides «Preajuste» in `catalog.module.css`. */
const NARROW = "(max-width: 1000px)";
const onWidth = (changed: () => void) => {
  const query = window.matchMedia(NARROW);
  query.addEventListener("change", changed);
  return () => query.removeEventListener("change", changed);
};

/** How many columns are on show: a cell that spans more than there are would add another. */
const useColumns = () => (useSyncExternalStore(onWidth, () => matchMedia(NARROW).matches) ? 5 : 6);

/** An add-on, or a language of the translator, is missing: how large it is, and the way to install
 * it and go on. */
function AddonNotice({
  id,
  run,
  item,
  onChooseLanguage,
  onDismiss,
  backToRow,
}: {
  id: AddonId;
  run: TranscriptJob;
  item: HistoryItem;
  onChooseLanguage: () => void;
  onDismiss: () => void;
  backToRow: () => void;
}) {
  const { t } = useTranslation();
  const locale = currentLocale();
  const name = depName(t, id);
  const addon = useDeps((st) => depById(st.report, id));
  const progress = useDeps((st) => st.progress[id]);
  const failed = useDeps((st) => st.errors[id]);
  const { pairs, size } = run.missing ?? { pairs: [], size: addon?.size };
  const waiting = useTranscripts((st) => st.waiting[item.id] === run.runId);
  const { retry, installAndRetry, giveUp } = useTranscripts.getState();
  const install = () => {
    backToRow();
    void installAndRetry(run).catch(() => {});
  };
  if (waiting) {
    const live = isInstalling(progress) ? progress : null;
    return (
      <Notice
        title={t(`transcript.install.working.${id}`)}
        about={item.title}
        actions={[
          {
            label: t("common.cancel"),
            onClick: () => {
              backToRow();
              void giveUp(run).catch(() => {});
            },
          },
        ]}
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
  // Installed meanwhile, for another file or from Add-ons.
  if (isReady(addon, pairs)) {
    const again = () => {
      backToRow();
      void retry(run).catch(() => {});
    };
    return (
      <Notice
        tone="success"
        title={t(`transcript.install.ready.${id}`)}
        about={item.title}
        actions={[
          {
            label: t(id === "translator" ? "transcript.translate" : "transcript.action"),
            primary: true,
            onClick: again,
          },
        ]}
        onDismiss={onDismiss}
      />
    );
  }
  if (failed) {
    return (
      <Notice
        tone="error"
        title={t("deps.failed", { name })}
        about={item.title}
        detail={failed.detail}
        actions={[{ label: t("common.retry"), primary: true, onClick: install }]}
        onDismiss={onDismiss}
      >
        {t("transcript.install.failed")}
      </Notice>
    );
  }
  return (
    <Notice
      title={
        id === "translator" && isPresent(addon)
          ? t("transcript.install.language")
          : t(`error.${id}_missing.title`)
      }
      about={item.title}
      actions={[
        { label: t("transcript.install.action"), primary: true, onClick: install },
        { label: t("fix.chooseLanguage"), onClick: onChooseLanguage },
      ]}
      onDismiss={onDismiss}
    >
      {id === "transcriber" && run.skipped && <p>{t(`error.${run.skipped}.title`)}.</p>}
      <p>
        {t(`transcript.install.body.${id === "translator" && !pairs.length ? "unknown" : id}`, {
          size: formatBytes(size, locale),
        })}
      </p>
      {id === "translator" && <p>{t("transcript.install.saved")}</p>}
    </Notice>
  );
}

/** A transcript that failed or found files in its way: what happened and what to do. */
function TranscriptNotice({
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
    const count = run.conflicts.length;
    return (
      <Notice
        tone="warning"
        title={t("transcript.conflict.title", { count })}
        about={item.title}
        actions={[
          {
            label: t("transcript.conflict.replace"),
            variant: "secondary",
            onClick: () => {
              backToRow();
              void resolve(run.runId, true);
            },
          },
          {
            label: t("transcript.conflict.discard"),
            onClick: () => {
              backToRow();
              void resolve(run.runId, false);
            },
          },
        ]}
      >
        <p>{t("transcript.conflict.body", { count })}</p>
        <ul className={s.conflicts}>
          {run.conflicts.map((name) => (
            <li key={name}>{name}</li>
          ))}
        </ul>
      </Notice>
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
      <AddonNotice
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
  const useless = code === "file_changed" || code === "no_speech";
  const actions =
    code === "no_captions" || code === "language_unsupported"
      ? [{ ...choose, primary: true }]
      : fixes(code, useless ? undefined : again, item.url);
  if (code === "translate_failed") actions.push(choose);
  if (code === "folder_not_writable") {
    actions.forEach((a) => (a.primary = false));
    actions.unshift({
      label: t("common.openFolder"),
      primary: true,
      onClick: () => void showInFolder(item.filepath).catch(() => {}),
    });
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

/** What a transcript is doing, in place of the path of the file, and why it takes its time. */
function TranscriptStatus({ run }: { run: TranscriptJob }) {
  const { t } = useTranslation();
  const stage = run.stage as Exclude<TranscriptStage, "conflict" | "done" | "error" | "canceled">;
  const translating = stage === "translating";
  const percent = formatPercent(run.progress, currentLocale());
  return (
    <>
      <span className={s.transcript}>
        <Icon icon={stage === "queued" ? Clock : translating ? Languages : Captions} size={13} />
        <span>
          <span role="status">
            <span className="visually-hidden">{run.title}: </span>
            {t(`transcript.stage.${stage}`)}
          </span>
          {run.progress !== null && (
            // not in the status: it would be read out at every step
            <span
              role="progressbar"
              aria-label={t(`transcript.${translating ? "translationNamed" : "progressNamed"}`, {
                title: run.title,
              })}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={Math.round(run.progress * 100)}
            >
              {` · ${percent}`}
            </span>
          )}
        </span>
      </span>
      {run.skipped && (
        <span className={s.skipped}>
          {run.skipped === "no_captions"
            ? t("transcript.noCaptions")
            : t(`error.${run.skipped}.title`)}
        </span>
      )}
    </>
  );
}

function CatalogRow({ item }: { item: HistoryItem }) {
  const { t } = useTranslation();
  const locale = currentLocale();
  const columns = useColumns();
  const button = useRef<HTMLButtonElement>(null);
  const backToRow = () => button.current?.focus();
  const run = useTranscripts((st) => st.byItem[item.id]);
  const [asking, setAsking] = useState(false);
  const stopped = run?.stage === "error" || run?.stage === "conflict";
  const working = run && !stopped;
  const redownload = () => {
    useNav.getState().navigate("receive");
    const rx = useReceive.getState();
    rx.setKind(item.kind);
    rx.setUrl(item.url);
    void rx.runProbe(item.url);
  };
  const row = (
    <LedgerRow
      tone={item.exists ? undefined : "muted"}
      className={stopped ? s.rowWithNotice : undefined}
      data-testid={`catalog-row-${item.id}`}
    >
      <LedgerCell>
        <div className={s.titleCell}>
          <Thumb
            src={item.thumbnail}
            width="4rem"
            fallback={item.kind === "audio" ? AudioLines : Video}
            className={item.exists ? undefined : s.thumbGone}
          />
          <div className={s.titleText}>
            <span className={item.exists ? s.title : s.titleGone} title={item.title}>
              {item.title}
            </span>
            {working ? (
              <TranscriptStatus run={run} />
            ) : item.exists ? (
              <span className={s.file} title={item.filepath}>
                {item.filepath}
              </span>
            ) : (
              <span className={s.gone}>
                <Icon icon={CircleAlert} size={13} />
                <span>{t("catalog.missing")}</span>
              </span>
            )}
          </div>
        </div>
      </LedgerCell>
      <LedgerCell muted className={s.cSeq}>
        <SeqFigure seq={item.seq} />
      </LedgerCell>
      <LedgerCell muted className={s.cDate}>
        {formatFiledDate(item.completedAt, locale)}
      </LedgerCell>
      <LedgerCell muted truncate className={s.cPreset}>
        {historyPresetName(t, item)}
      </LedgerCell>
      <LedgerCell numeric className={s.cSize}>
        <BytesFigure bytes={item.size} muted={!item.exists} />
      </LedgerCell>
      <LedgerCell>
        <div className={screen.actionsCell}>
          {item.exists && (
            <>
              <Tooltip align="end" content={t("ledger.action.open")}>
                <IconButton
                  icon={ExternalLink}
                  size="sm"
                  aria-label={t("ledger.action.openNamed", { title: item.title })}
                  onClick={() => void openItem({ kind: "history", id: item.id }).catch(() => {})}
                />
              </Tooltip>
              <Tooltip align="end" content={t("ledger.action.reveal")}>
                <IconButton
                  icon={FolderOpen}
                  size="sm"
                  aria-label={t("ledger.action.revealNamed", { title: item.title })}
                  onClick={() => void showInFolder(item.filepath).catch(() => {})}
                />
              </Tooltip>
            </>
          )}
          {item.transcript && (
            <Tooltip align="end" content={t("transcript.open")}>
              <IconButton
                icon={FileText}
                size="sm"
                aria-label={t("transcript.openNamed", { title: item.title })}
                onClick={() => void openItem({ kind: "transcript", id: item.id }).catch(() => {})}
              />
            </Tooltip>
          )}
          {(item.exists || working) && (
            // one button for both, so the keyboard focus stays on it
            <Tooltip align="end" content={t(working ? "transcript.cancel" : "transcript.action")}>
              <IconButton
                ref={button}
                icon={working ? X : Captions}
                size="sm"
                aria-label={t(working ? "transcript.cancelNamed" : "transcript.actionNamed", {
                  title: item.title,
                })}
                onClick={() =>
                  working ? void useTranscripts.getState().cancel(run.runId) : setAsking(true)
                }
              />
            </Tooltip>
          )}
          <Tooltip align="end" content={t("catalog.redownload")}>
            <IconButton
              icon={Download}
              size="sm"
              aria-label={t("catalog.redownloadNamed", { title: item.title })}
              onClick={redownload}
            />
          </Tooltip>
          <Tooltip align="end" content={t("catalog.delete")}>
            <IconButton
              icon={Trash2}
              size="sm"
              aria-label={t("catalog.deleteNamed", { title: item.title })}
              onClick={() => void useHistory.getState().remove(item.id)}
            />
          </Tooltip>
        </div>
        <TranscribeDialog item={item} open={asking} onClose={() => setAsking(false)} />
      </LedgerCell>
    </LedgerRow>
  );
  if (!run || !stopped) return row;
  return (
    <>
      {row}
      <LedgerRow data-testid={`catalog-transcript-${item.id}`}>
        <LedgerCell colSpan={columns} className={s.noticeCell}>
          <TranscriptNotice
            run={run}
            item={item}
            onChooseLanguage={() => {
              // The dialog gives the focus back to where it was.
              backToRow();
              setAsking(true);
            }}
            backToRow={backToRow}
          />
        </LedgerCell>
      </LedgerRow>
    </>
  );
}
