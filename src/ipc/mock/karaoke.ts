// The Karaoke part of the fake backend: preparing songs, their lyrics, and the program that plays
// them. `MockBackend` gives it the clock, the catalog and the turn, and passes the commands on.
import {
  EVT_KARAOKE_PREP,
  EVT_KARAOKE_SING,
  EVT_KARAOKE_SONGS,
  LYRICS_MAX,
  type CommandError,
  type DepId,
  type DepsReport,
  type ErrorCode,
  type HistoryItem,
  type KaraokeFound,
  type KaraokeLyrics,
  type KaraokeOptions,
  type KaraokePrep,
  type KaraokePrepRequest,
  type KaraokePrepStage,
  type KaraokeSong,
  type LyricLine,
  type LyricLineEdit,
  type LyricsSource,
  type SingOrder,
  type SingState,
} from "../types";
import type { MockClock, TimerId } from "./clock";
import {
  DEP_CATALOG,
  FOUND,
  PAPER_NIGHT,
  SONG_MS,
  SONG_SEED,
  lyricLine,
  type SongSeed,
} from "./fixtures";

export interface KaraokeHost {
  clock: MockClock;
  /** simulated milliseconds in a real one */
  speed: number;
  emit: (event: string, payload: unknown) => void;
  item: (id: number) => HistoryItem | undefined;
  installed: (id: DepId) => boolean;
  install: (id: DepId) => Promise<DepsReport>;
  /** the heavy work goes one at a time: see whose turn it is */
  next: () => void;
}

/** What the site takes to say whether it has lyrics. */
const LOOK_MS = 900;
/** And LRCLIB, to look for some. */
const FIND_MS = 500;
/** Each stage of a preparation: its steps, and what each one takes. */
const STAGES: [KaraokePrepStage, number, number][] = [
  ["lyrics", 1, 600],
  ["audio", 1, 400],
  ["separating", 10, 400],
  ["melody", 5, 100],
  ["timing", 5, 100],
];
type AddonOfSong = "separator" | "karaoke" | "transcriber";
/** What it takes to time the lyrics of a song again, and to open it. */
const TIMING_MS = 800;
const OPEN_MS = 300;
const POSITION_MS = 100;
/** Without orders: what it goes on for, and what it stays open for. */
const SILENCE_MS = 2000;
const CLOSE_MS = 30_000;

const commandError = (code: ErrorCode, detail: string): CommandError => ({ code, detail });
const copy = <T>(v: T): T => structuredClone(v);

interface Prepared {
  song: Omit<KaraokeSong, "missing">;
  lines: LyricLine[];
}

export class MockKaraoke {
  /** newest first */
  private songs: Prepared[] = [];
  private runs: KaraokePrep[] = [];
  /** the lyrics each run was asked for with */
  private readonly asked = new Map<string, KaraokePrepRequest["lyrics"]>();
  private sing: SingState | null = null;
  private lastOrder = 0;
  private ticking: TimerId | null = null;
  private refuses: ErrorCode | null = null;
  private noFind: ErrorCode | null = null;
  private nextRun = 1;

  constructor(private readonly host: KaraokeHost) {}

  // ───────────── what a test can do ─────────────

  /** The songs of `SONG_SEED`, with their catalog entries. */
  seed(items: HistoryItem[]): void {
    this.songs = SONG_SEED.flatMap((seed, i) =>
      seed.source ? [this.prepared(items[i], seed.source, seed)] : [],
    );
  }

  fail(itemId: number, code: ErrorCode, detail: string): void {
    const run = this.runs.find((r) => r.itemId === itemId);
    if (!run) throw new Error(`item ${itemId} is not being prepared`);
    this.end(run, code, detail);
  }

  /** What opening a song fails with from now on; null = it works. */
  setSingFails(code: ErrorCode | null): void {
    this.refuses = code;
  }

  /** What looking for lyrics fails with from now on; null = it works. */
  setFindFails(code: ErrorCode | null): void {
    this.noFind = code;
  }

  /** The song stops by itself: the speakers were unplugged, or the program broke. */
  interrupt(why: "output" | "error"): void {
    if (!this.sing) throw new Error("nobody is singing");
    if (why === "output") this.setSing({ phase: "paused", why });
    else {
      const error = { code: "karaoke_failed" as const, detail: "it ended with code 3" };
      this.setSing({ phase: "error", error });
    }
  }

  snapshot() {
    return copy({ songs: this.list(), preps: this.runs, sing: this.sing });
  }

  // ───────────── the turn ─────────────

  get busy(): boolean {
    return this.runs.some((r) => r.stage !== "queued" && r.stage !== "error");
  }

  /** Whether it needs those programs now. */
  get working(): boolean {
    return this.runs.some((r) => r.stage !== "error");
  }

  get singing(): boolean {
    return !!this.sing && this.sing.phase !== "ended" && this.sing.phase !== "error";
  }

  /** Starts the first one that waits; false if there is none. */
  start(): boolean {
    const run = this.runs.find((r) => r.stage === "queued");
    if (!run) return false;
    this.stage(run, 0, 0);
    return true;
  }

  // ───────────── commands ─────────────

  handle(cmd: string, a: Record<string, unknown>): unknown {
    switch (cmd) {
      case "karaoke_songs":
        return this.list();
      case "karaoke_options":
        return this.options(Number(a.itemId));
      case "karaoke_find":
        return this.lookFor(Number(a.itemId), String(a.words));
      case "karaoke_prepare":
        return this.prepare(a.request as KaraokePrepRequest);
      case "karaoke_cancel":
        this.drop((r) => r.runId === a.runId);
        return null;
      case "karaoke_preps":
        return copy(this.runs);
      case "karaoke_install":
        return this.install(String(a.runId));
      case "karaoke_lyrics":
        return this.lyrics(this.find(Number(a.itemId)));
      case "karaoke_save_lyrics":
        return this.save(Number(a.itemId), a.lines as LyricLineEdit[]);
      case "karaoke_paste_lyrics":
        return this.paste(Number(a.itemId), String(a.text));
      case "karaoke_remove":
        this.remove((p) => p.song.itemId === a.itemId);
        return null;
      case "karaoke_sing":
        return this.open(Number(a.itemId));
      case "karaoke_order":
        return this.order(String(a.runId), a.order as SingOrder);
      default:
        throw commandError("unknown", `mock backend: unhandled command "${cmd}"`);
    }
  }

  /** The entries that left the catalog take their songs with them. */
  forget(): void {
    const gone = (itemId: number) => !this.host.item(itemId);
    this.drop((r) => gone(r.itemId));
    if (this.songs.some((p) => gone(p.song.itemId))) this.remove((p) => gone(p.song.itemId));
  }

  private list(): KaraokeSong[] {
    return this.songs.map(({ song }) => ({
      ...song,
      missing: !this.host.item(song.itemId)?.exists,
    }));
  }

  private find(itemId: number): Prepared {
    const found = this.songs.find((p) => p.song.itemId === itemId);
    if (!found) throw commandError("song_damaged", "it is not prepared");
    return found;
  }

  private remove(which: (p: Prepared) => boolean): void {
    this.songs = this.songs.filter((p) => !which(p));
    this.host.emit(EVT_KARAOKE_SONGS, null);
  }

  // ───────────── preparing ─────────────

  /** YouTube has written lyrics for the audios, and the other sites have none. */
  private async options(itemId: number): Promise<KaraokeOptions> {
    const item = this.host.item(itemId);
    if (!item) throw commandError("file_changed", "it is no longer in the catalog");
    await new Promise<void>((resolve) => this.host.clock.setTimeout(resolve, LOOK_MS));
    const site = item.extractor === "youtube";
    return {
      written: site && item.kind === "audio" ? "es" : null,
      draft: site || this.host.installed("transcriber"),
      prepared: this.songs.some((p) => p.song.itemId === itemId),
    };
  }

  /** LRCLIB has something for any words but `zzz`. */
  private async lookFor(itemId: number, words: string): Promise<KaraokeFound[]> {
    if (!this.host.item(itemId)) throw commandError("file_changed", "it is no longer there");
    await new Promise<void>((resolve) => this.host.clock.setTimeout(resolve, FIND_MS));
    if (this.noFind) throw commandError(this.noFind, "LRCLIB does not answer");
    return !words.trim() || words.includes("zzz") ? [] : copy(FOUND);
  }

  private prepare({ itemId, lyrics }: KaraokePrepRequest): KaraokePrep {
    const item = this.host.item(itemId);
    if (!item?.exists) throw commandError("file_changed", "the file is gone");
    if (lyrics.kind === "pasted") checkText(lyrics.text);
    const busy = this.runs.find((r) => r.itemId === itemId && r.stage !== "error");
    if (busy) return copy(busy);
    this.runs = this.runs.filter((r) => r.itemId !== itemId);
    const run: KaraokePrep = {
      runId: `prep-${this.nextRun++}`,
      itemId,
      title: item.title,
      stage: "queued",
      progress: null,
      eta: null,
      missing: null,
      error: null,
    };
    this.asked.set(run.runId, lyrics);
    this.runs.push(run);
    this.set(run, {});
    this.host.clock.setTimeout(() => this.look(run), 0);
    return copy(run);
  }

  /** What it can't do without is looked at before its turn. */
  private look(run: KaraokePrep): void {
    if (!this.waiting(run)) return;
    if (!this.lacks(run, this.absent())) this.host.next();
  }

  private lacks(run: KaraokePrep, absent: AddonOfSong[]): boolean {
    if (absent.length === 0) return false;
    run.missing = absent.reduce((sum, id) => sum + DEP_CATALOG[id].size, 0);
    this.end(run, `${absent[0]}_missing`, "it is not installed");
    return true;
  }

  private waiting = (run: KaraokePrep) => run.stage === "queued" && this.runs.includes(run);

  /** What every song needs. */
  private absent(): AddonOfSong[] {
    return (["separator", "karaoke"] as const).filter((id) => !this.host.installed(id));
  }

  /** A draft of another site is heard by the Transcriptor. Only once the site was asked is it known. */
  private deaf(run: KaraokePrep): AddonOfSong[] {
    const draft = this.asked.get(run.runId)?.kind === "draft";
    const listens = draft && this.host.item(run.itemId)?.extractor !== "youtube";
    return listens && !this.host.installed("transcriber") ? ["transcriber"] : [];
  }

  private async install(runId: string): Promise<DepsReport> {
    const run = this.runs.find((r) => r.runId === runId && r.missing !== null);
    if (!run) throw commandError("unknown", "that song is not waiting for anything");
    const [first = "karaoke", ...rest] = [...this.absent(), ...this.deaf(run)];
    let report = await this.host.install(first);
    let before: DepId = first;
    for (const id of rest) {
      // Canceled, the others are not started.
      if (!this.host.installed(before)) break;
      report = await this.host.install(id);
      before = id;
    }
    return report;
  }

  private stage(run: KaraokePrep, at: number, step: number): void {
    if (run.stage === "error" || !this.runs.includes(run)) return;
    if (at === STAGES.length) return this.finish(run);
    const [stage, steps, ms] = STAGES[at];
    if (stage === "audio" && this.lacks(run, this.deaf(run))) return;
    const progress = steps > 1 ? step / steps : null;
    // As long as a song of four minutes takes.
    const eta = stage === "separating" && step > 0 ? (steps - step) * 6 : null;
    this.set(run, { stage, progress, eta });
    const last = step + 1 >= steps;
    this.host.clock.setTimeout(
      () => (last ? this.stage(run, at + 1, 0) : this.stage(run, at, step + 1)),
      ms,
    );
  }

  private finish(run: KaraokePrep): void {
    const lyrics = this.asked.get(run.runId)!;
    const item = this.host.item(run.itemId)!;
    const made = this.prepared(item, lyrics.kind);
    if (lyrics.kind === "pasted") made.lines = timed(lyrics.text);
    this.songs = [made, ...this.songs.filter((p) => p.song.itemId !== run.itemId)];
    this.host.emit(EVT_KARAOKE_SONGS, null);
    this.set(run, { stage: "done", progress: null, eta: null });
    this.host.next();
  }

  private prepared(item: HistoryItem, source: LyricsSource, seed: Partial<SongSeed> = {}) {
    const lines = copy(PAPER_NIGHT);
    // A program that listens is not sure of everything.
    if (source === "written" || source === "found") lines.forEach((line) => (line.sure = true));
    const { itemId, title, thumbnail } = { ...item, itemId: item.id };
    const marks = seed.marks ?? "words";
    const reviewed = seed.reviewed ?? false;
    const song = { itemId, title, thumbnail, ms: SONG_MS, source, marks, reviewed };
    return { song, lines } satisfies Prepared;
  }

  private end(run: KaraokePrep, code: ErrorCode, detail: string): void {
    this.set(run, { stage: "error", progress: null, eta: null, error: { code, detail } });
    this.host.next();
  }

  /** Changes a run and announces it; a finished one leaves the list. */
  private set(run: KaraokePrep, change: Partial<KaraokePrep>): void {
    Object.assign(run, change);
    if (run.stage === "done" || run.stage === "canceled") {
      this.runs = this.runs.filter((r) => r !== run);
      this.asked.delete(run.runId);
    }
    this.host.emit(EVT_KARAOKE_PREP, copy(run));
  }

  private drop(which: (run: KaraokePrep) => boolean): void {
    for (const run of this.runs.filter(which)) this.set(run, { stage: "canceled" });
    this.host.clock.setTimeout(() => this.host.next(), 0);
  }

  // ───────────── lyrics ─────────────

  private lyrics({ song, lines }: Prepared): KaraokeLyrics {
    const { itemId, source, marks, reviewed } = song;
    return copy({ itemId, source, marks, reviewed, lines });
  }

  /** The lines that did not change keep their words; the rest are timed again. */
  private async save(itemId: number, edits: LyricLineEdit[]): Promise<KaraokeLyrics> {
    const prepared = this.find(itemId);
    await new Promise<void>((resolve) => this.host.clock.setTimeout(resolve, TIMING_MS));
    const kept = edits.filter(({ text }) => text.trim());
    if (kept.length === 0) throw commandError("no_lyrics", "every line is empty");
    let from = 0;
    prepared.lines = kept.map(({ text, start }) => {
      const same = prepared.lines.find((l) => l.start === start && textOf(l) === text.trim());
      const begin = start ?? from;
      const line = same ?? lyricLine(text.trim(), begin, begin + 2500);
      from = line.end + 100;
      return { ...line, sure: true };
    });
    prepared.song.reviewed = true;
    this.host.emit(EVT_KARAOKE_SONGS, null);
    return this.lyrics(prepared);
  }

  private async paste(itemId: number, text: string): Promise<KaraokeLyrics> {
    const prepared = this.find(itemId);
    checkText(text);
    await new Promise<void>((resolve) => this.host.clock.setTimeout(resolve, TIMING_MS));
    prepared.lines = timed(text);
    Object.assign(prepared.song, { source: "pasted", reviewed: false });
    this.host.emit(EVT_KARAOKE_SONGS, null);
    return this.lyrics(prepared);
  }

  // ───────────── singing ─────────────

  private async open(itemId: number): Promise<SingState> {
    if (this.refuses) throw commandError(this.refuses, "it could not be opened");
    this.find(itemId);
    this.stopTicking();
    const run = `sing-${this.nextRun++}`;
    this.sing = {
      runId: run,
      itemId,
      phase: "loading",
      ms: 0,
      at: Date.now(),
      why: null,
      error: null,
    };
    this.lastOrder = this.host.clock.now();
    this.host.clock.setTimeout(() => {
      if (this.sing?.runId === run && this.sing.phase === "loading") {
        this.setSing({ phase: "paused", why: "asked" });
        this.tick();
      }
    }, OPEN_MS);
    return copy(this.sing);
  }

  private order(runId: string, order: SingOrder): boolean {
    const sing = this.sing;
    // It was closed meanwhile: there is nobody to tell.
    if (!sing || sing.runId !== runId || !this.singing) return false;
    this.lastOrder = this.host.clock.now();
    switch (order.do) {
      case "play":
        this.setSing({ phase: "playing", why: null });
        break;
      case "pause":
        this.setSing({ phase: "paused", why: "asked" });
        break;
      case "seek":
        this.setSing({ ms: order.ms });
        break;
      case "stop":
        this.stopTicking();
        this.sing = null;
        break;
    }
    return true;
  }

  private tick(): void {
    this.ticking = this.host.clock.setTimeout(() => {
      if (!this.sing || !this.singing) return;
      const quiet = (this.host.clock.now() - this.lastOrder) / this.host.speed;
      if (quiet >= CLOSE_MS) return this.setSing({ phase: "ended", why: "silence" });
      if (this.sing.phase === "playing") {
        const ms = Math.min(SONG_MS, this.sing.ms + POSITION_MS);
        if (ms === SONG_MS) return this.setSing({ phase: "ended", ms, why: null });
        if (quiet > SILENCE_MS) this.setSing({ phase: "paused", ms, why: "silence" });
        else this.setSing({ ms });
      }
      this.tick();
    }, POSITION_MS);
  }

  private stopTicking(): void {
    if (this.ticking !== null) this.host.clock.clearTimeout(this.ticking);
    this.ticking = null;
  }

  private setSing(change: Partial<SingState>): void {
    this.sing = { ...this.sing!, ...change, at: Date.now() };
    this.host.emit(EVT_KARAOKE_SING, copy(this.sing));
  }
}

const textOf = (line: LyricLine) => line.words.map((w) => w.text).join(" ");

/** What was pasted is looked at before anything else. */
function checkText(text: string): void {
  if ([...text].length > LYRICS_MAX) throw commandError("lyrics_too_long", "too many characters");
  if (!/[\p{L}\p{N}]/u.test(text)) throw commandError("no_lyrics", "there were no words in it");
}

/** Lyrics without times, spread over the song. */
function timed(text: string): LyricLine[] {
  const lines = text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
  const each = (SONG_MS - 4000) / Math.max(1, lines.length);
  return lines.map((line, i) => {
    const start = Math.round(4000 + i * each);
    return { ...lyricLine(line, start, Math.round(start + each * 0.85)), sure: i !== 1 };
  });
}
