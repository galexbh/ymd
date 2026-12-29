// The program that plays a prepared song, for the screen that is open: it is opened with it and
// closed when it goes. While the song plays, and only if the window can be seen, it is told that
// somebody is still there; without that it stops by itself in two seconds.
import { api, toCommandError } from "../../ipc/commands";
import { events } from "../../ipc/events";
import type { CommandError, LyricLine, SingOrder, SingState } from "../../ipc/types";

export const ALIVE_MS = 800;
/** Each number of «3, 2, 1». */
export const COUNT_MS = 600;
/** With no news for longer than this, the position stops where it is. */
const DRIFT_MS = 1000;
/** Between two orders while a volume is dragged. */
const VOLUME_MS = 80;
/** Room at each end of a line that is heard alone. */
const ROOM_MS = 150;

export interface Volume {
  music: number;
  voice: number;
}

export interface SingerView {
  /** null while there is no song open */
  state: SingState | null;
  error: CommandError | null;
  /** 3, 2, 1 before it plays, and 0 from when it was asked to until it does */
  count: number | null;
  /** start of the line that is heard alone */
  line: number | null;
}

const CLOSED: SingerView = { state: null, error: null, count: null, line: null };
const UNSAID: CommandError = { code: "karaoke_failed", detail: "" };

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

export class Singer {
  view = CLOSED;
  /** the screen, while it is there */
  private changed: (() => void) | null = null;
  /** The last time it was opened or closed: what an older one was waiting for is of no use. */
  private attempt = 0;
  /** what came before the answer that says which song it is, by run */
  private readonly early = new Map<string, SingState>();
  /** where it was sent, until it says that it is there */
  private place: number | null = null;
  /** who follows the song frame by frame */
  private readonly followers = new Set<() => void>();
  private frame: number | undefined;
  /** what stops listening to it */
  private deaf: (() => void) | null = null;
  /** who waits for the song to be ready */
  private ready: ((ok: boolean) => void) | null = null;
  private beat: ReturnType<typeof setInterval> | undefined;
  private counting: Timer | undefined;
  private ending: Timer | undefined;
  private part: { line: LyricLine; began: boolean } | null = null;
  private dragged: { volume: Volume; timer: Timer } | null = null;

  constructor(
    private readonly itemId: number,
    private volume: Volume,
  ) {}

  /** For `useSyncExternalStore`. With the screen, the song goes too. */
  readonly subscribe = (changed: () => void): (() => void) => {
    this.changed = changed;
    document.addEventListener("visibilitychange", this.onVisibility);
    return () => this.close();
  };

  /** Calls it at every frame while the song plays, and whenever it jumps or stops. */
  readonly onFrame = (follow: () => void): (() => void) => {
    this.followers.add(follow);
    this.roll();
    return () => this.followers.delete(follow);
  };

  /** Opens the song, in pause; with `count`, about to play. Resolves to whether it can. */
  async open(count: number | null = null, place = 0): Promise<boolean> {
    const attempt = this.renew();
    this.place = place;
    this.show({ ...CLOSED, line: this.view.line, count });
    try {
      const deaf = this.deaf ?? (await events.onKaraokeSing((state) => this.receive(state)));
      if (attempt !== this.attempt) {
        if (deaf !== this.deaf) deaf();
        return false;
      }
      this.deaf = deaf;
      const { music, voice } = this.volume;
      const state = await api.karaokeSing(this.itemId, music, voice);
      if (attempt !== this.attempt) {
        this.send(state.runId, { do: "stop" });
        return false;
      }
      this.apply(this.early.get(state.runId) ?? state);
    } catch (e) {
      if (attempt === this.attempt) this.fail(toCommandError(e));
      return false;
    }
    const phase = this.view.state?.phase;
    if (phase !== "loading") return phase !== "error";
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
    clearTimeout(this.counting);
    this.leaveLine();
    this.show({ ...this.view, count: null });
    this.order({ do: "pause" });
  }

  seek(ms: number): void {
    this.place = Math.max(0, Math.round(ms));
    this.order({ do: "seek", ms: this.place });
  }

  setVolume(volume: Volume): void {
    this.volume = volume;
    if (this.dragged) {
      this.dragged.volume = volume;
      return;
    }
    this.order({ do: "volume", ...volume });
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

  /** From where it is, or from `ms`. */
  private async play(ms?: number): Promise<void> {
    const { state, error, count } = this.view;
    const from = ms ?? (state && isClosed(state) ? state.ms : undefined);
    if (!state || error || state.phase === "ended") {
      if (!(await this.open(count, from))) return;
    }
    if (from !== undefined) this.seek(from);
    this.order({ do: "play" });
  }

  private close(): void {
    const { state } = this.view;
    this.renew();
    this.changed = null;
    this.part = null;
    this.place = null;
    this.view = CLOSED;
    document.removeEventListener("visibilitychange", this.onVisibility);
    if (state) this.send(state.runId, { do: "stop" });
    this.deaf?.();
    this.deaf = null;
  }

  /** Leaves behind whatever was going on. */
  private renew(): number {
    this.ready?.(false);
    this.ready = null;
    this.early.clear();
    clearInterval(this.beat);
    this.beat = undefined;
    clearTimeout(this.counting);
    clearTimeout(this.ending);
    clearTimeout(this.dragged?.timer);
    this.dragged = null;
    return ++this.attempt;
  }

  private order(order: SingOrder): void {
    if (this.view.state) this.send(this.view.state.runId, order);
  }

  private send(runId: string, order: SingOrder): void {
    api.karaokeOrder(runId, order).catch((e: unknown) => {
      // The last word of a song that is closed is nobody's problem.
      if (runId === this.view.state?.runId) this.fail(toCommandError(e));
    });
  }

  private receive(state: SingState): void {
    if (!this.view.state) this.early.set(state.runId, state);
    else if (state.runId === this.view.state.runId) this.apply(state);
  }

  private apply(state: SingState): void {
    if (state.phase === "error") return this.fail(state.error ?? UNSAID, state);
    const playing = state.phase === "playing";
    if (playing || state.ms === this.place) this.place = null;
    const { count } = this.view;
    // It plays, or there is nowhere to play it.
    this.show({ ...this.view, state, count: playing || state.why === "output" ? null : count });
    if (this.part) this.follow(this.part, state);
    if (state.phase === "loading") return;
    this.ready?.(true);
    this.ready = null;
  }

  private fail(error: CommandError, state = this.view.state): void {
    clearTimeout(this.counting);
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
    if (!isPlaying(view)) {
      clearInterval(this.beat);
      this.beat = undefined;
    } else if (document.hidden) {
      this.order({ do: "pause" });
    } else {
      this.beat ??= setInterval(() => {
        if (!document.hidden) this.order({ do: "alive" });
      }, ALIVE_MS);
    }
    this.changed?.();
    this.followers.forEach((follow) => follow());
    this.roll();
  }

  /** One loop for all of them, and none while nothing moves. */
  private roll(): void {
    if (this.frame !== undefined || this.followers.size === 0 || !isPlaying(this.view)) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = undefined;
      this.followers.forEach((follow) => follow());
      this.roll();
    });
  }

  private readonly onVisibility = () => {
    if (document.hidden && this.view.state?.phase === "playing") this.pause();
  };
}
