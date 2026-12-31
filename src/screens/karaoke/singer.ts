// The program that plays a prepared song, for the screen that is open: it is opened with it and
// closed when it goes. While the song plays, and only if the window can be seen, it is told that
// somebody is still there; without that it stops by itself in two seconds. With a `turn` it also
// listens to the microphone, which is only open while the song plays. What somebody else sings in an
// online room is followed in the same way, and takes no orders: `rooms/player.ts`.
import { api, toCommandError } from "../../ipc/commands";
import { events } from "../../ipc/events";
import { settleListeners } from "../../store/listen";
import { forgetRested } from "../../store/roomStage";
import type {
  CommandError,
  LyricLine,
  SingOrder,
  SingState,
  SingTurn,
  SingVoice,
} from "../../ipc/types";

export const ALIVE_MS = 800;
/** Each number of «3, 2, 1». */
export const COUNT_MS = 600;
/** With no news for longer than this, the position stops where it is. */
const DRIFT_MS = 1000;
/** Between two orders while a volume is dragged. */
const VOLUME_MS = 80;
/** Room at each end of a line that is heard alone. */
const ROOM_MS = 150;
/** Moments of a voice that are kept: some ten seconds. */
const VOICES = 300;

export interface Volume {
  music: number;
  voice: number;
}

/** Where nobody sings, what is left in the track of the voice is of the music: they go together. */
export const mixOf = (volume: Volume, hasVoice: boolean): Volume =>
  hasVoice ? volume : { music: volume.music, voice: volume.music };

export interface SingerView {
  /** null while there is no song open */
  state: SingState | null;
  error: CommandError | null;
  /** 3, 2, 1 before it plays, and 0 from when it was asked to until it does */
  count: number | null;
  /** start of the line that is heard alone */
  line: number | null;
  /** Why it is in pause. A long one closes the program, and that is not the reason. */
  why: SingState["why"];
}

const CLOSED: SingerView = { state: null, error: null, count: null, line: null, why: null };
const UNSAID: CommandError = { code: "karaoke_failed", detail: "" };
/** Something that it needs to play is not there. */
const CANNOT: SingState["why"][] = ["output", "microphone", "permission"];

export type SingerPhase = "failed" | "opening" | "over" | "playing" | "counting" | "paused";

/** It was closed after a long pause: it opens again where it was. */
const isClosed = (state: SingState) => state.phase === "ended" && state.why === "silence";

export function phaseOf({ state, error, count }: SingerView): SingerPhase {
  if (error) return "failed";
  if (!state || state.phase === "loading") return "opening";
  if (state.phase === "ended" && !isClosed(state)) return "over";
  if (state.phase === "playing") return "playing";
  return count === null ? "paused" : "counting";
}

const isPlaying = ({ state, error }: SingerView) => state?.phase === "playing" && !error;

type Timer = ReturnType<typeof setTimeout>;
type Follow = (frame?: number) => void;

/** What the stage needs of somebody who sings. */
export type Heard = Pick<Singer, "view" | "voices" | "onFrame" | "heard" | "loudness">;

/** Two frames closer than this are one. In a screen that shows 120 a second nobody sees the other half
 * of them, and drawing them takes as much again. */
export const FRAME_MS = 9;

export class Singer {
  view = CLOSED;
  /** the screen, while it is there */
  private changed: (() => void) | null = null;
  /** The last time it was opened or closed: what an older one was waiting for is of no use. */
  private attempt = 0;
  /** The last time it was asked to play or to stop: an older one does not go on when it can. */
  private asked = 0;
  /** what came before the answer that says which song it is, by run */
  private readonly early = new Map<string, SingState>();
  /** where it was sent, until it says that it is there */
  private place: number | null = null;
  /** who follows the song frame by frame */
  private readonly followers = new Set<Follow>();
  private frame: number | undefined;
  /** the last one that was drawn */
  private drawn = 0;
  /** what stops listening to it */
  private deaf: (() => void)[] | null = null;
  /** who waits for the song to be ready */
  private ready: ((ok: boolean) => void) | null = null;
  private beat: ReturnType<typeof setInterval> | undefined;
  /** It was asked to play, and does not yet: a microphone can take longer to open than what the program
   * goes on without hearing from here. */
  private starting = false;
  private counting: Timer | undefined;
  private ending: Timer | undefined;
  private part: { line: LyricLine; began: boolean } | null = null;
  private dragged: { volume: Volume; timer: Timer } | null = null;
  /** How much later than the program believes the sound arrives. */
  private lag = 0;
  /** The microphone failed, and it goes on without it. */
  private muted = false;
  /** What the microphone has heard, in order. It is drawn, and nobody keeps it. */
  readonly voices: SingVoice[] = [];
  /** The place where somebody was heard for the last time, or where it began to listen. */
  private lastWord = 0;

  constructor(
    private readonly itemId: number,
    protected volume: Volume,
    /** who sings, or null to do it without a microphone */
    protected turn: SingTurn | null = null,
  ) {}

  /** For `useSyncExternalStore`. With the screen, the song goes too. */
  readonly subscribe = (changed: () => void): (() => void) => {
    this.changed = changed;
    document.addEventListener("visibilitychange", this.onVisibility);
    return () => this.close();
  };

  /** Calls it at every frame while the song plays, with its time, and whenever something changes. */
  readonly onFrame = (follow: Follow): (() => void) => {
    this.followers.add(follow);
    this.roll();
    return () => this.followers.delete(follow);
  };

  /** Opens the song, in pause; with `count`, about to play. With `after`, the run that was closed in
   * a pause goes on where it was, with its points. Resolves to whether it can. */
  async open(
    count: number | null = null,
    place = 0,
    after: string | null = null,
  ): Promise<boolean> {
    const attempt = this.renew();
    this.place = place;
    this.forgetVoices();
    this.show({ ...CLOSED, line: this.view.line, count });
    try {
      const deaf = this.deaf ?? (await this.listen());
      if (attempt !== this.attempt) {
        if (deaf !== this.deaf) deaf.forEach((off) => off());
        return false;
      }
      this.deaf = deaf;
      const turn = this.muted ? null : this.turn;
      const state = await this.ask(turn, after);
      if (attempt !== this.attempt) {
        void this.send(state.runId, { do: "stop" });
        return false;
      }
      this.apply(this.early.get(state.runId) ?? state);
      // It changed on the way.
      if (turn && this.turn && this.turn.delay !== turn.delay) {
        void this.order({ do: "delay", ms: this.turn.delay });
      }
    } catch (e) {
      if (attempt === this.attempt) this.fail(toCommandError(e));
      return false;
    }
    const phase = this.view.state?.phase;
    return phase === "loading" ? this.untilReady() : phase !== "error";
  }

  /** Asks for the song. */
  protected ask(turn: SingTurn | null, after: string | null): Promise<SingState> {
    const { itemId, volume } = this;
    forgetRested();
    return api.karaokeSing({ itemId, ...volume, turn, after });
  }

  private listen(): Promise<(() => void)[]> {
    return settleListeners([
      events.onKaraokeSing((state) => this.receive(state)),
      events.onKaraokeVoice((voice) => this.hear(voice)),
    ]);
  }

  /** Hears of the songs that nobody opens here too, for as long as the screen is there. */
  async attend(): Promise<void> {
    const deaf = await this.listen();
    if (this.changed && !this.deaf) this.deaf = deaf;
    else deaf.forEach((off) => off());
  }

  /** Until the song that is being opened can be played, for the last one that waits for it. */
  private untilReady(): Promise<boolean> {
    this.ready?.(false);
    return new Promise((resolve) => (this.ready = resolve));
  }

  /** «3, 2, 1», and it goes on from where it is. */
  countIn(count = 3): void {
    clearTimeout(this.counting);
    this.show({ ...this.view, count });
    this.counting = setTimeout(() => {
      // Nobody is looking: it waits, in pause.
      if (document.hidden) this.show({ ...this.view, count: null });
      else if (count > 1) this.countIn(count - 1);
      else {
        this.show({ ...this.view, count: 0 });
        void this.play();
      }
    }, COUNT_MS);
  }

  /** One line and nothing else. */
  async playLine(line: LyricLine): Promise<void> {
    clearTimeout(this.ending);
    this.part = { line, began: false };
    this.show({ ...this.view, line: line.start });
    await this.play(line.start - ROOM_MS);
  }

  pause(): void {
    this.asked++;
    // Whoever changes their mind before going on without the microphone can still choose.
    if (!isPlaying(this.view)) this.muted = false;
    this.rest();
    void this.order({ do: "pause" });
  }

  /** Neither counts nor hears a line. */
  private rest(): void {
    clearTimeout(this.counting);
    this.starting = false;
    this.leaveLine();
    this.show({ ...this.view, count: null });
  }

  seek(ms: number): void {
    this.place = Math.max(0, Math.round(ms));
    this.forgetVoices();
    void this.order({ do: "seek", ms: this.place });
  }

  setVolume(volume: Volume): void {
    this.volume = volume;
    if (this.dragged) {
      this.dragged.volume = volume;
      return;
    }
    void this.order({ do: "volume", ...volume });
    const timer = setTimeout(() => {
      const last = this.dragged?.volume;
      this.dragged = null;
      if (last && last !== volume) this.setVolume(last);
    }, VOLUME_MS);
    this.dragged = { volume, timer };
  }

  /** Milliseconds of the song that are being heard now. */
  now(): number {
    const { state } = this.view;
    if (this.place !== null || !state) return this.place ?? 0;
    if (state.phase !== "playing") return state.ms;
    return state.ms + Math.min(DRIFT_MS, Math.max(0, Date.now() - state.at));
  }

  setLag(lag: number): void {
    this.lag = lag;
    this.followers.forEach((follow) => follow());
  }

  /** Who sings from the next time that it opens. */
  setTurn(turn: SingTurn | null): void {
    this.turn = turn;
    this.muted = false;
  }

  /** How late the voice comes, for what is sung from now on. */
  setDelay(delay: number): void {
    if (!this.turn || this.turn.delay === delay) return;
    this.turn = { ...this.turn, delay };
    void this.order({ do: "delay", ms: delay });
  }

  /** It goes on without the microphone, and so without points. */
  mute(): void {
    this.muted = true;
    this.countIn();
  }

  /** The place where somebody was heard for the last time; null if the microphone is not open. */
  spoke(): number | null {
    return this.view.state?.microphone ? this.lastWord : null;
  }

  /** How loud they are heard now, from 0 to 1. */
  loudness(): number {
    const { state } = this.view;
    const last = this.voices[this.voices.length - 1];
    return (state?.microphone || state?.remote) && last ? last.level : 0;
  }

  private hear(voice: SingVoice): void {
    if (voice.runId !== this.view.state?.runId) return;
    if (this.voices.push(voice) > VOICES * 2) this.voices.splice(0, VOICES);
    if (voice.heard) this.lastWord = voice.ms;
  }

  private forgetVoices(): void {
    this.voices.length = 0;
  }

  /** The place that whoever sings is hearing, for all that is drawn. */
  heard(): number {
    return Math.max(0, this.now() - this.lag);
  }

  /** From where it is, or from `ms`. */
  private async play(ms?: number): Promise<void> {
    const asked = ++this.asked;
    const { state, error, count } = this.view;
    if (!state || error || state.phase === "ended") {
      const closed = ms === undefined && !error && state && isClosed(state) ? state : null;
      if (!(await this.open(count, ms ?? closed?.ms, closed?.runId))) return;
    } else if (state.phase === "loading" && !(await this.untilReady())) return;
    if (asked !== this.asked) return;
    if (ms !== undefined) this.seek(ms);
    const taking = this.order({ do: "play", microphone: !!this.turn && !this.muted });
    this.starting = true;
    this.show(this.view);
    const taken = await taking;
    // Nobody can see the window, though the page may not know: it waits, in pause.
    if (!taken && asked === this.asked) this.rest();
  }

  private close(): void {
    const { state } = this.view;
    this.renew();
    this.changed = null;
    this.part = null;
    this.place = null;
    this.view = CLOSED;
    document.removeEventListener("visibilitychange", this.onVisibility);
    // Whoever sings somewhere else goes on, and is heard without the screen.
    if (state && !state.remote) void this.send(state.runId, { do: "stop" });
    this.deaf?.forEach((off) => off());
    this.deaf = null;
    this.forgetVoices();
  }

  /** Leaves behind whatever was going on. */
  private renew(): number {
    this.ready?.(false);
    this.ready = null;
    this.early.clear();
    clearInterval(this.beat);
    this.beat = undefined;
    this.starting = false;
    clearTimeout(this.counting);
    clearTimeout(this.ending);
    clearTimeout(this.dragged?.timer);
    this.dragged = null;
    return ++this.attempt;
  }

  /** Whether the song gets it. */
  private order(order: SingOrder): Promise<boolean> {
    const { state } = this.view;
    return state ? this.send(state.runId, order) : Promise.resolve(false);
  }

  private async send(runId: string, order: SingOrder): Promise<boolean> {
    try {
      return await api.karaokeOrder(runId, order);
    } catch (e) {
      // The last word of a song that is closed is nobody's problem.
      if (runId === this.view.state?.runId) this.fail(toCommandError(e));
      return false;
    }
  }

  protected receive(state: SingState): void {
    if (!this.view.state) this.early.set(state.runId, state);
    else if (state.runId === this.view.state.runId) this.apply(state);
  }

  /** Leaves the one that there was for one that nobody opened here. */
  protected adopt(state: SingState): void {
    this.renew();
    this.place = null;
    this.forgetVoices();
    this.view = CLOSED;
    this.apply(state);
  }

  private apply(state: SingState): void {
    if (state.phase === "error") return this.fail(state.error ?? UNSAID, state);
    const playing = state.phase === "playing";
    if (playing || state.ms === this.place) this.place = null;
    const { count, state: before } = this.view;
    if (state.microphone && !before?.microphone) this.lastWord = state.ms;
    // It plays, or it can't.
    const settled = playing || (!!state.why && CANNOT.includes(state.why));
    if (settled) clearTimeout(this.counting);
    // It stopped for another reason, or it is over.
    const stopped = state.phase === "ended" || state.why !== before?.why;
    if (settled || stopped) this.starting = false;
    const why = isClosed(state) && before?.phase === "paused" ? this.view.why : state.why;
    this.show({ ...this.view, state, why, count: settled ? null : count });
    if (this.part) this.follow(this.part, state);
    if (state.phase === "loading") return;
    this.ready?.(true);
    this.ready = null;
  }

  private fail(error: CommandError, state = this.view.state): void {
    clearTimeout(this.counting);
    this.starting = false;
    this.leaveLine();
    this.show({ ...this.view, state, error, count: null });
    this.ready?.(false);
    this.ready = null;
  }

  /** The line that is heard alone: it ends where it ends, or when the song stops by itself. */
  private follow(part: { line: LyricLine; began: boolean }, state: SingState): void {
    const { start, end } = part.line;
    if (state.phase === "playing") {
      // Still in the line before.
      if (state.ms > end + 2 * ROOM_MS || state.ms < start - 2 * ROOM_MS) return;
      part.began = true;
      clearTimeout(this.ending);
      this.ending = setTimeout(() => this.pause(), Math.max(0, end + ROOM_MS - this.now()));
    } else if (part.began || state.phase === "ended" || state.why === "output") this.leaveLine();
  }

  private leaveLine(): void {
    clearTimeout(this.ending);
    this.part = null;
    if (this.view.line !== null) this.show({ ...this.view, line: null });
  }

  private show(view: SingerView): void {
    this.view = view;
    if (!(isPlaying(view) || this.starting) || view.state?.remote) {
      clearInterval(this.beat);
      this.beat = undefined;
    } else if (document.hidden) {
      void this.order({ do: "pause" });
    } else {
      this.beat ??= setInterval(() => {
        if (!document.hidden) void this.order({ do: "alive" });
      }, ALIVE_MS);
    }
    this.changed?.();
    this.followers.forEach((follow) => follow());
    this.roll();
  }

  /** One loop for all of them, and none while nothing moves. */
  private roll(): void {
    if (this.frame !== undefined || this.followers.size === 0 || !isPlaying(this.view)) return;
    this.frame = requestAnimationFrame((frame) => {
      this.frame = undefined;
      if (frame - this.drawn >= FRAME_MS) {
        this.drawn = frame;
        this.followers.forEach((follow) => follow(frame));
      }
      this.roll();
    });
  }

  private readonly onVisibility = () => {
    const { state } = this.view;
    if (document.hidden && state?.phase === "playing" && !state.remote) this.pause();
  };
}
