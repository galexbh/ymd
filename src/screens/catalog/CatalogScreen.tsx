import { useEffect, useState } from "react";
import {
  AudioLines,
  BrushCleaning,
  ChevronLeft,
  ChevronRight,
  CircleAlert,
  Download,
  ExternalLink,
  FolderOpen,
  Library,
  Search,
  SearchX,
  Trash2,
  Video,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import type { HistoryItem, MediaKind } from "../../ipc/types";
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
  SegmentedControl,
  Skeleton,
  TextField,
  Thumb,
  Tooltip,
  formatFiledDate,
} from "../../ui";
import { currentLocale } from "../../i18n";
import { openItem, showInFolder } from "../../app/native";
import { PAGE_SIZE, useHistory } from "../../store/history";
import { useNav } from "../../store/nav";
import { useReceive } from "../../store/receive";
import { ScreenHeader } from "../shared/ScreenHeader";
import { historyPresetName } from "../shared/labels";
import { SeqFigure } from "../shared/SeqFigure";
import screen from "../shared/screen.module.css";
import { focusUrlField } from "../receive/ingest";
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

function CatalogRow({ item }: { item: HistoryItem }) {
  const { t } = useTranslation();
  const locale = currentLocale();
  const redownload = () => {
    useNav.getState().navigate("receive");
    const rx = useReceive.getState();
    rx.setKind(item.kind);
    rx.setUrl(item.url);
    void rx.runProbe(item.url);
  };
  return (
    <LedgerRow tone={item.exists ? undefined : "muted"} data-testid={`catalog-row-${item.id}`}>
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
            {item.exists ? (
              <span className={s.file} title={item.filepath}>
                {item.filepath}
              </span>
            ) : (
              <span className={s.gone}>
                <Icon icon={CircleAlert} size={13} />
                {t("catalog.missing")}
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
      </LedgerCell>
    </LedgerRow>
  );
}
