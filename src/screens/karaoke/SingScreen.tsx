import { useCallback, useEffect, useId, useRef, useState } from "react";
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
} from "../../ipc/types";
import { useKaraoke } from "../../store/karaoke";
import { useNav } from "../../store/nav";
import { LAG_MAX, LAG_STEP, delayOf, lagOf, turnOf, useSinging } from "../../store/singing";
import { Button, ErrorNotice, Icon, type NoticeAction } from "../../ui";
import { useErrorFixes } from "../shared/errorFixes";
import { NotesBoard } from "./NotesBoard";
import { Head, Level, Lyrics, Volume } from "./parts";
import { Sheet } from "./Sheet";
import { mixOf, phaseOf, type Singer } from "./singer";
import { NextTurn, Results } from "./Turns";
import { ranking, type Take } from "./ranking";
import type { Scene } from "./stage/show";
import { Theater } from "./stage/Theater";
import { useStage } from "./stage/useStage";
import { useStreak } from "./stage/useStreak";
import { useSinger } from "./useSinger";
import s from "./sing.module.css";

const leave = () => useNav.getState().navigate("karaoke");

interface Sheets {
  lines: LyricLine[];
  marks: LyricsMarks;
  notes: KaraokeNote[];
  pulse: KaraokePulse | null;
}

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
  const [stage, saving, saveFrames] = useStage();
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
        who={
          scored && {
            name: scored.name,
            note: [
              t(`karaoke.before.${scored.difficulty}`),
              ...(next === undefined ? [] : [t("karaoke.screen.after", { name: next })]),
            ].join(" · "),
          }
        }
        points={score?.points ?? 0}
        streak={theater ? streak.count : null}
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
        {scored && (
          <div className={s.mic} title={t("karaoke.screen.level")} aria-hidden="true">
            <Icon icon={Mic} size={16} />
            <Level singer={singer} />
          </div>
        )}
        <div className={s.mix}>
          <Sync lag={lag} />
          <Volumes singer={singer} hasVoice={hasVoice} />
        </div>
      </footer>
    </section>
  );
}

const NO_NOTES: KaraokeNote[] = [];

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
        <Volume
          key={of}
          label={t(`karaoke.screen.${of}`)}
          value={volume[of]}
          onChange={(value) => {
            const next = { ...volume, [of]: value };
            useKaraoke.setState({ volume: next });
            singer.setVolume(mixOf(next, hasVoice));
          }}
        />
      ))}
    </div>
  );
}
