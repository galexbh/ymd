import { memo, useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { Check, ClipboardPaste, MicVocal, Play, Square } from "lucide-react";
import { useTranslation } from "react-i18next";
import { api, toCommandError } from "../../ipc/commands";
import type { CommandError, KaraokeLyrics, KaraokeSong, LyricLine } from "../../ipc/types";
import { useKaraoke, type EditedLine } from "../../store/karaoke";
import { useNav } from "../../store/nav";
import {
  Button,
  Dialog,
  ErrorNotice,
  Figure,
  IconButton,
  Notice,
  Skeleton,
  formatDuration,
  useToasts,
} from "../../ui";
import { ScreenHeader } from "../shared/ScreenHeader";
import screen from "../shared/screen.module.css";
import { LyricsField } from "./LyricsField";
import { isUsable } from "./lines";
import { useSinger } from "./useSinger";
import s from "./karaoke.module.css";

/** To hear a line: the voice over a bit of music. */
const HEAR = { music: 0.3, voice: 1 };
/** All that sounds, where nobody sings. */
const HEAR_ALL = { music: 1, voice: 1 };

const textOf = (line: LyricLine) => line.words.map((word) => word.text).join(" ");

let nextKey = 1;
const newLine = (text: string, start: number | null): EditedLine => ({
  key: nextKey++,
  text,
  start,
});
const linesOf = (lyrics: KaraokeLyrics) =>
  lyrics.lines.map((line) => newLine(textOf(line), line.start));

/** Where a song's lyrics are heard and corrected, before singing it. */
export function LyricsScreen({ song }: { song: KaraokeSong }) {
  const { t } = useTranslation();
  const { itemId } = song;
  const [lyrics, setLyrics] = useState<KaraokeLyrics | null>(null);
  const [error, setError] = useState<CommandError | null>(null);
  const read = useCallback(
    () => api.karaokeLyrics(itemId).then(setLyrics, (e: unknown) => setError(toCommandError(e))),
    [itemId],
  );
  useEffect(() => void read(), [read]);
  const again = () => {
    setError(null);
    void read();
  };
  return (
    <div className={screen.screen}>
      <ScreenHeader
        title={t("karaoke.review")}
        back={{ label: t("karaoke.back"), onClick: () => useNav.getState().navigate("karaoke") }}
      />
      {lyrics ? (
        <Review song={song} lyrics={lyrics} onChange={setLyrics} />
      ) : error ? (
        <ErrorNotice
          code={error.code}
          detail={error.detail}
          actions={[{ label: t("common.retry"), primary: true, onClick: again }]}
        />
      ) : (
        <Skeleton count={8} columns={[4, 8, 60]} />
      )}
    </div>
  );
}

function Review({
  song: { itemId, title, hasVoice },
  lyrics,
  onChange,
}: {
  song: KaraokeSong;
  lyrics: KaraokeLyrics;
  onChange: (lyrics: KaraokeLyrics) => void;
}) {
  const { t } = useTranslation();
  const original = useMemo(() => linesOf(lyrics), [lyrics]);
  const edits = useKaraoke((st) => st.edits[itemId]);
  const lines = edits ?? original;
  /** the lines somebody listened to: the ear already said if they are right */
  const [heard, setHeard] = useState<ReadonlySet<number>>(new Set());
  const [pasting, setPasting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<CommandError | null>(null);
  const [focus, setFocus] = useState<{ key: number; at: number } | null>(null);
  const list = useRef<HTMLOListElement>(null);
  const [singer, player] = useSinger(itemId, hasVoice ? HEAR : HEAR_ALL);
  const byStart = useMemo(
    () => new Map(lyrics.lines.map((line) => [line.start, line])),
    [lyrics.lines],
  );
  const isUnsure = (line: EditedLine) => {
    // Whoever saved them already looked at them.
    if (lyrics.reviewed || line.start === null) return false;
    const was = byStart.get(line.start);
    return !!was && !was.sure && !heard.has(was.start) && textOf(was) === line.text;
  };
  const left = lines.filter(isUnsure).length;
  const untouched = !edits && lyrics.reviewed;

  // After the page has the new line.
  useEffect(() => {
    if (!focus) return;
    const field = list.current?.querySelector<HTMLTextAreaElement>(`[data-key="${focus.key}"]`);
    field?.focus();
    field?.setSelectionRange(focus.at, focus.at);
  }, [focus]);

  // The rows are many: they get the same functions while the lines change.
  const actions = useMemo(() => {
    const { setEdits } = useKaraoke.getState();
    const set = (next: EditedLine[]) => setEdits(itemId, next);
    const now = () => useKaraoke.getState().edits[itemId] ?? original;
    const indexOf = (key: number) => now().findIndex((line) => line.key === key);
    return {
      write: (key: number, text: string) => {
        const at = indexOf(key);
        // Several lines were pasted in one.
        const [first, ...rest] = text.split(/\r?\n/);
        const next = [...now()];
        const added = rest.map((one) => newLine(one, null));
        next.splice(at, 1, { ...next[at], text: first }, ...added);
        set(next);
        const last = added[added.length - 1];
        if (last) setFocus({ key: last.key, at: last.text.length });
      },
      split: (key: number, caret: number) => {
        const at = indexOf(key);
        const line = now()[at];
        const added = newLine(line.text.slice(caret).trimStart(), null);
        const next = [...now()];
        next.splice(at, 1, { ...line, text: line.text.slice(0, caret).trimEnd() }, added);
        set(next);
        setFocus({ key: added.key, at: 0 });
      },
      drop: (key: number) => {
        const at = indexOf(key);
        const next = now().filter((line) => line.key !== key);
        const before = next[Math.max(0, at - 1)];
        if (!before) return;
        set(next);
        setFocus({ key: before.key, at: before.text.length });
      },
      hear: (start: number) => {
        const line = byStart.get(start);
        if (!line) return;
        setHeard((all) => new Set(all).add(start));
        void singer.playLine(line);
      },
      stop: () => singer.pause(),
    };
  }, [itemId, original, byStart, singer]);

  const sing = () => useNav.getState().openSong("before", itemId);
  /** It can take a while: whoever went somewhere else is not brought back. */
  const isHere = () => {
    const { route, karaoke } = useNav.getState();
    return route === "karaoke" && karaoke.kind === "lyrics" && karaoke.itemId === itemId;
  };
  const save = async () => {
    if (untouched) return sing();
    setSaving(true);
    setError(null);
    singer.pause();
    try {
      const wanted = lines.filter((line) => line.text.trim());
      await useKaraoke.getState().saveLyrics(
        itemId,
        wanted.map(({ text, start }) => ({ text: text.trim(), start })),
      );
      if (isHere()) sing();
    } catch (e) {
      const failure = toCommandError(e);
      if (!isHere()) {
        const text = t(`error.${failure.code}.title`);
        useToasts.getState().push({ tone: "error", title: text, body: title });
      }
      setError(failure);
      setSaving(false);
    }
  };
  const problem = error ?? player.error;

  return (
    <div className={s.review}>
      <aside className={s.side}>
        <h2 className={s.sideTitle}>{title}</h2>
        <p>{t(`karaoke.lyrics.about.${lyrics.source}`)}</p>
        <p>{t("karaoke.lyrics.keys")}</p>
        {lyrics.marks === "lines" && <p>{t("karaoke.lyrics.wholeLines")}</p>}
        <div className={s.sideActions}>
          <Button
            variant="primary"
            leadingIcon={untouched ? MicVocal : Check}
            loading={saving}
            disabled={!lines.some((line) => line.text.trim())}
            onClick={() => void save()}
          >
            {t(
              saving ? "karaoke.lyrics.saving" : untouched ? "karaoke.sing" : "karaoke.lyrics.save",
            )}
          </Button>
          <Button leadingIcon={ClipboardPaste} disabled={saving} onClick={() => setPasting(true)}>
            {t("karaoke.lyrics.paste")}
          </Button>
        </div>
        {player.state?.why === "output" && (
          <Notice tone="warning" title={t("karaoke.screen.why.output")} />
        )}
        {problem && <ErrorNotice code={problem.code} detail={problem.detail || undefined} />}
        {left > 0 && (
          <p className={s.left} role="status">
            {t("karaoke.lyrics.left", { count: left, total: lines.length })}
          </p>
        )}
      </aside>
      <ol ref={list} className={s.lines} aria-label={t("karaoke.lyrics.list")}>
        {lines.map((line, i) => (
          <Line
            key={line.key}
            line={line}
            n={i + 1}
            unsure={isUnsure(line)}
            playing={line.start !== null && player.line === line.start}
            disabled={saving}
            {...actions}
          />
        ))}
      </ol>
      {pasting && (
        <PasteDialog
          itemId={itemId}
          onClose={() => setPasting(false)}
          onPasted={(next) => {
            setHeard(new Set());
            onChange(next);
          }}
        />
      )}
    </div>
  );
}

interface LineProps {
  line: EditedLine;
  n: number;
  unsure: boolean;
  playing: boolean;
  disabled: boolean;
  write: (key: number, text: string) => void;
  split: (key: number, caret: number) => void;
  drop: (key: number) => void;
  hear: (start: number) => void;
  stop: () => void;
}

const Line = memo(function Line({
  line: { key, text, start },
  n,
  unsure,
  playing,
  disabled,
  write,
  split,
  drop,
  hear,
  stop,
}: LineProps) {
  const { t } = useTranslation();
  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "Enter") {
      e.preventDefault();
      split(key, e.currentTarget.selectionStart);
    } else if (e.key === "Backspace" && text === "") {
      e.preventDefault();
      drop(key);
    }
  };
  return (
    <li className={s.line} data-playing={playing || undefined}>
      {start === null ? (
        <span />
      ) : (
        <IconButton
          icon={playing ? Square : Play}
          size="sm"
          disabled={disabled}
          aria-label={t(playing ? "karaoke.lyrics.stop" : "karaoke.lyrics.play", { n })}
          onClick={() => (playing ? stop() : hear(start))}
        />
      )}
      <Figure muted value={start === null ? "" : formatDuration(Math.floor(start / 1000))} />
      <textarea
        className={s.words}
        data-key={key}
        rows={1}
        value={text}
        disabled={disabled}
        aria-label={t("karaoke.lyrics.line", { n })}
        onChange={(e) => write(key, e.target.value)}
        onKeyDown={onKeyDown}
      />
      {unsure && <span className={s.unsure}>{t("karaoke.lyrics.unsure")}</span>}
    </li>
  );
});

function PasteDialog({
  itemId,
  onClose,
  onPasted,
}: {
  itemId: number;
  onClose: () => void;
  onPasted: (lyrics: KaraokeLyrics) => void;
}) {
  const { t } = useTranslation();
  const [text, setText] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<CommandError | null>(null);
  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      onPasted(await useKaraoke.getState().pasteLyrics(itemId, text));
      onClose();
    } catch (e) {
      setError(toCommandError(e));
      setSaving(false);
    }
  };
  return (
    <Dialog
      open
      onClose={onClose}
      title={t("karaoke.lyrics.paste")}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button
            variant="primary"
            leadingIcon={ClipboardPaste}
            loading={saving}
            disabled={!isUsable(text)}
            onClick={() => void save()}
          >
            {t(saving ? "karaoke.lyrics.saving" : "karaoke.lyrics.pasteAction")}
          </Button>
        </>
      }
    >
      <p>{t("karaoke.lyrics.pasteAbout")}</p>
      <LyricsField value={text} onChange={setText} />
      {error && <ErrorNotice code={error.code} detail={error.detail} />}
    </Dialog>
  );
}
