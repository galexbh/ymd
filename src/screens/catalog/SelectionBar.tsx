import { useState } from "react";
import { ListMinus, ListPlus, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { toCommandError } from "../../ipc/commands";
import type { Album } from "../../ipc/types";
import { useAlbums } from "../../store/albums";
import { useHistory } from "../../store/history";
import { SELECTED_MOST, useSelection, type Selected } from "../../store/selection";
import { Button, useToasts } from "../../ui";
import { FloatingBar } from "../shared/FloatingBar";
import { ItemAlbumsDialog } from "./AlbumDialogs";
import s from "./albums.module.css";

/** How many files are selected, and what can be done with them. Doing it ends the selection. */
export function SelectionBar({ selected, album }: { selected: Selected; album?: Album }) {
  const { t } = useTranslation();
  const [asking, setAsking] = useState(false);
  const [removing, setRemoving] = useState(false);
  const count = selected.size;
  const items = [...selected].map(([id, albums]) => ({ id, albums }));
  const inside = items.filter(({ albums }) => album && albums.includes(album.id));
  const { end } = useSelection.getState();

  /** The list goes first: the focus can't go to a button that is about to be off. */
  const finish = async (title: string) => {
    await useHistory.getState().refresh();
    end();
    useToasts.getState().push({ tone: "success", title });
  };
  const takeOut = async ({ id, name }: Album) => {
    setRemoving(true);
    try {
      const itemIds = inside.map((item) => item.id);
      await useAlbums.getState().change({ itemIds, add: [], remove: [id] });
      await finish(t("catalog.select.removed", { count: itemIds.length, album: name }));
    } catch (e) {
      const { code, detail } = toCommandError(e);
      useToasts.getState().push({ tone: "error", title: t(`error.${code}.title`), body: detail });
      setRemoving(false);
    }
  };

  return (
    <>
      <FloatingBar
        role="group"
        aria-label={t("catalog.select.label")}
        className={s.selection}
        data-testid="selection-bar"
      >
        <p role="status" className={s.selected}>
          {t(count < SELECTED_MOST ? "catalog.select.count" : "catalog.select.full", { count })}
        </p>
        <div className={s.selectionActions}>
          <Button leadingIcon={ListPlus} disabled={count === 0} onClick={() => setAsking(true)}>
            {t("catalog.album.add")}
          </Button>
          {album && (
            <Button
              variant="ghost"
              leadingIcon={ListMinus}
              disabled={inside.length === 0}
              loading={removing}
              onClick={() => void takeOut(album)}
            >
              {t("catalog.album.remove")}
            </Button>
          )}
          <Button variant="ghost" leadingIcon={X} onClick={end}>
            {t("common.cancel")}
          </Button>
        </div>
      </FloatingBar>
      {asking && (
        <ItemAlbumsDialog
          items={items}
          about={t("catalog.album.files", { count })}
          onClose={() => setAsking(false)}
          onSaved={() => finish(t("catalog.select.saved", { count }))}
        />
      )}
    </>
  );
}
