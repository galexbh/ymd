import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { AlbumChoice, CommandError, ProbeResult } from "../../ipc/types";
import { albumNamed, cleanAlbumName } from "../../store/albumName";
import { useAlbums } from "../../store/albums";
import { useReceive } from "../../store/receive";
import { Select } from "../../ui";
import { NameDialog } from "../shared/NameDialog";
import s from "./receive.module.css";

const NONE = "none";
const ASK = "ask";
/** Before the name of an album that is not there yet. The value of the others is their id. */
const NEW = "new:";

const choiceOf = (value: string): AlbumChoice | null => {
  if (value === NONE) return null;
  return value.startsWith(NEW) ? { name: value.slice(NEW.length) } : { id: Number(value) };
};

/** «Álbum»: where the download goes, besides the catalog. A list can make one with its name. */
export function AlbumSelect({ probe }: { probe: ProbeResult }) {
  const { t } = useTranslation();
  const album = useReceive((st) => st.album);
  const { setAlbum } = useReceive.getState();
  const albums = useAlbums((st) => st.albums) ?? [];
  const [asking, setAsking] = useState(false);
  useEffect(() => void useAlbums.getState().load(), [probe.url]);

  const typed = album && "name" in album ? album.name : null;
  const ofList = probe.kind === "playlist" ? cleanAlbumName(probe.title) : null;
  // One that is there already is chosen like the rest.
  const names = [...new Set([ofList, typed])].filter(
    (name): name is string => name !== null && !albumNamed(albums, name),
  );
  const valueOf = (choice: AlbumChoice | null) => {
    if (!choice) return NONE;
    if ("id" in choice) return String(choice.id);
    return String(albumNamed(albums, choice.name)?.id ?? NEW + choice.name);
  };

  return (
    // The card is said when it appears, not again when its albums arrive or a name is asked for.
    <div aria-live="off">
      <Select
        label={t("receive.album.label")}
        fieldClassName={s.album}
        data-testid="card-album"
        value={valueOf(album)}
        onChange={(e) => {
          if (e.target.value !== ASK) return setAlbum(choiceOf(e.target.value));
          // The dialog gives the focus back to who had it, and an option goes with its list.
          e.target.focus();
          setAsking(true);
        }}
        options={[
          { value: NONE, label: t("receive.album.none") },
          ...names.map((name) => ({
            value: NEW + name,
            label: t("receive.album.named", { name }),
          })),
          ...albums.map(({ id, name }) => ({ value: String(id), label: name })),
          { value: ASK, label: t("receive.album.new") },
        ]}
      />
      {asking && (
        <NameDialog
          title={t("catalog.album.new")}
          action={t("receive.album.use")}
          hint={t("receive.album.how")}
          onSave={(text) => {
            const name = cleanAlbumName(text);
            if (!name) throw { code: "album_name_invalid", detail: "" } satisfies CommandError;
            setAlbum({ name });
          }}
          onClose={() => setAsking(false)}
        />
      )}
    </div>
  );
}
