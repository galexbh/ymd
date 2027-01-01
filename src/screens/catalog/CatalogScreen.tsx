import { useEffect, useRef, useState } from "react";
import {
  Album as AlbumIcon,
  AudioLines,
  BrushCleaning,
  FilePlus,
  Library,
  ListChecks,
  Pencil,
  Plus,
  Search,
  SearchX,
  Trash2,
  Video,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { api } from "../../ipc/commands";
import type { MediaKind } from "../../ipc/types";
import { useAlbums } from "../../store/albums";
import { useHistory } from "../../store/history";
import { useNav } from "../../store/nav";
import { useSelection } from "../../store/selection";
import { Button, EmptyState, ErrorNotice, SegmentedControl, Skeleton, TextField } from "../../ui";
import { ScreenHeader } from "../shared/ScreenHeader";
import screen from "../shared/screen.module.css";
import { focusUrlField } from "../receive/ingest";
import { useAddFiles } from "./added";
import { AlbumNameDialog, DeleteAlbumDialog } from "./AlbumDialogs";
import { AlbumStrip } from "./AlbumStrip";
import { CatalogList } from "./CatalogList";
import { ClearDialog } from "./ClearDialog";
import { SelectionBar } from "./SelectionBar";

type KindFilter = "all" | MediaKind;

export function CatalogScreen() {
  const { t } = useTranslation();
  const h = useHistory();
  const [query, setQuery] = useState(h.search);
  const [confirm, setConfirm] = useState<"all" | "missing" | null>(null);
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
        h.items.length > 0 && <CatalogList caption={album?.name ?? t("nav.catalog")} />
      )}

      {selected && <SelectionBar selected={selected} album={album} />}

      <ClearDialog
        of={confirm}
        onClose={() => setConfirm(null)}
        onCleared={() => {
          // The button that asked is off, or gone: there is nothing left for it.
          if (document.activeElement === document.body) {
            heading.current?.focus({ preventScroll: true });
          }
        }}
      />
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
