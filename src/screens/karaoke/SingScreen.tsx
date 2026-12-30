import { useCallback, useEffect, useId, useRef, useState, type CSSProperties } from "react";
import { ChevronLeft, ChevronRight, DoorOpen, Mic, Pause, Play } from "lucide-react";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../i18n";
import { api, toCommandError } from "../../ipc/commands";
import type {
  CommandError,
  KaraokeNote,
  KaraokePulse,
  KaraokeSong,
  LyricLine,
  LyricsMarks,
  SingTurn,
} from "../../ipc/types";
import { useKaraoke } from "../../store/karaoke";
import { useNav } from "../../store/nav";
import { LAG_MAX, LAG_STEP, delayOf, lagOf, turnOf, useSinging } from "../../store/singing";
import { Button, ErrorNotice, Icon, formatDuration, type NoticeAction } from "../../ui";
import { useErrorFixes } from "../shared/errorFixes";
import { comesIn, lineAt, sung } from "./lines";
import { NotesBoard } from "./NotesBoard";
import { formatPoints } from "./points";
import { Sheet } from "./Sheet";
import { mixOf, phaseOf, type Singer } from "./singer";
import { NextTurn, Results } from "./Turns";
import { ranking, type Take } from "./ranking";
import { Flowers, Stars } from "./stage/Marks";
import type { Scene } from "./stage/show";
import { Theater } from "./stage/Theater";
import { useStreak } from "./stage/useStreak";
import { usePlace, useSinger } from "./useSinger";
import s from "./sing.module.css";

const leave = () => useNav.getState().navigate("karaoke");
const time = (ms: number) => formatDuration(Math.floor(ms / 1000));

interface Sheets {
  lines: LyricLine[];
  marks: LyricsMarks;
  notes: KaraokeNote[];
  pulse: KaraokePulse | null;
}

/** What there is around the notes. */
type Stage = "whole" | "plain" | "none";
/** What a computer that can't keep up leaves aside, and what it is told. */
const LESS: Record<Stage, Stage> = { whole: "plain", plain: "none", none: "none" };
const LESS_MS = 8000;

/** A song with its lyrics, in the whole window. With a microphone each one sings it whole, in turns,
 * and at the end it says what they did. */
export function SingScreen({ song }: { song: KaraokeSong }) {
  const { t } = useTranslation();
  const { itemId, title, ms: length, hasVoice } = song;
  // Who sings was chosen before getting here, and stays as it is until the end.
  const [cast] = useState(() =>
    useSinging
      .getState()
      .cast.map((name, i) => name.trim() || t("karaoke.before.someone", { n: i + 1 })),
  );
  const turnAt = (at: number) => (hasVoice ? turnOf(useSinging.getState(), cast[at]) : null);
  /** whose turn it is; null when it is sung without a microphone */
  const [turn, setTurn] = useState(() => turnAt(0));
  const [singer, view] = useSinger(itemId, mixOf(useKaraoke.getState().volume, hasVoice), turn);
  const streak = useStreak(singer);
  const [characters] = useState(() => {
    const chosen = useSinging.getState().characters;
    return cast.map((_, i) => chosen[i] ?? null);
  });
  /** It only gets smaller: the next song looks again at what this computer can do. */
  const [stage, setStage] = useState<Stage>(() => (useSinging.getState().stage ? "whole" : "none"));
  const [saving, setSaving] = useState(false);
  const saveFrames = () => {
    setStage((now) => LESS[now]);
    setSaving(true);
  };
  useEffect(() => {
    if (!saving) return;
    const timer = setTimeout(() => setSaving(false), LESS_MS);
    return () => clearTimeout(timer);
  }, [saving, stage]);
  /** what those who are done did; the one who sings now comes after them */
  const [takes, setTakes] = useState<Take[]>([]);
  /** those who, after this one, don't want to sing */
  const [skipped, setSkipped] = useState(0);
  const [sheets, setSheets] = useState<Sheets | null>(null);
  const [unread, setUnread] = useState<CommandError | null>(null);
  const screen = useRef<HTMLElement>(null);
  const reason = useId();
  const lag = useSinging(lagOf);
  const delay = useSinging(delayOf);
  useEffect(() => singer.setLag(lag), [singer, lag]);
  useEffect(() => singer.setDelay(delay), [singer, delay]);
  const error = unread ?? view.error;
  const phase = unread ? "failed" : sheets || view.error ? phaseOf(view) : "opening";
  const { why } = view;
  const score = view.state?.score ?? null;
  // It can go on without the microphone that failed.
  const scored = view.state && !score ? null : turn;
  const next: string | undefined = turn ? cast[takes.length + skipped + 1] : undefined;
  const done: Take[] = [...takes, score, ...Array<null>(skipped).fill(null)];

  const withNotes = turn !== null;
  const open = useCallback(
    () =>
      Promise.all([
        singer.open(3),
        api.karaokeLyrics(itemId),
        withNotes ? api.karaokeNotes(itemId) : [],
        // The stage can do without it.
        withNotes && useSinging.getState().stage
          ? api.karaokePulse(itemId).catch(() => null)
          : null,
      ]).then(
        ([ready, { lines, marks }, notes, pulse]) => {
          setSheets({ lines, marks, notes, pulse });
          // Unless somebody left, or asked it to wait, before the lyrics were here.
          if (ready && singer.view.count !== null) singer.countIn();
        },
        (e: unknown) => setUnread(toCommandError(e)),
      ),
    [singer, itemId, withNotes],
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
  /** The one who comes after those sings, from the beginning. */
  const pass = (before: Take[]) => {
    const one = turnAt(before.length);
    singer.setTurn(one);
    setTurn(one);
    setTakes(before);
    setSkipped(0);
    void open();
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

  const noMicrophone = why === "microphone" || why === "permission";
  const best = phase === "over" && next === undefined ? ranking(cast, done)[0] : undefined;
  const scene: Scene = best
    ? { at: "results", who: best.seat, record: best.record }
    : phase === "over"
      ? { at: "turn", who: next === undefined ? takes.length : done.length }
      : { at: phase === "opening" || phase === "failed" ? "closed" : "song", who: takes.length };
  const theater = scored !== null && stage !== "none";
  const notes = sheets?.notes ?? NO_NOTES;
  const board = scored && (
    <NotesBoard
      notes={notes}
      difficulty={scored.difficulty}
      singer={singer}
      last={phase === "over" ? null : (score?.last ?? null)}
    />
  );
  return (
    <section
      ref={screen}
      className={s.screen}
      tabIndex={-1}
      aria-label={t("karaoke.screen.label", { title })}
      data-testid="sing"
      data-phase={phase}
    >
      <Head
        title={title}
        length={length}
        singer={singer}
        turn={scored}
        points={score?.points ?? 0}
        streak={theater ? streak.count : null}
        next={next}
      />
      <div
        className={s.stage}
        data-scored={!!scored || undefined}
        data-theater={theater || undefined}
        data-over={phase === "over" || undefined}
      >
        {theater ? (
          <Theater
            singer={singer}
            notes={notes}
            pulse={sheets?.pulse ?? null}
            cast={characters}
            scene={scene}
            streak={streak}
            cover={song.thumbnail}
            decor={stage === "whole"}
            onSlow={saveFrames}
          >
            {phase !== "over" && board}
            {phase === "counting" && !!view.count && (
              <p key={view.count} className={s.callout} aria-hidden="true">
                {view.count}
              </p>
            )}
          </Theater>
        ) : (
          board
        )}
        <div className={s.band}>
          {sheets && phase !== "opening" && phase !== "failed" && phase !== "over" && (
            <Lyrics {...sheets} singer={singer} count={theater ? null : view.count || null} />
          )}
          {phase === "opening" && (
            <p className={s.opening} role="status">
              {t("karaoke.screen.opening")}
            </p>
          )}
        </div>
        {saving && (
          <p className={s.saving} role="status">
            {t(theater ? "karaoke.show.noDecor" : "karaoke.show.noShow")}
          </p>
        )}
        {phase === "paused" && (
          <Sheet above title={t("karaoke.screen.paused")} about={reason}>
            {why && why !== "asked" && <p id={reason}>{t(`karaoke.screen.why.${why}`)}</p>}
            <div className={s.answers}>
              <Button
                data-autofocus
                variant="primary"
                leadingIcon={noMicrophone ? Mic : Play}
                onClick={() => singer.countIn()}
              >
                {noMicrophone ? t("karaoke.screen.retry") : t("karaoke.screen.resume")}
              </Button>
              {noMicrophone ? (
                <Button onClick={() => singer.mute()}>{t("karaoke.screen.without")}</Button>
              ) : (
                <Button onClick={again}>{t("karaoke.screen.again")}</Button>
              )}
            </div>
          </Sheet>
        )}
        {phase === "over" &&
          (next !== undefined ? (
            <NextTurn
              // The focus goes to its first answer again.
              key={done.length}
              name={next}
              before={{ name: cast[takes.length], take: score }}
              onStart={() => pass(done)}
              onSkip={() => setSkipped((n) => n + 1)}
            />
          ) : done.some((take) => take) && turn ? (
            <Results
              cast={cast}
              takes={done}
              lines={sheets?.lines ?? []}
              difficulty={turn.difficulty}
              mark={song.best.find((one) => one.difficulty === turn.difficulty)}
              onAgain={() => pass([])}
              onLeave={leave}
            />
          ) : (
            <Sheet title={t("karaoke.screen.over")}>
              <div className={s.answers}>
                <Button data-autofocus variant="primary" onClick={leave}>
                  {t("karaoke.screen.other")}
                </Button>
                <Button onClick={() => pass([])}>{t("karaoke.screen.once")}</Button>
              </div>
            </Sheet>
          ))}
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
        {scored && <Microphone singer={singer} />}
        <div className={s.mix}>
          <Sync lag={lag} />
          <Volumes singer={singer} hasVoice={hasVoice} />
        </div>
      </footer>
    </section>
  );
}

const NO_NOTES: KaraokeNote[] = [];

function Head({
  title,
  length,
  singer,
  turn,
  points,
  streak,
  next,
}: {
  title: string;
  length: number;
  singer: Singer;
  /** who sings with points */
  turn: SingTurn | null;
  points: number;
  /** lines in a row that went well; null without a stage */
  streak: number | null;
  next: string | undefined;
}) {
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
      {turn && (
        <>
          <p className={s.who}>
            <b>{turn.name}</b>
            <span>
              {t(`karaoke.before.${turn.difficulty}`)}
              {next !== undefined && ` · ${t("karaoke.screen.after", { name: next })}`}
            </span>
          </p>
          <p className={s.points} data-testid="sing-points">
            <span aria-hidden="true">{formatPoints(points)}</span>
            <span className="visually-hidden">
              {t("karaoke.screen.points", { points: formatPoints(points) })}
            </span>
          </p>
          {streak !== null && (
            <div className={s.feats}>
              <Stars points={points} />
              <Flowers count={streak} />
            </div>
          )}
        </>
      )}
      <div className={s.what}>
        <h1 className={s.title}>{title}</h1>
        <p className={s.time}>
          {t("karaoke.screen.time", { at: time(second * 1000), total: time(length) })}
        </p>
      </div>
      <div ref={line} className={s.done} aria-hidden="true" />
    </header>
  );
}

/** How loud the microphone hears whoever sings. */
function Microphone({ singer }: { singer: Singer }) {
  const { t } = useTranslation();
  const level = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const draw = () => {
      level.current?.style.setProperty("--level", singer.loudness().toFixed(3));
    };
    draw();
    return singer.onFrame(draw);
  }, [singer]);
  return (
    <div className={s.mic} title={t("karaoke.screen.level")} aria-hidden="true">
      <Icon icon={Mic} size={16} />
      <div ref={level} className={s.level} />
    </div>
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
            <p key={`count-${count}`} className={s.count}>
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
      onClick={() => useSinging.getState().setLag(lag + by)}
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

function Volumes({ singer, hasVoice }: { singer: Singer; hasVoice: boolean }) {
  const { t } = useTranslation();
  const volume = useKaraoke((st) => st.volume);
  return (
    <div className={s.volumes}>
      {(hasVoice ? (["music", "voice"] as const) : (["music"] as const)).map((of) => (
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
              singer.setVolume(mixOf(next, hasVoice));
            }}
          />
        </label>
      ))}
    </div>
  );
}
