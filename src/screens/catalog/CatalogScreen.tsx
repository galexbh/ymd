import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type ReactNode,
  type RefObject,
} from "react";
import { flushSync } from "react-dom";
import {
  Album as AlbumIcon,
  AudioLines,
  BrushCleaning,
  Captions,
  ChevronLeft,
  ChevronRight,
  CircleAlert,
  Clock,
  Download,
  ExternalLink,
  FilePlus,
  FileText,
  FolderOpen,
  Languages,
  Library,
  ListChecks,
  ListMinus,
  ListPlus,
  MicVocal,
  Pencil,
  Plus,
  Search,
  SearchX,
  Send,
  Split,
  Trash2,
  Video,
  X,
  type LucideIcon,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import type {
  DepId,
  HistoryItem,
  KaraokePrep,
  KaraokePrepStage,
  MediaKind,
  SeparationJob,
  SeparationStage,
  TelegramSend,
  TelegramSendStage,
  TranscriptJob,
  TranscriptStage,
} from "../../ipc/types";
import {
  BytesFigure,
  Button,
  Checkbox,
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
  Menu,
  Notice,
  SegmentedControl,
  Skeleton,
  TextField,
  Thumb,
  Tooltip,
  formatBytes,
  formatEta,
  formatFiledDate,
  formatPercent,
  useToasts,
  type MenuItem,
} from "../../ui";
import { currentLocale } from "../../i18n";
import { openItem, showInFolder } from "../../app/native";
import { api, toCommandError } from "../../ipc/commands";
import { useAlbums } from "../../store/albums";
import { PAGE_SIZE, useHistory } from "../../store/history";
import { useNav } from "../../store/nav";
import { useReceive } from "../../store/receive";
import { depById, hasKaraoke, isPresent, isReady, useDeps } from "../../store/deps";
import { toReview, useKaraoke } from "../../store/karaoke";
import { SELECTED_MOST, useSelection, type Selected } from "../../store/selection";
import { useSeparations } from "../../store/separations";
import { API_LIMIT, useTelegram } from "../../store/telegram";
import { useTranscripts } from "../../store/transcripts";
import { useErrorFixes } from "../shared/errorFixes";
import { ScreenHeader } from "../shared/ScreenHeader";
import { historyPresetName, limitSize } from "../shared/labels";
import { SeqFigure } from "../shared/SeqFigure";
import screen from "../shared/screen.module.css";
import { PrepareDialog } from "../karaoke/PrepareDialog";
import { PrepNotice } from "../karaoke/PrepNotice";
import { focusUrlField } from "../receive/ingest";
import { useAddFiles } from "./added";
import { AlbumNameDialog, DeleteAlbumDialog, ItemAlbumsDialog } from "./AlbumDialogs";
import { AlbumStrip } from "./AlbumStrip";
import { AddonNotice, ConflictNotice, InCatalogNotice } from "./Notices";
import { SelectionBar } from "./SelectionBar";
import { SeparateDialog } from "./SeparateDialog";
import { SeparationNotice } from "./SeparationNotice";
import { TelegramNotice } from "./TelegramNotice";
import { TranscribeDialog } from "./TranscribeDialog";
import s from "./catalog.module.css";

type KindFilter = "all" | MediaKind;

export function CatalogScreen() {
  const { t } = useTranslation();
  const h = useHistory();
  const [query, setQuery] = useState(h.search);
  const [confirm, setConfirm] = useState<"all" | "missing" | null>(null);
  const [clearing, setClearing] = useState(false);
  const albums = useAlbums((st) => st.albums);
  const album = albums?.find((one) => one.id === h.album);
  const [asking, setAsking] = useState<"create" | "rename" | "delete" | null>(null);

  useEffect(() => {
    void useHistory.getState().refresh();
    void useAlbums.getState().load();
  }, []);

  // An album that is gone has nothing to show.
  const isGone = h.album !== null && albums !== null && !album;
  useEffect(() => {
    if (isGone) useHistory.getState().setAlbum(null);
  }, [isGone]);

  // debounce the search box
  useEffect(() => {
    if (query === useHistory.getState().search) return;
    const id = setTimeout(() => useHistory.getState().setSearch(query), 250);
    return () => clearTimeout(id);
  }, [query]);
  // What is added shows, whatever was being looked for.
  useEffect(
    () =>
      useHistory.subscribe((now, was) => {
        if (now.adding < was.adding) setQuery(now.search);
      }),
    [],
  );

  const missingOnly = confirm === "missing";
  const filtered = !!h.search.trim() || h.kind !== null;
  const isEmpty = h.status === "ready" && h.items.length === 0 && !filtered && h.album === null;

  const add = useAddFiles();
  // Nobody can press it while it works, and with the first file it goes from the card to the header:
  // the focus stays on it.
  const addRef = useRef<HTMLButtonElement>(null);
  const asked = useRef(false);
  useEffect(() => {
    if (h.adding || !asked.current) return;
    if (document.activeElement === document.body) addRef.current?.focus();
    asked.current = isEmpty;
  }, [h.adding, isEmpty]);
  const addButton = (
    <Button
      ref={addRef}
      leadingIcon={FilePlus}
      loading={h.adding > 0}
      data-testid="catalog-add"
      onClick={() => {
        asked.current = true;
        void add(api.filesAdd, h.album);
      }}
    >
      {t("catalog.add.action")}
    </Button>
  );

  // What had the focus goes when an album is left, and «Nuevo álbum» moves with the first one.
  const heading = useRef<HTMLHeadingElement>(null);
  const newRef = useRef<HTMLButtonElement>(null);
  const focusOn = useRef<"heading" | "new" | null>(null);
  useEffect(() => {
    // Nothing gets it under a dialog.
    if (asking) return;
    const isLost = document.activeElement === document.body;
    if (focusOn.current === "heading") heading.current?.focus({ preventScroll: true });
    else if (focusOn.current === "new" && isLost) newRef.current?.focus();
    focusOn.current = null;
  }, [h.album, asking]);
  const leave = () => {
    focusOn.current = "heading";
    h.setAlbum(null);
  };

  const selected = useSelection((st) => st.items);
  const isSelecting = selected !== null;
  const selectRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!isSelecting) return;
    const leave = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || document.querySelector("dialog[open]")) return;
      // The first one clears what is being looked for.
      const at = e.target;
      if (at instanceof HTMLInputElement && at.type === "search" && at.value) return;
      useSelection.getState().end();
    };
    window.addEventListener("keydown", leave);
    return () => {
      window.removeEventListener("keydown", leave);
      // The boxes and the bar are gone, and the focus may have been there.
      for (const place of [selectRef, heading]) {
        if (document.activeElement === document.body) place.current?.focus({ preventScroll: true });
      }
    };
  }, [isSelecting]);
  // There is nothing to select in it.
  useEffect(() => {
    if (isEmpty) useSelection.getState().end();
  }, [isEmpty]);

  const newAlbum = (
    <Button
      ref={newRef}
      variant="ghost"
      leadingIcon={Plus}
      data-testid="album-new"
      onClick={() => setAsking("create")}
    >
      {t("catalog.album.new")}
    </Button>
  );
  const first = h.page * PAGE_SIZE;
  const last = Math.min(h.total, first + h.items.length);

  return (
    <div className={screen.screen}>
      <ScreenHeader
        headingRef={heading}
        title={album?.name ?? t("nav.catalog")}
        back={album && { label: t("catalog.album.back"), onClick: leave }}
        description={
          album
            ? album.count > 0
              ? t("catalog.album.about", { count: album.count })
              : t("catalog.album.aboutEmpty")
            : t("catalog.description")
        }
        actions={
          album ? (
            <>
              <Button variant="ghost" leadingIcon={Pencil} onClick={() => setAsking("rename")}>
                {t("catalog.album.rename")}
              </Button>
              <Button variant="ghost" leadingIcon={Trash2} onClick={() => setAsking("delete")}>
                {t("catalog.album.delete")}
              </Button>
              {addButton}
            </>
          ) : (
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
              {!isEmpty && addButton}
            </>
          )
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
        <Button
          ref={selectRef}
          variant="ghost"
          leadingIcon={ListChecks}
          aria-pressed={isSelecting}
          disabled={!isSelecting && h.items.length === 0}
          data-testid="catalog-select"
          onClick={() => {
            const { begin, end } = useSelection.getState();
            if (isSelecting) end();
            else begin();
          }}
        >
          {t("catalog.select.action")}
        </Button>
        {albums?.length === 0 && newAlbum}
      </div>

      {albums && albums.length > 0 && (
        <AlbumStrip albums={albums} open={h.album} onOpen={h.setAlbum}>
          {newAlbum}
        </AlbumStrip>
      )}

      {h.status === "error" && h.error && (
        <ErrorNotice
          code={h.error.code}
          detail={h.error.detail}
          actions={[
            {
              label: t("common.retry"),
              primary: true,
              onClick: () => {
                void h.refresh();
                void useAlbums.getState().load();
              },
            },
          ]}
        />
      )}

      {(h.status === "idle" || h.status === "loading") && h.items.length === 0 ? (
        <Skeleton count={6} columns={[10, 44, 12, 8, 10]} />
      ) : h.items.length === 0 && h.status === "ready" ? (
        filtered ? (
          <EmptyState icon={SearchX} title={t("catalog.noResults.title")}>
            <p>{t("catalog.noResults.body")}</p>
          </EmptyState>
        ) : h.album !== null ? (
          <EmptyState
            icon={AlbumIcon}
            title={t("catalog.album.empty.title")}
            actions={
              <Button variant="secondary" onClick={leave}>
                {t("catalog.album.back")}
              </Button>
            }
          >
            <p>{t("catalog.album.empty.body")}</p>
          </EmptyState>
        ) : (
          <EmptyState
            icon={Library}
            title={t("catalog.empty.title")}
            actions={
              <>
                <Button
                  variant="secondary"
                  onClick={() => {
                    useNav.getState().navigate("receive");
                    focusUrlField();
                  }}
                >
                  {t("catalog.empty.action")}
                </Button>
                {addButton}
              </>
            }
          >
            <p>{t("catalog.empty.body")}</p>
          </EmptyState>
        )
      ) : (
        h.items.length > 0 && (
          <>
            <Ledger caption={album?.name ?? t("nav.catalog")} data-testid="catalog-ledger">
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
                  <CatalogRow key={item.id} item={item} album={h.album} selected={selected} />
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

      {selected && <SelectionBar selected={selected} album={album} />}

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
                  flushSync(() => setConfirm(null));
                  // The button that asked is off, or gone: there is nothing left for it.
                  if (document.activeElement === document.body) {
                    heading.current?.focus({ preventScroll: true });
                  }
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
      {(asking === "create" || (asking === "rename" && album)) && (
        <AlbumNameDialog
          album={asking === "rename" ? album : undefined}
          onClose={() => {
            focusOn.current = "new";
            setAsking(null);
          }}
        />
      )}
      {asking === "delete" && album && (
        <DeleteAlbumDialog
          album={album}
          onClose={() => setAsking(null)}
          onDeleted={() => {
            setAsking(null);
            leave();
          }}
        />
      )}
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

/** What is being done with a file, in place of its path. */
function RunStatus({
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

/** What a transcript is doing, and why it takes its time. */
function TranscriptStatus({ run }: { run: TranscriptJob }) {
  const { t } = useTranslation();
  const { title } = run;
  const stage = run.stage as Exclude<TranscriptStage, "conflict" | "done" | "error" | "canceled">;
  const translating = stage === "translating";
  const waiting = stage === "queued" && run.onlyVideo;
  return (
    <RunStatus
      title={title}
      icon={stage === "queued" ? Clock : translating ? Languages : Captions}
      stage={t(waiting ? "transcript.captioned.queued" : `transcript.stage.${stage}`)}
      progress={run.progress}
      label={t(
        stage === "burning"
          ? "transcript.captioned.progressNamed"
          : `transcript.${translating ? "translationNamed" : "progressNamed"}`,
        { title },
      )}
    >
      {run.skipped &&
        !run.onlyVideo &&
        (run.skipped === "no_captions"
          ? t("transcript.noCaptions")
          : t(`error.${run.skipped}.title`))}
    </RunStatus>
  );
}

/** What a separation is doing, and how much is left. */
function SeparationStatus({ run }: { run: SeparationJob }) {
  const { t } = useTranslation();
  const { title } = run;
  const stage = run.stage as Exclude<SeparationStage, "conflict" | "done" | "error" | "canceled">;
  return (
    <RunStatus
      title={title}
      icon={stage === "queued" ? Clock : Split}
      stage={t(`separate.stage.${stage}`)}
      progress={run.progress}
      label={t("separate.progressNamed", { title })}
    >
      {run.eta !== null && t("separate.left", { time: formatEta(run.eta) })}
    </RunStatus>
  );
}

/** How the preparation of a song is going, and how much is left. */
function PrepStatus({ run }: { run: KaraokePrep }) {
  const { t } = useTranslation();
  const { title } = run;
  const stage = run.stage as Exclude<KaraokePrepStage, "done" | "error" | "canceled">;
  return (
    <RunStatus
      title={title}
      icon={stage === "queued" ? Clock : MicVocal}
      stage={t(`karaoke.stage.${stage}`)}
      progress={run.progress}
      label={t("karaoke.progressNamed", { title })}
    >
      {run.eta !== null && t("karaoke.left", { time: formatEta(run.eta) })}
    </RunStatus>
  );
}

/** How a file for Telegram is going, and in how many parts. */
function SendStatus({ run }: { run: TelegramSend }) {
  const { t } = useTranslation();
  const { title } = run;
  const stage = run.stage as Exclude<TelegramSendStage, "done" | "error" | "canceled">;
  return (
    <RunStatus
      title={title}
      icon={stage === "queued" || stage === "waiting" ? Clock : Send}
      stage={t(`telegram.send.stage.${stage}`)}
      progress={run.progress}
      label={t("telegram.send.progressNamed", { title })}
    >
      {run.parts > 1 && t("telegram.send.parts", { count: run.parts })}
    </RunStatus>
  );
}

/** It failed or asks something: a notice under the row says it. */
const isStopped = <T extends { stage: string }>(
  run: T | undefined,
): run is T & { stage: "error" | "conflict" } =>
  run?.stage === "error" || run?.stage === "conflict";

/** Gives the focus of a row that goes, out of its album or of the catalog, to the one next to it. */
function useFocusAfter(menu: RefObject<HTMLButtonElement | null>) {
  useLayoutEffect(() => {
    const row = menu.current?.closest("tr");
    return () => {
      const from = document.activeElement;
      if (!(from instanceof HTMLElement) || !row?.contains(from)) return;
      const same = ["[aria-haspopup=menu]", "[data-select]:enabled"].find((one) =>
        from.matches(one),
      );
      if (!same) return;
      const all = [...document.querySelectorAll<HTMLElement>(`tbody ${same}`)];
      const at = all.indexOf(from);
      (all[at + 1] ?? all[at - 1] ?? document.querySelector("h1"))?.focus();
    };
  }, [menu]);
}

function CatalogRow({
  item,
  album,
  selected,
}: {
  item: HistoryItem;
  album: number | null;
  /** null while nothing is being selected */
  selected: Selected | null;
}) {
  const { t } = useTranslation();
  const locale = currentLocale();
  const columns = useColumns();
  const menu = useRef<HTMLButtonElement>(null);
  const backToRow = () => menu.current?.focus();
  useFocusAfter(menu);
  // Without the add-on nothing of it shows.
  const separator = useDeps((st) => isPresent(depById(st.report, "separator")));
  const transcript = useTranscripts((st) => st.byItem[item.id]);
  const separation = useSeparations((st) => st.byItem[item.id]);
  const send = useTelegram((st) => st.byItem[item.id]);
  const telegram = useTelegram((st) => (st.status?.stage === "on" ? st.status : null));
  // Without a site there have to be programs for it, and not every system has them.
  const writes = useDeps((st) => {
    const has = (id: DepId) => !!depById(st.report, id)?.canInstall;
    const fromText = item.transcript && (item.kind === "video" || has("translator"));
    return item.url !== null || has("transcriber") || fromText;
  });
  const karaoke = useDeps((st) => hasKaraoke(st.report));
  const song = useKaraoke((st) => st.songs?.find((one) => one.itemId === item.id));
  const prep = useKaraoke((st) => st.byItem[item.id]);
  const [asking, setAsking] = useState<"transcript" | "separation" | "karaoke" | "albums" | null>(
    null,
  );
  const transcribing = transcript && !isStopped(transcript) ? transcript : null;
  const separating = separation && !isStopped(separation) ? separation : null;
  const sending = send && !isStopped(send) ? send : null;
  const preparing = prep && !isStopped(prep) ? prep : null;
  const notices = [transcript, separation, prep, send].filter((run) => isStopped(run)).length;
  // With its text saved, only the video is canceled.
  const transcriptName = transcribing?.onlyVideo
    ? ("transcript.captioned" as const)
    : ("transcript" as const);
  const stopTranscript = () => void useTranscripts.getState().cancel(transcribing!.runId);
  const stopSeparation = () => void useSeparations.getState().cancel(separating!.runId);
  const stopPrep = () => void useKaraoke.getState().cancel(preparing!.runId);
  const stopSend = () => void useTelegram.getState().cancel(sending!.runId);
  // Some can wait their turn: the button is for the one at work, and the menu has them all.
  const underWay = [
    separating && { run: separating, name: "separate" as const, stop: stopSeparation },
    transcribing && { run: transcribing, name: transcriptName, stop: stopTranscript },
    preparing && { run: preparing, name: "karaoke" as const, stop: stopPrep },
    sending && { run: sending, name: "telegram.send" as const, stop: stopSend },
  ].filter((work) => !!work);
  const atWork: (typeof underWay)[number] | undefined =
    underWay.find(({ run }) => run.stage !== "queued") ?? underWay[0];
  const { url } = item;
  const redownload = (link: string) => () => {
    useNav.getState().navigate("receive");
    const rx = useReceive.getState();
    rx.setKind(item.kind);
    rx.setUrl(link);
    void rx.runProbe(link);
  };
  const sing = () => {
    if (song) useNav.getState().openSong(toReview(song) ? "lyrics" : "before", item.id);
    else setAsking("karaoke");
  };
  const takeOut = async (id: number) => {
    try {
      await useAlbums.getState().change({ itemIds: [item.id], add: [], remove: [id] });
      await useHistory.getState().refresh();
    } catch (e) {
      const { code, detail } = toCommandError(e);
      useToasts.getState().push({ tone: "error", title: t(`error.${code}.title`), body: detail });
    }
  };
  const { title } = item;
  const tooLarge = telegram && item.size !== null && item.size > telegram.fileLimit;
  const actions: (MenuItem | false | null)[] = [
    item.transcript && {
      label: t("transcript.open"),
      icon: FileText,
      onSelect: () => void openItem({ kind: "transcript", id: item.id }).catch(() => {}),
    },
    transcribing
      ? { label: t(`${transcriptName}.cancel`), icon: X, onSelect: stopTranscript }
      : item.exists &&
        writes && {
          label: t("transcript.action"),
          icon: Captions,
          onSelect: () => setAsking("transcript"),
        },
    separating
      ? { label: t("separate.cancel"), icon: X, onSelect: stopSeparation }
      : separator &&
        item.exists && {
          label: t("separate.action"),
          icon: Split,
          onSelect: () => setAsking("separation"),
        },
    preparing
      ? { label: t("karaoke.cancel"), icon: X, onSelect: stopPrep }
      : karaoke &&
        // What was prepared can be sung without the file.
        (item.exists || !!song) && { label: t("karaoke.sing"), icon: MicVocal, onSelect: sing },
    sending
      ? { label: t("telegram.send.cancel"), icon: X, onSelect: stopSend }
      : telegram &&
        item.exists && {
          label: t("telegram.send.action"),
          icon: Send,
          // Telegram takes a long audio in parts, and a video has no use cut.
          disabled: tooLarge && item.kind === "video" ? true : undefined,
          hint: !tooLarge
            ? undefined
            : item.kind === "video"
              ? t(
                  telegram.api !== "on" && item.size! <= API_LIMIT
                    ? "telegram.send.needsApi"
                    : "telegram.send.tooLarge",
                  { size: limitSize(telegram.fileLimit) },
                )
              : t("telegram.send.parts", { count: Math.ceil(item.size! / telegram.partSize) }),
          onSelect: () =>
            void useTelegram
              .getState()
              .send(item.id)
              .catch(() => {}),
        },
    { label: t("catalog.album.add"), icon: ListPlus, onSelect: () => setAsking("albums") },
    album !== null && {
      label: t("catalog.album.remove"),
      icon: ListMinus,
      onSelect: () => void takeOut(album),
    },
    url !== null && {
      label: t("catalog.redownload"),
      icon: Download,
      onSelect: redownload(url),
    },
    {
      label: t("catalog.delete"),
      icon: Trash2,
      onSelect: () => void useHistory.getState().remove(item.id),
    },
  ];
  const row = (
    <LedgerRow
      tone={item.exists ? undefined : "muted"}
      className={notices > 0 ? s.rowWithNotice : undefined}
      data-testid={`catalog-row-${item.id}`}
    >
      <LedgerCell>
        <div className={s.titleCell}>
          {selected && (
            <Checkbox
              className={s.select}
              label={
                <span className="visually-hidden">{t("catalog.select.named", { title })}</span>
              }
              checked={selected.has(item.id)}
              disabled={selected.size >= SELECTED_MOST && !selected.has(item.id)}
              data-select=""
              onCheckedChange={(isIn) => useSelection.getState().put(item, isIn)}
            />
          )}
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
            {atWork ? (
              <>
                {transcribing && <TranscriptStatus run={transcribing} />}
                {separating && <SeparationStatus run={separating} />}
                {preparing && <PrepStatus run={preparing} />}
                {sending && <SendStatus run={sending} />}
              </>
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
          {atWork && (
            <Tooltip align="end" content={t(`${atWork.name}.cancel`)}>
              <IconButton
                icon={X}
                size="sm"
                aria-label={t(`${atWork.name}.cancelNamed`, { title })}
                onClick={() => {
                  // The button goes with the work.
                  backToRow();
                  atWork.stop();
                }}
              />
            </Tooltip>
          )}
          {item.exists && (
            <>
              <Tooltip align="end" content={t("ledger.action.open")}>
                <IconButton
                  icon={ExternalLink}
                  size="sm"
                  aria-label={t("ledger.action.openNamed", { title })}
                  onClick={() => void openItem({ kind: "history", id: item.id }).catch(() => {})}
                />
              </Tooltip>
              <Tooltip align="end" content={t("ledger.action.reveal")}>
                <IconButton
                  icon={FolderOpen}
                  size="sm"
                  aria-label={t("ledger.action.revealNamed", { title })}
                  onClick={() => void showInFolder(item.filepath).catch(() => {})}
                />
              </Tooltip>
            </>
          )}
          <Menu
            ref={menu}
            label={t("catalog.moreNamed", { title })}
            tooltip={t("catalog.more")}
            items={actions.filter((action) => !!action)}
          />
        </div>
        <TranscribeDialog
          item={item}
          open={asking === "transcript"}
          onClose={() => setAsking(null)}
        />
        <SeparateDialog
          item={item}
          open={asking === "separation"}
          onClose={() => setAsking(null)}
        />
        <PrepareDialog item={asking === "karaoke" ? item : null} onClose={() => setAsking(null)} />
        {asking === "albums" && (
          <ItemAlbumsDialog
            items={[item]}
            about={title}
            onClose={() => setAsking(null)}
            onSaved={() => {
              // The row can go with its entry. The focus has to be in it before, not in the dialog.
              flushSync(() => setAsking(null));
              void useHistory.getState().refresh();
            }}
          />
        )}
      </LedgerCell>
    </LedgerRow>
  );
  if (notices === 0) return row;
  return (
    <>
      {row}
      {isStopped(transcript) && (
        <LedgerRow
          className={
            isStopped(separation) || isStopped(prep) || isStopped(send)
              ? s.rowWithNotice
              : undefined
          }
          data-testid={`catalog-transcript-${item.id}`}
        >
          <LedgerCell colSpan={columns} className={s.noticeCell}>
            <TranscriptNotice
              run={transcript}
              item={item}
              onChooseLanguage={() => {
                // The dialog gives the focus back to where it was.
                backToRow();
                setAsking("transcript");
              }}
              backToRow={backToRow}
            />
          </LedgerCell>
        </LedgerRow>
      )}
      {isStopped(separation) && (
        <LedgerRow
          className={isStopped(prep) || isStopped(send) ? s.rowWithNotice : undefined}
          data-testid={`catalog-separation-${item.id}`}
        >
          <LedgerCell colSpan={columns} className={s.noticeCell}>
            <SeparationNotice run={separation} item={item} backToRow={backToRow} />
          </LedgerCell>
        </LedgerRow>
      )}
      {isStopped(prep) && (
        <LedgerRow
          className={isStopped(send) ? s.rowWithNotice : undefined}
          data-testid={`catalog-karaoke-${item.id}`}
        >
          <LedgerCell colSpan={columns} className={s.noticeCell}>
            <PrepNotice
              run={prep}
              url={item.url ?? undefined}
              onChooseLyrics={() => setAsking("karaoke")}
              backToRow={backToRow}
            />
          </LedgerCell>
        </LedgerRow>
      )}
      {isStopped(send) && (
        <LedgerRow data-testid={`catalog-send-${item.id}`}>
          <LedgerCell colSpan={columns} className={s.noticeCell}>
            <TelegramNotice run={send} backToRow={backToRow} />
          </LedgerCell>
        </LedgerRow>
      )}
    </>
  );
}
