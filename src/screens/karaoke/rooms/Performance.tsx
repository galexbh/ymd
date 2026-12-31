// Singing in a room: the stage is the one of always, for whoever has the turn and for those who hear
// them. What is said over it, and what each one can do, depends on whose turn it is.
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { DoorOpen, Ear, EarOff, Mic, Pause, WifiOff } from "lucide-react";
import { useTranslation } from "react-i18next";
import { api, toCommandError } from "../../../ipc/commands";
import type {
  CommandError,
  KaraokeNote,
  KaraokePulse,
  Room,
  RoomSheet,
  SingDifficulty,
  SingTurn,
} from "../../../ipc/types";
import { useCharacters } from "../../../store/characters";
import { useKaraoke } from "../../../store/karaoke";
import { restedIn, sungIn, useRoomStage } from "../../../store/roomStage";
import { delayOf, lagOf, microphoneOf, useSinging } from "../../../store/singing";
import { Icon, cx } from "../../../ui";
import { NotesBoard } from "../NotesBoard";
import { Head, Level, Lyrics, Sync, Volume, WholeScreen } from "../parts";
import { firstOf } from "../ranking";
import { phaseOf } from "../singer";
import type { Scene } from "../stage/show";
import { Theater } from "../stage/Theater";
import { useStage } from "../stage/useStage";
import { useStreak } from "../stage/useStreak";
import { useWholeScreen } from "../useWholeScreen";
import { Answers } from "./Answers";
import { leaveRoom, useAsk } from "./ask";
import { answer } from "./invitation";
import { hostOf, isAnyoneThere, performerOf, personOf } from "./people";
import { RoomPlayer, isGone } from "./player";
import { Queue } from "./Queue";
import { RoomResults } from "./Results";
import { Broken, Gone, Leaving, MyPause, MyTurn, TheirPause, TheirTurn } from "./sheets";
import {
  beforeIn,
  nextIn,
  nowIn,
  rankingOf,
  seatsAt,
  seatsAtEnd,
  seatsBetween,
  type Table,
} from "./table";
import { useCover } from "./useCover";
import { useLate } from "./useLate";
import { listed } from "./words";
import k from "../sing.module.css";
import s from "./singing.module.css";

const NO_NOTES: KaraokeNote[] = [];
/** From when somebody begins until they are heard, «3, 2, 1» goes by. With more than this, their
 * voice is not going to come by itself. */
const COMES_MS = 8000;

/** What the song is sung with, and what its music does, which the stage can do without. */
interface Song {
  sheet: RoomSheet;
  pulse: KaraokePulse | null;
}

/** How the own turn is sung, with what was chosen last. */
function ownTurn(name: string, difficulty: SingDifficulty): SingTurn {
  const st = useSinging.getState();
  return { name, difficulty, microphone: microphoneOf(st), delay: delayOf(st) };
}

export function Performance({
  room,
  table,
  onBack,
}: {
  room: Room;
  table: Table;
  /** back to the wings; with `picks`, to choose another song */
  onBack: (picks: boolean) => void;
}) {
  const { t } = useTranslation();
  const ask = useAsk();
  const { me, host } = room;
  const { turns, song, difficulty } = table;
  const owner = hostOf(table)?.name ?? "";

  // ───────────── what is heard ─────────────
  const volume = useKaraoke((st) => st.volume);
  const others = useRoomStage((st) => st.others);
  /** the own turn, which was going on when the connection was lost */
  const [left] = useState(() => {
    const rested = restedIn(room);
    return rested && { ...rested, how: ownTurn(personOf(table, me)?.name ?? "", difficulty) };
  });
  const [player] = useState(() => new RoomPlayer(useKaraoke.getState().volume));
  useLayoutEffect(() => {
    if (left) player.goesOn(left.how, left.state);
  }, [player, left]);
  const view = useSyncExternalStore(player.subscribe, () => player.view);
  useEffect(() => void player.attend().catch(() => {}), [player]);
  const { state } = view;
  /** whose turn was going on when it began to be heard */
  const [heard, setHeard] = useState<{ runId: string; turn: number } | null>(null);
  const now = nowIn(turns);
  if (state?.remote && heard?.runId !== state.runId && now >= 0) {
    setHeard({ runId: state.runId, turn: turns[now].turn });
  }
  const isHeard = !!state?.remote && !isGone(state) && heard?.runId === state.runId;
  // Somebody is done before the end of what they sang gets here.
  const tail = isHeard
    ? turns.findIndex(({ turn, state: how }) => turn === heard.turn && how !== "left")
    : -1;
  const at = tail >= 0 ? tail : now;
  const turn = at >= 0 ? turns[at] : undefined;
  const next = at >= 0 ? nextIn(turns, at) : undefined;
  const mine = turn?.who === me;
  const over = turn === undefined;

  // ───────────── what it is sung with ─────────────
  const [loaded, setLoaded] = useState<Song | null>(null);
  const [unread, setUnread] = useState<CommandError | null>(null);
  const { itemId } = song;
  useEffect(() => {
    let gone = false;
    const pulse = itemId === null ? null : api.karaokePulse(itemId).catch(() => null);
    Promise.all([api.roomSheet(), pulse]).then(
      ([sheet, pulse]) => gone || setLoaded({ sheet, pulse }),
      (e: unknown) => gone || setUnread(toCommandError(e)),
    );
    return () => {
      gone = true;
    };
  }, [itemId]);

  // ───────────── the own turn ─────────────
  /** the last one that was begun here: when it has to be sung again, it has another number */
  const [begun, setBegun] = useState<number | null>(left?.turn ?? null);
  const singing = mine && begun === turn.turn;
  /** The song could not be opened here: the own one, or that of somebody who is singing. */
  const error = turn && !!state?.remote === !mine ? view.error : null;
  const deaf = error && !mine && heard?.turn === turn?.turn;
  const warned = useSinging((st) => st.warned);
  const begin = async () => {
    if (!turn) return;
    useSinging.getState().choose({ warned: true });
    setBegun(turn.turn);
    player.setTurn(ownTurn(turn.name, difficulty));
    // Unless somebody asked it to wait.
    if ((await player.open(3)) && player.view.count !== null) player.countIn();
  };
  const { roomId } = room;
  /** whose turn is what the player has */
  const known = singing ? begun : isHeard ? heard.turn : null;
  useEffect(() => {
    // Until it is open it knows less than what there was.
    if (known === null || !state || state.phase === "loading" || state.phase === "error") return;
    useRoomStage.setState({ rested: { roomId, turn: known, state } });
  }, [known, state, roomId]);
  /** nothing was done yet since the connection is back */
  const cut = !!left && state?.runId === left.state.runId;
  const giveUp = () => ask(api.roomPass());
  /** somebody at the door, who only the host hears */
  const knock = room.knocks.length > 0 ? room.knocks[0] : null;
  const answers = (call: number, comesIn: boolean) => {
    ask(answer(room, call, comesIn));
    // The button goes away with them, and the keys still have to work.
    screen.current?.focus({ preventScroll: true });
  };
  const skip = host && turn ? () => ask(api.roomSkip(turn.turn)) : null;

  const voice = mine ? volume.voice : others;
  const { music } = volume;
  const runId = state?.runId;
  useEffect(() => player.setVolume({ music, voice }), [player, music, voice, runId]);
  const lag = useSinging(lagOf);
  const delay = useSinging(delayOf);
  useEffect(() => player.setLag(lag), [player, lag]);
  useEffect(() => player.setDelay(delay), [player, delay]);

  // ───────────── what is going on ─────────────
  const other = turn && !mine ? personOf(table, turn.who) : undefined;
  const away = other?.awayUntil ?? null;
  /** what the player has is of this turn */
  const here = singing || tail >= 0;
  /** they are singing, or about to */
  const goes = here || (!!turn && !mine && turn.state === "singing");
  /** they began, and nothing of what they sing was heard yet */
  const silent = tail < 0 || state?.phase === "loading";
  const waited = goes && !singing && !deaf && silent;
  const late = useLate(waited, COMES_MS);
  const phase = over
    ? "results"
    : away !== null
      ? "gone"
      : !goes
        ? "next"
        : !waited
          ? phaseOf(view)
          : late
            ? "paused"
            : "coming";
  const stopped = phase === "paused" || phase === "failed";
  const plays = goes && !stopped && phase !== "gone";

  /** Their voice goes out, and nobody is there, or nothing says that it gets to them. */
  const unheard = !isAnyoneThere(room) ? "nobody" : room.unheard ? "youMayNot" : null;
  const doubt = singing && plays && !room.muted ? unheard : null;
  const isMute = doubt === "nobody" || !!other?.muted;
  const hears = doubt === "youMayNot" ? WifiOff : isMute ? EarOff : mine ? Mic : Ear;

  const screen = useRef<HTMLElement>(null);
  const [leaving, setLeaving] = useState(false);
  const out = () => {
    if (over) onBack(false);
    else if (singing && (phase === "playing" || phase === "counting")) player.pause();
    else setLeaving(!leaving);
  };
  const asks = over || leaving || !plays;
  // Whoever calls at the door is answered in the bar.
  const { whole, rests, toggle, takes } = useWholeScreen(screen, asks || !!knock, doubt);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey) return;
      if (takes(e)) return;
      if (e.key === "Escape") {
        e.preventDefault();
        out();
      }
      // A button that has the focus is pressed with it.
      const pressed = (e.target as Element).closest?.("button, input, [role=dialog], dialog");
      if (e.key !== " " || pressed || !singing) return;
      e.preventDefault();
      if (e.repeat) return;
      if (phase === "paused") player.countIn();
      else if (phase === "playing" || phase === "counting") player.pause();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
  // What was pressed goes away with its sheet, and the keys still have to work.
  useEffect(() => {
    // With somebody else's turn there may be nothing to press.
    const lost = document.activeElement === document.body;
    if (!asks || lost) screen.current?.focus({ preventScroll: true });
  }, [asks, phase]);
  useLayoutEffect(() => {
    useRoomStage.setState({ staged: true });
    return () => useRoomStage.setState({ staged: false });
  }, []);

  // ───────────── the stage ─────────────
  const [stage, saving, saveFrames] = useStage();
  const performers = useCharacters((st) => st.performers);
  const faces = turns.map((one) => performerOf(one, performers));
  const ranked = over ? rankingOf(turns) : [];
  const before = beforeIn(turns, over ? turns.length : at);
  const seats = over
    ? seatsAtEnd(turns.length, ranked)
    : goes
      ? seatsAt(turns.length, at)
      : seatsBetween(turns.length, before, at);
  const cast = seats.map((one) => faces[one].id);
  // The same list while they are the same: another one is drawn again.
  const [characters, setCharacters] = useState(cast);
  if (cast.join() !== characters.join()) setCharacters(cast);
  const winners = firstOf(ranked).map((one) => one.seat);
  /** whose name goes over the stage: at the end, whoever won, or all those who are even */
  const leads = !over ? [at] : winners.length > 0 ? winners : [0];
  const who = seats.indexOf(at);
  // The stage has no room for more of them.
  const first = leads.map((one) => seats.indexOf(one)).filter((seat) => seat >= 0);
  const scene: Scene = over
    ? { at: "results", first, record: false }
    : phase === "next"
      ? { at: "turn", who }
      : phase === "gone"
        ? { at: "closed", who, gone: true }
        : { at: !here || phase === "opening" || phase === "failed" ? "closed" : "song", who };
  const streak = useStreak(player);
  const isOpen = here && !!state && state.phase !== "loading";
  /** While whoever has the turn is gone, and until their song is open again: what there was. */
  const kept = useRoomStage(({ rested }) =>
    !isOpen && rested?.roomId === roomId && rested.turn === turn?.turn ? rested.state : null,
  );
  const sung = useRoomStage(sungIn(roomId, turn?.turn));
  /** Nothing of it was sung yet. The own one goes on by itself, or begins again. */
  const fresh = mine || sung === false;
  const score = (kept ?? (isOpen ? state : mine ? null : turn))?.score;
  const points = score?.points ?? (kept || isOpen || fresh ? 0 : null);
  const notes = loaded?.sheet.notes ?? NO_NOTES;
  const theater = stage !== "none";
  const quiet = over || phase === "next" || phase === "gone";
  const said = over
    ? t("karaoke.results.title")
    : phase === "gone"
      ? t("karaoke.room.sing.gone", { name: turn.name })
      : mine
        ? t("karaoke.room.sing.yourTurn")
        : phase === "next"
          ? t("karaoke.room.sing.theirTurn", { name: turn.name })
          : t(`karaoke.room.sing.${phase === "coming" && fresh ? "comes" : "sings"}`, {
              name: turn.name,
            });
  const board = !quiet && (
    <NotesBoard
      notes={notes}
      difficulty={difficulty}
      singer={player}
      last={here ? (state?.score?.last ?? null) : null}
      says={phase === "coming" ? said : null}
    />
  );
  const cover = useCover(song);

  const named = (id: number, name: string) =>
    id === me ? t("karaoke.room.sing.youNamed", { name }) : name;
  const comes = next &&
    !over && [
      next.who === me
        ? t("karaoke.room.sing.afterYou")
        : t("karaoke.room.sing.after", { name: next.name }),
    ];
  const previous = before >= 0 ? turns[before] : undefined;
  return (
    <section
      ref={screen}
      className={cx(k.screen, s.singing)}
      tabIndex={-1}
      aria-label={t("karaoke.room.sing.label", { title: song.title })}
      data-testid="room-stage"
      data-phase={phase}
      data-mine={mine || undefined}
      data-whole={whole || undefined}
      data-rests={rests || undefined}
    >
      <p className="visually-hidden" role="status">
        {said}
      </p>
      <p className="visually-hidden" role="status">
        {knock && t("karaoke.room.door.knock", { name: knock.name })}
      </p>
      <p className="visually-hidden" role="status">
        {doubt && t(`karaoke.room.sing.${doubt}`)}
      </p>
      <Head
        title={song.title}
        length={loaded?.sheet.ms ?? song.ms}
        singer={player}
        still={kept ? Math.max(0, kept.ms - lag) : over || isOpen ? null : fresh ? 0 : "unknown"}
        who={{
          name: listed(leads.map((one) => named(turns[one].who, turns[one].name))),
          note: [t(`karaoke.before.${difficulty}`), ...(comes || [])].join(" · "),
        }}
        points={over ? (ranked[0]?.points ?? 0) : points}
        streak={theater && !over ? (here || kept ? streak.count : 0) : null}
      />
      <div
        className={k.stage}
        data-scored
        data-theater={theater || undefined}
        data-over={quiet || undefined}
      >
        {theater ? (
          <Theater
            key={seats.length}
            singer={player}
            notes={notes}
            pulse={loaded?.pulse ?? null}
            cast={characters}
            scene={scene}
            streak={streak}
            cover={cover}
            decor={stage === "whole"}
            onSlow={saveFrames}
          >
            {board}
            {phase === "counting" && !!view.count && (
              <p key={view.count} className={k.callout} aria-hidden="true">
                {view.count}
              </p>
            )}
          </Theater>
        ) : (
          board
        )}
        <div className={k.band}>
          {loaded && here && !quiet && phase !== "opening" && phase !== "failed" && (
            <>
              <Lyrics
                lines={loaded.sheet.lines}
                marks={loaded.sheet.marks}
                singer={player}
                count={theater ? null : view.count || null}
              />
              {plays && !leaving && <Sync className={s.sync} />}
            </>
          )}
          {phase === "opening" && (
            <p className={k.opening} role="status">
              {t("karaoke.screen.opening")}
            </p>
          )}
        </div>
        {saving && (
          <p className={k.saving} role="status">
            {t(theater ? "karaoke.show.noDecor" : "karaoke.show.noShow")}
          </p>
        )}
        {leaving && !over ? (
          <Leaving host={host} onStay={() => setLeaving(false)} onLeave={leaveRoom} />
        ) : over ? (
          <RoomResults
            ranked={ranked}
            mine={turns.findIndex((one) => one.who === me)}
            faces={faces}
            host={host}
            owner={owner}
            onAnother={() => onBack(true)}
            onAgain={() => ask(api.roomStart())}
            onBack={() => onBack(false)}
          />
        ) : unread ? (
          <Broken error={unread} />
        ) : error && mine ? (
          <Broken error={error} onRetry={() => void begin()} onGiveUp={giveUp} />
        ) : phase === "gone" && away !== null ? (
          <Gone turn={turn} until={away} next={next} me={me} onSkip={skip} />
        ) : phase === "next" && mine ? (
          <MyTurn
            before={previous}
            muted={room.muted}
            warns={!warned}
            ready={loaded !== null}
            onMute={(muted) => ask(api.roomMute(muted))}
            onStart={() => void begin()}
            onPass={giveUp}
          />
        ) : phase === "next" ? (
          <TheirTurn key={turn.turn} turn={turn} before={previous} sung={sung} onSkip={skip} />
        ) : phase === "failed" && error ? (
          <Broken error={error} />
        ) : phase === "paused" && singing ? (
          <MyPause
            why={cut ? "cut" : view.why}
            host={host}
            onGoOn={() => player.countIn()}
            onGiveUp={giveUp}
            onLeave={() => setLeaving(true)}
          />
        ) : (
          phase === "paused" && (
            <TheirPause name={turn.name} why={late ? "waiting" : view.why} onSkip={skip} />
          )
        )}
      </div>
      <footer className={k.foot}>
        <button type="button" className={k.key} onClick={out} data-testid="room-out">
          <Icon icon={singing && plays ? Pause : DoorOpen} size={16} />
          {over
            ? t("karaoke.room.results.toRoom")
            : singing && plays
              ? t("karaoke.screen.pause")
              : t("karaoke.room.sing.out")}
          {!whole && <kbd aria-hidden="true">{t("karaoke.screen.esc")}</kbd>}
          {whole && singing && plays && <kbd aria-hidden="true">{t("karaoke.screen.space")}</kbd>}
        </button>
        {singing && (
          <button
            type="button"
            className={cx(k.key, s.unheard)}
            aria-pressed={room.muted}
            // The space bar still has to stop the song after using it.
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => ask(api.roomMute(!room.muted))}
          >
            <Icon icon={room.muted ? EarOff : Ear} size={16} />
            {t("karaoke.room.voice.mute")}
          </button>
        )}
        {plays && turn && phase !== "coming" && (
          <div className={cx(k.mic, s.hears)} data-doubt={!!doubt || undefined}>
            <Icon icon={hears} size={16} />
            <span>
              {mine
                ? t(`karaoke.room.sing.${doubt ?? (room.muted ? "youAreNot" : "youAreHeard")}`)
                : t("karaoke.room.sing.sings", { name: turn.name })}
            </span>
            {!doubt && <Level singer={player} />}
          </div>
        )}
        {knock ? (
          // In the place of the turns, so that neither the notes nor the lyrics move.
          <div className={s.caller} data-testid="room-caller">
            <span aria-hidden="true">{t("karaoke.room.door.knock", { name: knock.name })}</span>
            <Answers knock={knock} onAnswer={answers} />
          </div>
        ) : (
          <Queue
            turns={turns}
            at={at}
            begun={goes && phase !== "coming"}
            away={away}
            me={me}
            faces={faces}
          />
        )}
        {plays && turn && (
          <div className={cx(k.volumes, s.volumes)}>
            <Volume
              label={t("karaoke.screen.music")}
              value={music}
              onChange={(value) => useKaraoke.setState({ volume: { ...volume, music: value } })}
            />
            {other?.muted && <p>{t("karaoke.room.sing.silent", { name: turn.name })}</p>}
            {!mine && !other?.muted && (
              <Volume
                label={t("karaoke.room.sing.voiceOf", { name: turn.name })}
                value={others}
                onChange={(value) => useRoomStage.setState({ others: value })}
              />
            )}
          </div>
        )}
        <WholeScreen whole={whole} onToggle={toggle} />
      </footer>
    </section>
  );
}
