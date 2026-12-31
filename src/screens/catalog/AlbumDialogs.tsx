import { useEffect, useId, useMemo, useRef, useState } from "react";
import { Plus } from "lucide-react";
import { useTranslation } from "react-i18next";
import { toCommandError } from "../../ipc/commands";
import type { Album, CommandError } from "../../ipc/types";
import { ALBUM_NAME_CHARS, useAlbums } from "../../store/albums";
import { Button, Checkbox, Dialog, Notice, TextField, useToasts } from "../../ui";
import s from "./albums.module.css";

/** What is said next to the name. The rest has nothing to do with it. */
const OF_THE_NAME = ["album_name_invalid", "album_name_taken", "too_many_albums"];

/** Asks for the name of a new album, or for another one for `album`. */
export function AlbumNameDialog({ album, onClose }: { album?: Album; onClose: () => void }) {
  const { t } = useTranslation();
  const form = useId();
  const [name, setName] = useState(album?.name ?? "");
  const [saving, setSaving] = useState(false);
  const [failed, setFailed] = useState<CommandError | null>(null);
  const save = async () => {
    setSaving(true);
    try {
      if (album) {
        await useAlbums.getState().rename(album.id, name);
      } else {
        const created = await useAlbums.getState().create(name);
        useToasts.getState().push({
          tone: "success",
          title: t("catalog.album.created", { name: created.name }),
          body: t("catalog.album.how"),
        });
      }
      onClose();
    } catch (e) {
      setFailed(toCommandError(e));
      setSaving(false);
    }
  };
  return (
    <Dialog
      open
      onClose={onClose}
      title={t(album ? "catalog.album.rename" : "catalog.album.new")}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button variant="primary" type="submit" form={form} loading={saving}>
            {t(album ? "catalog.album.save" : "catalog.album.create")}
          </Button>
        </>
      }
    >
      <form
        id={form}
        onSubmit={(e) => {
          e.preventDefault();
          if (!saving) void save();
        }}
      >
        <TextField
          label={t("catalog.album.name")}
          maxLength={ALBUM_NAME_CHARS}
          autoComplete="off"
          value={name}
          error={failed && t(`error.${failed.code}.title`)}
          onChange={(e) => {
            setName(e.target.value);
            setFailed(null);
          }}
          onFocus={(e) => e.target.select()}
        />
      </form>
    </Dialog>
  );
}

/** Asks before deleting an album, and says what stays. */
export function DeleteAlbumDialog({
  album,
  onClose,
  onDeleted,
}: {
  album: Album;
  onClose: () => void;
  onDeleted: () => void;
}) {
  const { t } = useTranslation();
  const [deleting, setDeleting] = useState(false);
  const [failed, setFailed] = useState<CommandError | null>(null);
  return (
    <Dialog
      open
      onClose={onClose}
      title={t("catalog.album.confirm.title", { name: album.name })}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button
            variant="danger"
            loading={deleting}
            onClick={async () => {
              setDeleting(true);
              try {
                await useAlbums.getState().remove(album.id);
                onDeleted();
              } catch (e) {
                setFailed(toCommandError(e));
                setDeleting(false);
              }
            }}
          >
            {t("catalog.album.delete")}
          </Button>
        </>
      }
    >
      <p>{t("catalog.album.confirm.body")}</p>
      {failed && <AlbumError error={failed} />}
    </Dialog>
  );
}

function AlbumError({ error: { code, detail } }: { error: CommandError }) {
  const { t } = useTranslation();
  return (
    <Notice tone="error" title={t(`error.${code}.title`)} detail={detail}>
      {t(`error.${code}.action`)}
    </Notice>
  );
}

/** How many of the entries are in an album. */
type Share = "all" | "some" | "none";

/** Asks which albums some entries go in: each one can be in several, or in none. */
export function ItemAlbumsDialog({
  items,
  about,
  onClose,
  onSaved,
}: {
  items: readonly { id: number; albums: readonly number[] }[];
  /** which ones they are */
  about: string;
  onClose: () => void;
  /** Something changed: this is for who opened it to close. */
  onSaved: () => void | Promise<void>;
}) {
  const { t } = useTranslation();
  const aboutId = useId();
  const albums = useAlbums((st) => st.albums) ?? [];
  const counts = useMemo(() => {
    const found = new Map<number, number>();
    for (const id of items.flatMap((item) => item.albums)) found.set(id, (found.get(id) ?? 0) + 1);
    return found;
  }, [items]);
  const was = (id: number): Share => {
    const count = counts.get(id);
    if (!count) return "none";
    return count === items.length ? "all" : "some";
  };
  // Only what is touched changes: the rest stays as each entry has it.
  const [touched, setTouched] = useState<ReadonlyMap<number, "all" | "none">>(new Map());
  const now = (id: number) => touched.get(id) ?? was(id);
  const [name, setName] = useState("");
  const [working, setWorking] = useState<"create" | "save" | null>(null);
  const [failed, setFailed] = useState<CommandError | null>(null);
  const ofTheName = failed && OF_THE_NAME.includes(failed.code);
  // The new one can be far down in a long list.
  const [made, setMade] = useState<number | null>(null);
  const madeBox = useRef<HTMLInputElement>(null);
  useEffect(() => madeBox.current?.scrollIntoView?.({ block: "nearest" }), [made]);

  const touch = (id: number, share: Share) =>
    setTouched((last) => {
      const next = new Map(last);
      if (share === "some") next.delete(id);
      else next.set(id, share);
      return next;
    });
  const press = (id: number) => {
    const share = now(id);
    if (share === "some") touch(id, "all");
    else if (share === "all") touch(id, "none");
    // With some of them in it, the third time is as it was.
    else touch(id, was(id) === "some" ? "some" : "all");
  };
  const run = async (what: "create" | "save", work: () => Promise<void>) => {
    setWorking(what);
    setFailed(null);
    try {
      await work();
    } catch (e) {
      const error = toCommandError(e);
      setFailed(error);
      // The list says which ones there are.
      if (error.code === "album_gone") void useAlbums.getState().load();
    } finally {
      setWorking(null);
    }
  };
  const create = async () => {
    const { id } = await useAlbums.getState().create(name);
    setName("");
    touch(id, "all");
    setMade(id);
    return id;
  };
  const save = async () => {
    // A name that was left there is one more album.
    const extra = name.trim() ? await create() : null;
    const there = useAlbums.getState().albums?.map(({ id }) => id) ?? [];
    const become = (share: Share) => (id: number) => now(id) === share && was(id) !== share;
    const add = there.filter((id) => id === extra || become("all")(id));
    const remove = there.filter(become("none"));
    if (add.length === 0 && remove.length === 0) {
      onClose();
      return;
    }
    await useAlbums.getState().change({ itemIds: items.map(({ id }) => id), add, remove });
    await onSaved();
  };

  return (
    <Dialog
      open
      onClose={onClose}
      title={t("catalog.album.add")}
      describedBy={aboutId}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button
            variant="primary"
            loading={working === "save"}
            disabled={working !== null}
            onClick={() => void run("save", save)}
          >
            {t("catalog.album.save")}
          </Button>
        </>
      }
    >
      <p id={aboutId} className={s.about}>
        {about}
      </p>
      {albums.length > 0 && (
        <div role="group" aria-label={t("catalog.album.list")} className={s.choices}>
          {albums.map((album) => (
            <Checkbox
              key={album.id}
              ref={album.id === made ? madeBox : undefined}
              label={<span className={s.choice}>{album.name}</span>}
              checked={now(album.id) === "all"}
              indeterminate={now(album.id) === "some"}
              onCheckedChange={() => press(album.id)}
            />
          ))}
        </div>
      )}
      <form
        className={s.create}
        onSubmit={(e) => {
          e.preventDefault();
          if (!working) void run("create", async () => void (await create()));
        }}
      >
        <TextField
          fieldClassName={s.createName}
          label={t("catalog.album.new")}
          placeholder={t("catalog.album.name")}
          maxLength={ALBUM_NAME_CHARS}
          autoComplete="off"
          value={name}
          error={ofTheName && t(`error.${failed.code}.title`)}
          onChange={(e) => {
            setName(e.target.value);
            setFailed(null);
          }}
        />
        <Button type="submit" leadingIcon={Plus} loading={working === "create"}>
          {t("catalog.album.create")}
        </Button>
      </form>
      {failed && !ofTheName && <AlbumError error={failed} />}
      <p className={s.stays}>{t("catalog.album.stays", { count: items.length })}</p>
    </Dialog>
  );
}
