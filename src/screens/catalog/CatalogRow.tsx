import {
  Fragment,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type RefObject,
} from "react";
import { flushSync } from "react-dom";
import {
  AudioLines,
  CircleAlert,
  Download,
  ExternalLink,
  FolderOpen,
  ListMinus,
  ListPlus,
  Trash2,
  Video,
  X,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../i18n";
import { toCommandError } from "../../ipc/commands";
import { openItem, showInFolder } from "../../ipc/native";
import type { HistoryItem } from "../../ipc/types";
import { useAlbums } from "../../store/albums";
import { useHistory } from "../../store/history";
import { useNav } from "../../store/nav";
import { useReceive } from "../../store/receive";
import { SELECTED_MOST, useSelection, type Selected } from "../../store/selection";
import {
  BytesFigure,
  Checkbox,
  Icon,
  IconButton,
  LedgerCell,
  LedgerRow,
  Menu,
  Thumb,
  Tooltip,
  formatFiledDate,
  useToasts,
  type MenuItem,
} from "../../ui";
import { historyPresetName } from "../shared/labels";
import { SeqFigure } from "../shared/SeqFigure";
import screen from "../shared/screen.module.css";
import { ItemAlbumsDialog } from "./AlbumDialogs";
import s from "./catalog.module.css";
import { useWorks } from "./work/useWorks";

/** The width that hides «Preajuste» in `catalog.module.css`. */
const NARROW = "(max-width: 1000px)";
const onWidth = (changed: () => void) => {
  const query = window.matchMedia(NARROW);
  query.addEventListener("change", changed);
  return () => query.removeEventListener("change", changed);
};

/** How many columns are on show: a cell that spans more than there are would add another. */
const useColumns = () => (useSyncExternalStore(onWidth, () => matchMedia(NARROW).matches) ? 5 : 6);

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

/** A file of the catalog, what is being done with it and what can be done. What it says of each kind
 * of work is in `work/`. */
export function CatalogRow({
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
  const { works, atWork } = useWorks({ item, backToRow });
  const notices = works.filter((work) => work.notice);
  const [choosing, setChoosing] = useState(false);
  const { url } = item;
  const redownload = (link: string) => () => {
    useNav.getState().navigate("receive");
    const rx = useReceive.getState();
    rx.setKind(item.kind);
    rx.setUrl(link);
    void rx.runProbe(link);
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
  const actions: (MenuItem | false | null | undefined)[] = [
    ...works.map((work) => work.made),
    ...works.map(({ name, going, start }) =>
      going ? { label: t(`${name}.cancel`), icon: X, onSelect: going.stop } : start,
    ),
    { label: t("catalog.album.add"), icon: ListPlus, onSelect: () => setChoosing(true) },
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
      className={notices.length > 0 ? s.rowWithNotice : undefined}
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
              works.map(({ id, going }) => going && <Fragment key={id}>{going.status}</Fragment>)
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
                  atWork.going.stop();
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
        {works.map(({ id, dialog }) => (
          <Fragment key={id}>{dialog}</Fragment>
        ))}
        {choosing && (
          <ItemAlbumsDialog
            items={[item]}
            about={title}
            onClose={() => setChoosing(false)}
            onSaved={() => {
              // The row can go with its entry. The focus has to be in it before, not in the dialog.
              flushSync(() => setChoosing(false));
              void useHistory.getState().refresh();
            }}
          />
        )}
      </LedgerCell>
    </LedgerRow>
  );
  if (notices.length === 0) return row;
  return (
    <>
      {row}
      {notices.map(({ id, notice }, i) => (
        <LedgerRow
          key={id}
          className={i < notices.length - 1 ? s.rowWithNotice : undefined}
          data-testid={`catalog-${id}-${item.id}`}
        >
          <LedgerCell colSpan={columns} className={s.noticeCell}>
            {notice}
          </LedgerCell>
        </LedgerRow>
      ))}
    </>
  );
}
