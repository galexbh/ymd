// What a song has around it while it is sung, alone or in an online room: who sings and how they go,
// the lyrics and when they come, how loud they are heard and how loud it sounds.
import { useEffect, useRef, useState, type CSSProperties } from "react";
import { ChevronLeft, ChevronRight, Maximize, Minimize } from "lucide-react";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../i18n";
import type { LyricLine, LyricsMarks } from "../../ipc/types";
import { useFullScreen } from "../../store/fullScreen";
import { LAG_MAX, LAG_STEP, lagOf, useSinging } from "../../store/singing";
import { Icon, Tooltip, cx, formatDuration } from "../../ui";
import { comesIn, lineAt, sung } from "./lines";
import { formatPoints } from "./points";
import type { Singer } from "./singer";
import { Flowers, Stars } from "./stage/Marks";
import { usePlace } from "./useSinger";
import s from "./sing.module.css";

const time = (ms: number) => formatDuration(Math.floor(ms / 1000));

/** What is sung, and how whoever sings goes. */
export function Head({
  title,
  length,
  singer,
  still = null,
  who,
  points,
  streak,
}: {
  title: string;
  length: number;
  singer: Singer;
  /** where the song waits, while what the player has is not of this turn; `unknown` if nobody told */
  still?: number | "unknown" | null;
  /** who sings with points, and what is said under their name */
  who: { name: string; note: string } | null;
  /** null while it is not known how many they have */
  points: number | null;
  /** lines in a row that went well; null without a stage */
  streak: number | null;
}) {
  const { t } = useTranslation();
  // Dragged from here, a window that takes the whole screen would move.
  const drags = useFullScreen((st) => !st.on);
  const known = still !== "unknown";
  const at = known ? still : 0;
  const second = usePlace(singer, (ms) => Math.floor(Math.min(at ?? ms, length) / 1000));
  const line = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const draw = () => {
      const done = Math.min(1, (at ?? singer.heard()) / length);
      line.current?.style.setProperty("--done", String(done));
    };
    draw();
    return singer.onFrame(draw);
  }, [singer, length, at]);
  return (
    <header className={s.head} data-tauri-drag-region={drags ? "deep" : undefined}>
      {who && (
        <>
          <p className={s.who}>
            <b>{who.name}</b>
            <span>{who.note}</span>
          </p>
          <p className={s.points} data-testid="sing-points">
            {points !== null && (
              <>
                <span aria-hidden="true">{formatPoints(points)}</span>
                <span className="visually-hidden">
                  {t("karaoke.screen.points", { points: formatPoints(points) })}
                </span>
              </>
            )}
          </p>
          {streak !== null && points !== null && (
            <div className={s.feats}>
              <Stars points={points} />
              {known && <Flowers count={streak} />}
            </div>
          )}
        </>
      )}
      <div className={s.what}>
        <h1 className={s.title}>{title}</h1>
        <p className={s.time}>
          {known
            ? t("karaoke.screen.time", { at: time(second * 1000), total: time(length) })
            : time(length)}
        </p>
      </div>
      <div ref={line} className={s.done} aria-hidden="true" />
    </header>
  );
}

/** How loud whoever sings is heard. */
export function Level({ singer }: { singer: Singer }) {
  const level = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const draw = () => {
      level.current?.style.setProperty("--level", singer.loudness().toFixed(3));
    };
    draw();
    return singer.onFrame(draw);
  }, [singer]);
  return <div ref={level} className={s.level} aria-hidden="true" />;
}

/** In the whole screen, one with more letters than this does not fit in its width: it is smaller. */
const WIDE = 40;
const isLong = ({ words }: LyricLine) => words.map((word) => word.text).join(" ").length > WIDE;

/** The line to sing and the one below. The words are painted as they are sung, straight on the
 * page: React only hears of another line or another second. */
export function Lyrics({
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
            <p key={`count-${count}`} className={s.count}>
              {count}
            </p>
          ) : (
            wait !== null && (
              <p className={s.wait}>{t("karaoke.screen.comesIn", { seconds: wait })}</p>
            )
          )}
          {line ? (
            <p
              key={at}
              ref={words}
              className={s.line}
              data-marks={marks}
              data-long={isLong(line) || undefined}
              data-testid="sing-line"
            >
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

/** Some headphones sound later than they say, and only who listens can tell. */
export function Sync({ className }: { className?: string }) {
  const { t } = useTranslation();
  const lag = useSinging(lagOf);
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
      onClick={() => useSinging.getState().setLag(lag + by)}
    >
      <Icon icon={icon} size={16} />
    </button>
  );
  return (
    <div className={cx(s.sync, className)} role="group" aria-label={t("karaoke.screen.sync.label")}>
      <span>{t("karaoke.screen.lyrics")}</span>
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

/** At the end of the bar: the song in the whole screen, to see it on a TV. */
export function WholeScreen({ whole, onToggle }: { whole: boolean; onToggle: () => void }) {
  const { t } = useTranslation();
  const name = t(`karaoke.screen.${whole ? "leaveWhole" : "whole"}`);
  return (
    <Tooltip
      align="end"
      content={
        <>
          {name} <kbd className={s.tipKey}>F</kbd>
        </>
      }
    >
      <button
        type="button"
        className={s.whole}
        aria-label={name}
        aria-keyshortcuts="F"
        // The space bar still has to stop the song after using it.
        onMouseDown={(e) => e.preventDefault()}
        onClick={onToggle}
        data-testid="sing-whole"
      >
        <Icon icon={whole ? Minimize : Maximize} size={16} />
      </button>
    </Tooltip>
  );
}

/** From 0 to 1. */
export function Volume({
  label,
  value,
  onChange,
}: {
  label: string;
  value: number;
  onChange: (value: number) => void;
}) {
  return (
    <label className={s.volume}>
      {label}
      <input
        type="range"
        min={0}
        max={100}
        step={5}
        value={Math.round(value * 100)}
        style={{ "--done": value } as CSSProperties}
        onChange={(e) => onChange(Number(e.target.value) / 100)}
      />
    </label>
  );
}
