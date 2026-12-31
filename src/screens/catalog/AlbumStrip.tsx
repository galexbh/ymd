import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Album as AlbumIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { Album } from "../../ipc/types";
import { Thumb } from "../../ui";
import { AllAlbums } from "./AllAlbums";
import s from "./albums.module.css";

/** How many albums fit in the line: when they are all of them, and next to «Ver todos». */
interface Room {
  alone: number;
  beside: number;
}

/** The albums that go in the line. The open one is always there, in the last place if it has none. */
function inLine(albums: Album[], room: Room, open: number | null): Album[] {
  if (albums.length <= room.alone) return albums;
  const shown = albums.slice(0, Math.max(1, room.beside));
  const current = albums.find(({ id }) => id === open);
  return current && !shown.includes(current) ? [...shown.slice(0, -1), current] : shown;
}

/**
 * The albums, in one line over the list. Those that do not fit are in «Ver todos», and only the ones
 * on show ask the site for a cover.
 */
export function AlbumStrip({
  albums,
  open,
  onOpen,
  children,
}: {
  albums: Album[];
  open: number | null;
  /** null = the whole catalog */
  onOpen: (id: number | null) => void;
  /** at the end of the line */
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const strip = useRef<HTMLDivElement>(null);
  const ruler = useRef<HTMLSpanElement>(null);
  const all = useRef<HTMLButtonElement>(null);
  const end = useRef<HTMLDivElement>(null);
  const tiles = useRef(new Map<number, HTMLButtonElement>());
  // No album until it is known how many: a cover that is drawn is asked for.
  const [room, setRoom] = useState<Room | null>(null);

  useLayoutEffect(() => {
    const line = strip.current!;
    const measure = () => {
      const gap = parseFloat(getComputedStyle(line).columnGap) || 0;
      const tile = ruler.current!.offsetWidth + gap;
      const space = line.clientWidth - end.current!.offsetWidth;
      // Without a layout there is nothing to measure, nor anything on show.
      const fits = (width: number) => (tile > 0 ? Math.max(0, Math.floor(width / tile)) : Infinity);
      const next = { alone: fits(space), beside: fits(space - all.current!.offsetWidth - gap) };
      const isSame = (last: Room | null) =>
        last?.alone === next.alone && last.beside === next.beside;
      setRoom((last) => (isSame(last) ? last : next));
    };
    measure();
    const sizes = new ResizeObserver(measure);
    sizes.observe(line);
    return () => sizes.disconnect();
  }, []);

  // The album that is chosen may come to the line, or leave it: the focus goes with it.
  const chosen = useRef<number | null>(null);
  useLayoutEffect(() => {
    if (chosen.current === null) return;
    (tiles.current.get(chosen.current) ?? all.current)?.focus();
    chosen.current = null;
  });
  const choose = (id: number, next: number | null) => {
    chosen.current = id;
    onOpen(next);
  };

  const shown = room ? inLine(albums, room, open) : [];
  const fit = !!room && albums.length <= room.alone;
  return (
    <div ref={strip} className={s.strip} data-testid="album-strip">
      <span ref={ruler} className={s.ruler} />
      <div
        role="group"
        aria-label={t("catalog.album.list")}
        className={s.tiles}
        data-full={!fit || undefined}
      >
        {shown.map((album) => (
          <button
            key={album.id}
            ref={(button) => {
              if (button) tiles.current.set(album.id, button);
              else tiles.current.delete(album.id);
            }}
            type="button"
            className={s.tile}
            aria-pressed={album.id === open}
            onClick={() => choose(album.id, album.id === open ? null : album.id)}
          >
            <span className={s.cover} aria-hidden="true">
              <Thumb src={album.cover} width="3.25rem" fallback={AlbumIcon} />
            </span>
            <span className={s.text}>
              <span className={s.name} title={album.name}>
                {album.name}
              </span>{" "}
              <span className={s.count}>{t("catalog.album.files", { count: album.count })}</span>
            </span>
          </button>
        ))}
      </div>
      <AllAlbums
        ref={all}
        albums={albums}
        open={open}
        away={fit}
        onChoose={(id) => {
          if (id === open) tiles.current.get(id)?.focus();
          else choose(id, id);
        }}
      />
      <div ref={end} className={s.end}>
        {children}
      </div>
    </div>
  );
}
