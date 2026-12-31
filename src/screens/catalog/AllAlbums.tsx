import {
  useEffect,
  useId,
  useImperativeHandle,
  useRef,
  useState,
  type KeyboardEvent,
  type Ref,
} from "react";
import { Album as AlbumIcon, Check, ChevronDown, Search } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { Album } from "../../ipc/types";
import { Button, Icon, TextField, Thumb, matchOptions } from "../../ui";
import s from "./albums.module.css";

/** How many are drawn at once: the rest are found by typing. */
const SHOWN = 60;

/** Every album in a list with a search. Their covers are not asked for until it opens. */
export function AllAlbums({
  albums,
  open,
  away,
  onChoose,
  ref,
}: {
  albums: Album[];
  open: number | null;
  /** they all fit in the line: the button is only there to be measured */
  away: boolean;
  /** Gives the focus to what was chosen. */
  onChoose: (id: number) => void;
  /** the button */
  ref: Ref<HTMLButtonElement>;
}) {
  const { t } = useTranslation();
  const button = useRef<HTMLButtonElement>(null);
  const [listed, setListed] = useState(false);
  useImperativeHandle(ref, () => button.current!, []);
  const close = () => setListed(false);
  const isOpen = listed && !away;
  return (
    <div
      className={s.all}
      data-away={away || undefined}
      style={{ visibility: away ? "hidden" : undefined }}
    >
      <Button
        ref={button}
        variant="ghost"
        trailingIcon={ChevronDown}
        aria-label={t("catalog.album.allNamed")}
        aria-haspopup="dialog"
        aria-expanded={isOpen}
        // The list closes when it loses the focus: this one opens it and closes it.
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => setListed(!isOpen)}
      >
        {t("catalog.album.all")}
      </Button>
      {isOpen && (
        <Finder
          albums={albums}
          open={open}
          onLeave={close}
          onClose={() => {
            close();
            button.current?.focus();
          }}
          onChoose={(id) => {
            close();
            onChoose(id);
          }}
        />
      )}
    </div>
  );
}

/** WAI-ARIA APG «combobox»: the focus stays in the search, and the arrows go over the list. */
function Finder({
  albums,
  open,
  onLeave,
  onClose,
  onChoose,
}: {
  albums: Album[];
  open: number | null;
  /** the focus went elsewhere */
  onLeave: () => void;
  onClose: () => void;
  onChoose: (id: number) => void;
}) {
  const { t } = useTranslation();
  const id = useId();
  const input = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  // No two have the same name.
  const byName = new Map(albums.map((album) => [album.name, album]));
  const find = (text: string) =>
    matchOptions(
      albums.map(({ name }) => ({ value: name, label: name })),
      text,
    ).flatMap(({ value }) => byName.get(value) ?? []);
  const found = find(query);
  const shown = found.slice(0, SHOWN);
  const [active, setActive] = useState(() => shown.findIndex((album) => album.id === open));
  const optionId = (at: number) => `${id}-${at}`;

  useEffect(() => input.current?.focus(), []);
  useEffect(() => {
    if (active >= 0) {
      document.getElementById(`${id}-${active}`)?.scrollIntoView?.({ block: "nearest" });
    }
  }, [active, id]);

  const onKeyDown = (e: KeyboardEvent) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (step && shown.length > 0) {
      e.preventDefault();
      const from = active < 0 && step < 0 ? 0 : active;
      setActive((from + step + shown.length) % shown.length);
    } else if (e.key === "Enter" && shown[active]) {
      e.preventDefault();
      onChoose(shown[active].id);
    } else if (e.key === "Escape") {
      // The shortcuts of the window are not for the list.
      e.stopPropagation();
      e.preventDefault();
      onClose();
    }
  };

  return (
    <div
      role="dialog"
      aria-label={t("catalog.album.list")}
      className={s.finder}
      onMouseDown={(e) => {
        if (e.target !== input.current) e.preventDefault();
      }}
    >
      <TextField
        ref={input}
        label={t("catalog.album.search")}
        hideLabel
        leadingIcon={Search}
        placeholder={t("catalog.album.search")}
        role="combobox"
        aria-expanded
        aria-controls={id}
        aria-autocomplete="list"
        aria-activedescendant={shown[active] ? optionId(active) : undefined}
        autoComplete="off"
        spellCheck={false}
        value={query}
        onChange={(e) => {
          setQuery(e.target.value);
          setActive(e.target.value.trim() && find(e.target.value).length > 0 ? 0 : -1);
        }}
        onKeyDown={onKeyDown}
        onBlur={onLeave}
      />
      <ul
        id={id}
        role="listbox"
        aria-label={t("catalog.album.list")}
        // Tab leaves the list: something that scrolls can have the focus too.
        tabIndex={-1}
        className={s.options}
      >
        {shown.map((album, at) => (
          <li
            key={album.id}
            id={optionId(at)}
            role="option"
            aria-selected={at === active}
            className={s.option}
            data-active={at === active || undefined}
            data-current={album.id === open || undefined}
            onMouseMove={() => active !== at && setActive(at)}
            onClick={() => onChoose(album.id)}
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
            {album.id === open && <Icon icon={Check} size={16} className={s.check} />}
          </li>
        ))}
        {found.length === 0 && (
          <li role="presentation" className={s.status}>
            {t("catalog.album.none")}
          </li>
        )}
        {found.length > shown.length && (
          <li role="presentation" className={s.status}>
            {t("ui.combobox.more", { n: found.length - shown.length })}
          </li>
        )}
      </ul>
    </div>
  );
}
