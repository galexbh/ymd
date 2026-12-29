import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import { ChevronLeft, ChevronRight, DoorOpen, Pause, Play } from "lucide-react";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../i18n";
import { api, toCommandError } from "../../ipc/commands";
import type { CommandError, KaraokeSong, LyricLine, LyricsMarks } from "../../ipc/types";
import { LAG_MAX, LAG_STEP, useKaraoke } from "../../store/karaoke";
import { useNav } from "../../store/nav";
import { Button, ErrorNotice, Icon, formatDuration, type NoticeAction } from "../../ui";
import { useErrorFixes } from "../shared/errorFixes";
import { comesIn, lineAt, sung } from "./lines";
import { phaseOf, type Singer } from "./singer";
import { usePlace, useSinger } from "./useSinger";
import s from "./sing.module.css";

const leave = () => useNav.getState().navigate("karaoke");
const time = (ms: number) => formatDuration(Math.floor(ms / 1000));

/** A song with its lyrics, in the whole window. */
export function SingScreen({ song }: { song: KaraokeSong }) {
  const { t } = useTranslation();
  const { itemId, title, ms: length } = song;
  const [singer, view] = useSinger(itemId, useKaraoke.getState().volume);
  const [lyrics, setLyrics] = useState<{ lines: LyricLine[]; marks: LyricsMarks } | null>(null);
  const [unread, setUnread] = useState<CommandError | null>(null);
  const screen = useRef<HTMLElement>(null);
  const lag = useKaraoke((st) => st.lag);
  useEffect(() => singer.setLag(lag), [singer, lag]);
  const error = unread ?? view.error;
  const phase = unread ? "failed" : lyrics || view.error ? phaseOf(view) : "opening";
  const why = view.state?.why;

  const open = useCallback(
    () =>
      Promise.all([singer.open(3), api.karaokeLyrics(itemId).then(setLyrics)]).then(
        ([ready]) => ready && singer.countIn(),
        (e: unknown) => setUnread(toCommandError(e)),
      ),
    [singer, itemId],
  );
  useEffect(() => void open(), [open]);
  const retry = () => {
    setUnread(null);
    void open();
  };
  const again = () => {
    // The program that played it is gone with the song.
    if (view.state?.phase === "ended") return void open();
    singer.seek(0);
    singer.countIn();
  };

  // What was pressed goes away when the song stops or goes on: the keys still have to work.
  const stopped = phase === "paused" || phase === "over" || phase === "failed";
  useEffect(() => {
    if (!stopped) screen.current?.focus({ preventScroll: true });
  }, [stopped]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey) return;
      if (e.key === "Escape") {
        e.preventDefault();
        leave();
      }
      // A button that has the focus is pressed with it.
      if (e.key !== " " || (e.target as Element).closest?.("button, [role=dialog], dialog")) return;
      e.preventDefault();
      if (e.repeat) return;
      if (phase === "paused") singer.countIn();
      else if (phase === "playing" || phase === "counting") singer.pause();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [phase, singer]);

  return (
    <section
      ref={screen}
      className={s.screen}
      tabIndex={-1}
      aria-label={t("karaoke.screen.label", { title })}
      data-testid="sing"
      data-phase={phase}
    >
      <Head title={title} length={length} singer={singer} />
      <div className={s.band}>
        {lyrics && phase !== "opening" && phase !== "failed" && phase !== "over" && (
          <Lyrics {...lyrics} singer={singer} count={view.count || null} />
        )}
        {phase === "opening" && (
          <p className={s.opening} role="status">
            {t("karaoke.screen.opening")}
          </p>
        )}
        {phase === "paused" && (
          <Sheet above title={t("karaoke.screen.paused")}>
            {(why === "output" || why === "silence") && <p>{t(`karaoke.screen.why.${why}`)}</p>}
            <div className={s.answers}>
              <Button
                data-autofocus
                variant="primary"
                leadingIcon={Play}
                onClick={() => singer.countIn()}
              >
                {t("karaoke.screen.resume")}
              </Button>
              <Button onClick={again}>{t("karaoke.screen.again")}</Button>
            </div>
          </Sheet>
        )}
        {phase === "over" && (
          <Sheet title={t("karaoke.screen.over")}>
            <div className={s.answers}>
              <Button data-autofocus variant="primary" onClick={leave}>
                {t("karaoke.screen.other")}
              </Button>
              <Button onClick={again}>{t("karaoke.screen.once")}</Button>
            </div>
          </Sheet>
        )}
        {error && <Failed error={error} onRetry={retry} />}
      </div>
      <footer className={s.foot}>
        <button type="button" className={s.key} onClick={leave}>
          <Icon icon={DoorOpen} size={16} />
          {t("karaoke.screen.leave")}
          <kbd aria-hidden="true">{t("karaoke.screen.esc")}</kbd>
        </button>
        {!stopped && (
          <button
            type="button"
            className={s.key}
            disabled={phase === "opening"}
            onClick={() => singer.pause()}
            data-testid="sing-pause"
          >
            <Icon icon={Pause} size={16} />
            {t("karaoke.screen.pause")}
            <kbd aria-hidden="true">{t("karaoke.screen.space")}</kbd>
          </button>
        )}
        <div className={s.mix}>
          <Sync lag={lag} />
          <Volumes singer={singer} />
        </div>
      </footer>
    </section>
  );
}

function Head({ title, length, singer }: { title: string; length: number; singer: Singer }) {
  const { t } = useTranslation();
  const second = usePlace(singer, (ms) => Math.floor(Math.min(ms, length) / 1000));
  const line = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const draw = () =>
      line.current?.style.setProperty("--done", String(Math.min(1, singer.heard() / length)));
    draw();
    return singer.onFrame(draw);
  }, [singer, length]);
  return (
    <header className={s.head} data-tauri-drag-region="deep">
      <h1 className={s.title}>{title}</h1>
      <p className={s.time}>
        {t("karaoke.screen.time", { at: time(second * 1000), total: time(length) })}
      </p>
      <div ref={line} className={s.done} aria-hidden="true" />
    </header>
  );
}

/** The line to sing and the one below. The words are painted as they are sung, straight on the
 * page: React only hears of another line or another second. */
function Lyrics({
  lines,
  marks,
  singer,
  count,
}: {
  lines: LyricLine[];
  marks: LyricsMarks;
  singer: Singer;
  count: number | null;
}) {
  const { t } = useTranslation();
  const at = usePlace(singer, (ms) => lineAt(lines, ms));
  const wait = usePlace(singer, (ms) => comesIn(lines, at, ms));
  const words = useRef<HTMLParagraphElement>(null);
  // The words change at once for who asked for less motion.
  const [sweeps] = useState(() => !matchMedia("(prefers-reduced-motion: reduce)").matches);
  const line = lines[at];
  // Where the program is not sure of its words, it would be painted at the wrong time.
  const whole = marks === "lines" || !line?.sure;
  useEffect(() => {
    if (!line) return;
    const draw = () => {
      const ms = singer.heard();
      [...(words.current?.children ?? [])].forEach((word, i) => {
        const { start } = whole ? line : line.words[i];
        const done = !whole && sweeps ? sung(line.words[i], ms) : Number(ms >= start);
        (word as HTMLElement).style.setProperty("--done", done.toFixed(3));
      });
    };
    draw();
    return singer.onFrame(draw);
  }, [singer, line, whole, sweeps]);
  return (
    <>
      <div className={s.lines} aria-hidden="true">
        <div className={s.now}>
          {count ? (
            <p key={count} className={s.count}>
              {count}
            </p>
          ) : (
            wait !== null && (
              <p className={s.wait}>{t("karaoke.screen.comesIn", { seconds: wait })}</p>
            )
          )}
          {line ? (
            <p key={at} ref={words} className={s.line} data-marks={marks} data-testid="sing-line">
              {line.words.map((word, i) => (
                <span key={i} className={s.word} data-word={word.text}>
                  {word.text}
                </span>
              ))}
            </p>
          ) : (
            <p className={s.noMore}>{t("karaoke.screen.noMore")}</p>
          )}
        </div>
        <p className={s.next} data-testid="sing-next">
          {lines[at + 1]?.words.map((word) => word.text).join(" ")}
        </p>
      </div>
      <div className="visually-hidden">
        <h2>{t("karaoke.screen.lyrics")}</h2>
        {lines.map((one, i) => (
          <p key={i}>{one.words.map((word) => word.text).join(" ")}</p>
        ))}
      </div>
    </>
  );
}

/** Over the lyrics, when the song is not going on. */
function Sheet({
  title,
  above,
  children,
}: {
  title: string;
  /** the line under it is still of use */
  above?: boolean;
  children: ReactNode;
}) {
  const sheet = useRef<HTMLDivElement>(null);
  useEffect(() => {
    sheet.current?.querySelector<HTMLElement>("[data-autofocus]")?.focus();
  }, []);
  return (
    <div className={s.scrim} data-above={above}>
      <div ref={sheet} className={s.sheet} role="group" aria-label={title}>
        <h2>{title}</h2>
        {children}
      </div>
    </div>
  );
}

function Failed({ error, onRetry }: { error: CommandError; onRetry: () => void }) {
  const { t } = useTranslation();
  const fixes = useErrorFixes();
  const damaged = error.code === "song_damaged";
  const back: NoticeAction = {
    label: t("karaoke.back"),
    primary: damaged,
    onClick: leave,
  };
  return (
    <div className={s.scrim}>
      <div className={s.failed}>
        <ErrorNotice
          code={error.code}
          detail={error.detail || undefined}
          actions={[...(damaged ? [] : fixes(error.code, onRetry)), back]}
        />
      </div>
    </div>
  );
}

/** Some headphones sound later than they say, and only who listens can tell. */
function Sync({ lag }: { lag: number }) {
  const { t } = useTranslation();
  const seconds = (Math.abs(lag) / 1000).toLocaleString(currentLocale(), {
    minimumFractionDigits: 2,
  });
  const move = (by: number, name: string, icon: typeof ChevronLeft) => (
    <button
      type="button"
      className={s.move}
      aria-label={name}
      title={name}
      disabled={Math.abs(lag + by) > LAG_MAX}
      // The space bar still has to stop the song after using it.
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => useKaraoke.getState().setLag(lag + by)}
    >
      <Icon icon={icon} size={16} />
    </button>
  );
  return (
    <div className={s.sync} role="group" aria-label={t("karaoke.screen.sync.label")}>
      {t("karaoke.screen.lyrics")}
      {move(-LAG_STEP, t("karaoke.screen.sync.sooner"), ChevronLeft)}
      <output className={s.lag} data-testid="sing-lag">
        {lag === 0
          ? t("karaoke.screen.sync.none")
          : t(`karaoke.screen.sync.${lag > 0 ? "after" : "before"}`, { seconds })}
      </output>
      {move(LAG_STEP, t("karaoke.screen.sync.later"), ChevronRight)}
    </div>
  );
}

function Volumes({ singer }: { singer: Singer }) {
  const { t } = useTranslation();
  const volume = useKaraoke((st) => st.volume);
  return (
    <div className={s.volumes}>
      {(["music", "voice"] as const).map((of) => (
        <label key={of} className={s.volume}>
          {t(`karaoke.screen.${of}`)}
          <input
            type="range"
            min={0}
            max={100}
            step={5}
            value={Math.round(volume[of] * 100)}
            style={{ "--done": volume[of] } as CSSProperties}
            onChange={(e) => {
              const next = { ...volume, [of]: Number(e.target.value) / 100 };
              useKaraoke.setState({ volume: next });
              singer.setVolume(next);
            }}
          />
        </label>
      ))}
    </div>
  );
}
