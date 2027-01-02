// The Karaoke part of the fake backend: preparing songs, their lyrics, and the program that plays
// them. `MockBackend` gives it the clock, the catalog and the turn, and passes the commands on.
import {
  type IncludedArt,
  EVT_KARAOKE_CHECK,
  EVT_KARAOKE_PREP,
  EVT_KARAOKE_SING,
  EVT_KARAOKE_SONGS,
  EVT_KARAOKE_VOICE,
  KEY_MAX,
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
  type SingRequest,
  type SingScore,
  type SingState,
  type SingTurn,
  type SingVerdict,
  type SingVoice,
  type SoundCheck,
  type SoundCheckRequest,
  type SoundDevices,
} from "../types";
import { artOf } from "./art";
import { MockCharacters } from "./characters";
import { bytesOf } from "./shelf";
import { MockVenues } from "./venues";
import type { MockClock, TimerId } from "./clock";
import {
  DEP_CATALOG,
  FOUND,
  PAPER_NIGHT,
  SONG_MS,
  SONG_SEED,
  SOUND_DEVICES,
  SUNG,
  lyricLine,
  notesFor,
  pulseFor,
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
/** What the catalog takes to have something written. */
const SAVE_MS = 20;
/** Without orders: what it goes on for, and what it stays open for. */
const SILENCE_MS = 2000;
const CLOSE_MS = 30_000;
/** Between two moments of a voice, and what it takes to open a microphone. */
const VOICE_MS = 33;
const LISTEN_MS = 200;
/** The tones that measure the delay, and what each one takes. */
const TONES = 8;
const TONE_MS = 750;
/** How much of a line is sung well, by how it goes. */
const SHARES: Record<SingVerdict, number> = { perfect: 0.97, good: 0.8, almost: 0.5, missed: 0.05 };

const commandError = (code: ErrorCode, detail: string): CommandError => ({ code, detail });
const copy = <T>(v: T): T => structuredClone(v);

/** What the lyrics come from. Those of a room, only `prepareForRoom` asks for. */
type Asked = KaraokePrepRequest["lyrics"] | { kind: "room" };

interface Prepared {
  song: Omit<KaraokeSong, "missing" | "albums">;
  lines: LyricLine[];
}

/** Who is in front of the microphone. */
interface Person {
  /** how they sing each line, over and over */
  sings: SingVerdict[];
  /** what the microphone gets */
  heard: "voice" | "nothing";
}

/** Somebody's turn: its points begin again when the song does. */
interface Turn extends SingTurn {
  /** false once it goes on without a microphone */
  counts: boolean;
  /** lines that are over */
  over: number;
  /** how they sing each line, over and over; null for whoever is in front of the microphone */
  sings: SingVerdict[] | null;
  /** It is of a room: it leaves no mark, and it can't jump. */
  shared: boolean;
}

/** A song that was closed in the middle: after a long pause, or with no connection to the others. */
interface Left {
  sing: SingState;
  turn: Turn | null;
}

/** How what was sung for a room ended: to the end, because whoever sang left it, or for another
 * reason. */
export type SharedEnd = SingScore | "left" | "cut";

/** What came of telling how somebody goes who sings somewhere else: it is heard, it was closed or is
 * over, or something of this computer took its place. */
export type Heard = "on" | "over" | "aside";

export class MockKaraoke {
  /** newest first */
  private songs: Prepared[] = [];
  private runs: KaraokePrep[] = [];
  /** the lyrics each run was asked for with */
  private readonly asked = new Map<string, Asked>();
  /** who follows a run, besides the window */
  private readonly watched = new Map<string, (run: KaraokePrep) => void>();
  private sing: SingState | null = null;
  private turn: Turn | null = null;
  /** The run that was closed in the middle, to go on with it. */
  private left: Left | null = null;
  /** Who gets how a turn of a room ended. */
  private ends: ((how: SharedEnd) => void) | null = null;
  /** The last run of somebody else that was closed, or that is over. */
  private over: string | null = null;
  private check: SoundCheck | null = null;
  private checking: TimerId | null = null;
  private devices: SoundDevices = SOUND_DEVICES;
  private person: Person = { sings: SUNG, heard: "voice" };
  /** what the microphone fails with */
  private broken: "microphone" | "permission" | null = null;
  /** what the tones say; null when they are not heard */
  private late: number | null = 137;
  /** The key that the song that is open sounds in. */
  private sounds = 0;
  /** Whether the noise is taken out of what the microphone hears, for the song that is open or the
   * microphone that is being tried. */
  private clean = false;
  private noKey: ErrorCode | null = null;
  private lastOrder = 0;
  private ticking: TimerId | null = null;
  private refuses: ErrorCode | null = null;
  /** Whether somebody sings in the songs that are prepared. */
  private originals = true;
  private noFind: ErrorCode | null = null;
  private readonly tooLong = new Set<number>();
  private nextRun = 1;
  characters: MockCharacters;
  venues: MockVenues;

  constructor(private readonly host: KaraokeHost) {
    [this.characters, this.venues] = this.drawn(false);
  }

  /** The characters and the stages, with some of each on this computer. */
  private drawn(downloaded: boolean): [MockCharacters, MockVenues] {
    const host = { clock: this.host.clock, installed: () => this.host.installed("karaoke") };
    return [new MockCharacters(host, downloaded), new MockVenues(host, downloaded)];
  }

  // ───────────── what a test can do ─────────────

  /** The songs of `SONG_SEED`, with their catalog entries, and some characters and stages. */
  seed(items: HistoryItem[]): void {
    [this.characters, this.venues] = this.drawn(true);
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

  /** What saving the key of a song fails with from now on; null = it works. */
  setKeyFails(code: ErrorCode | null): void {
    this.noKey = code;
  }

  /** What looking for lyrics fails with from now on; null = it works. */
  setFindFails(code: ErrorCode | null): void {
    this.noFind = code;
  }

  /** The file of that entry lasts more than a song can. */
  setTooLong(itemId: number): void {
    this.tooLong.add(itemId);
  }

  /** Whether somebody sings in the songs that are prepared from now on. */
  setHasVoice(hasVoice: boolean): void {
    this.originals = hasVoice;
  }

  setPerson(person: Partial<Person>): void {
    this.person = { ...this.person, ...person };
  }

  setDevices(devices: Partial<SoundDevices>): void {
    this.devices = { ...this.devices, ...devices };
  }

  /** What every microphone fails with from now on; null = they work. */
  setMicrophoneFails(why: "microphone" | "permission" | null): void {
    this.broken = why;
  }

  /** What the tones say from now on; null = the microphone does not hear them. */
  setDelay(ms: number | null): void {
    this.late = ms;
  }

  /** The song stops by itself: something was unplugged, or the program broke. */
  interrupt(why: "output" | "microphone" | "error"): void {
    if (!this.sing) throw new Error("nobody is singing");
    if (why !== "error") this.setSing({ phase: "paused", why, microphone: false });
    else {
      const error = { code: "karaoke_failed" as const, detail: "it ended with code 3" };
      this.setSing({ phase: "error", error });
      this.endShared("cut");
    }
  }

  snapshot() {
    const { runs: preps, sing, check, sounds, clean } = this;
    return copy({ songs: this.list(), preps, sing, check, sounds, clean });
  }

  // ───────────── the turn ─────────────

  get busy(): boolean {
    return this.runs.some((r) => r.stage !== "queued" && r.stage !== "error");
  }

  /** Whether it needs those programs now. */
  get working(): boolean {
    return this.runs.some((r) => r.stage !== "error");
  }

  /** Whether its program is open: with a song, or trying a microphone. */
  get singing(): boolean {
    return this.isPlaying || this.check !== null;
  }

  private get isPlaying(): boolean {
    return !!this.sing && this.sing.phase !== "ended" && this.sing.phase !== "error";
  }

  /** Starts the first one that waits; false if there is none. */
  start(): boolean {
    const run = this.runs.find((r) => r.stage === "queued");
    if (!run) return false;
    this.stage(run, 0, 0);
    return true;
  }

  // ───────────── the rooms ─────────────

  /** A song that is prepared; null if it is not. */
  ready(
    itemId: number,
  ): { title: string; ms: number; hasVoice: boolean; lines: LyricLine[] } | null {
    const found = this.songs.find((p) => p.song.itemId === itemId);
    if (!found) return null;
    const { title, ms, hasVoice } = found.song;
    return copy({ title, ms, hasVoice, lines: found.lines });
  }

  /** Prepares it with the lyrics of a room, and says how it goes to whoever asks too. */
  prepareForRoom(itemId: number, tell: (run: KaraokePrep) => void): void {
    const { runId } = this.prepare({ itemId, lyrics: { kind: "room" } });
    this.watched.set(runId, tell);
  }

  /** Opens it for a turn of a room. With `goesOn`, where it was if it was closed in the middle. */
  async openShared(
    itemId: number,
    turn: SingTurn,
    ends: (how: SharedEnd) => void,
    goesOn: boolean,
  ): Promise<SingState> {
    if (this.refuses) throw commandError(this.refuses, "it could not be opened");
    const left = goesOn && this.left?.turn?.shared ? this.left : null;
    const state = left
      ? this.goOn(itemId, left)
      : this.begin(itemId, { ...turn, ...FRESH, shared: true });
    this.ends = ends;
    return state;
  }

  /** Somebody sings it somewhere else, and here it is heard. Null if something of this computer is
   * open. */
  hear(itemId: number, sings: SingVerdict[]): string | null {
    if (this.check || (this.isPlaying && !this.sing!.remote)) return null;
    this.clear();
    const turn = {
      name: "",
      difficulty: "normal",
      microphone: null,
      delay: 0,
      clean: false,
    } as const;
    this.turn = { ...turn, ...FRESH, sings, shared: true };
    this.sounds = 0;
    this.clean = false;
    this.sing = { ...this.fresh(itemId), remote: true };
    this.host.emit(EVT_KARAOKE_SING, copy(this.sing));
    return this.sing.runId;
  }

  /** Whoever is heard is at `ms`; null, if their voice does not arrive. */
  heardAt(runId: string, ms: number | null): Heard {
    if (this.over === runId) return "over";
    const { sing } = this;
    if (sing?.runId !== runId || !this.isPlaying) return "aside";
    if (ms === null) {
      // Until something of them is heard, nothing was lost.
      if (sing.phase === "playing") this.setSing({ phase: "paused", why: "waiting" });
      return "on";
    }
    this.speak(ms);
    this.setSing({ phase: "playing", why: null, ms, score: this.count(ms) });
    return "on";
  }

  /** All of what they sang was heard. */
  heardAll(runId: string): void {
    if (this.sing?.runId !== runId || !this.isPlaying) return;
    this.clear();
    this.over = runId;
  }

  /** Nobody sings for a room any more, here or somewhere else. */
  hush(): void {
    this.ends = null;
    if (this.left?.turn?.shared) this.left = null;
    if (this.isPlaying && this.turn?.shared) this.clear();
  }

  /** There is no way to the others for now: what was heard is over, and what is sung here waits where
   * it is. */
  rest(): void {
    if (!this.isPlaying || !this.turn?.shared) return;
    if (this.sing!.remote) return this.clear();
    this.stopTicking();
    this.leaves();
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
      case "karaoke_set_key":
        return this.setKey(Number(a.itemId), a.key);
      case "karaoke_notes": {
        const { song, lines } = this.find(Number(a.itemId));
        return song.hasVoice ? notesFor(lines) : [];
      }
      case "karaoke_pulse":
        return pulseFor(this.find(Number(a.itemId)).song.marks);
      case "karaoke_included":
        if (!this.host.installed("karaoke")) {
          throw commandError("karaoke_missing", "it is not installed");
        }
        return artOf(a.art as IncludedArt).then(bytesOf);
      case "karaoke_devices":
        return copy(this.devices);
      case "karaoke_check":
        return this.tryOut(a.request as SoundCheckRequest);
      case "karaoke_sing":
        return this.open(a.request as SingRequest);
      case "karaoke_order":
        return this.order(String(a.runId), a.order as SingOrder);
      default:
        return (this.venues.knows(cmd) ? this.venues : this.characters).handle(cmd, a);
    }
  }

  /** The entries that left the catalog take their songs with them. */
  forget(): void {
    const gone = (itemId: number) => !this.host.item(itemId);
    this.drop((r) => gone(r.itemId));
    if (this.songs.some((p) => gone(p.song.itemId))) this.remove((p) => gone(p.song.itemId));
  }

  private list(): KaraokeSong[] {
    return this.songs.map(({ song }) => {
      const item = this.host.item(song.itemId);
      return { ...song, missing: !item?.exists, albums: [...(item?.albums ?? [])] };
    });
  }

  /** The albums of the catalog are others. */
  albumsChanged(): void {
    this.host.emit(EVT_KARAOKE_SONGS, null);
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
    if (this.tooLong.has(itemId)) throw commandError("song_too_long", "it lasts 94 minutes");
    const site = item.url !== null;
    if (site) {
      await new Promise<void>((resolve) => this.host.clock.setTimeout(resolve, LOOK_MS));
    }
    const youtube = item.extractor === "youtube";
    return {
      site,
      written: youtube && item.kind === "audio" ? "es" : null,
      draft: youtube || this.host.installed("transcriber"),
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

  private prepare({ itemId, lyrics }: { itemId: number; lyrics: Asked }): KaraokePrep {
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
    const { kind } = this.asked.get(run.runId)!;
    if (stage === "melody" && !this.originals && (kind === "pasted" || kind === "draft")) {
      return this.end(run, "no_voice", "nobody sings in it");
    }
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
    const voiceless = !this.originals;
    const marks = voiceless ? "lines" : "words";
    const made = this.prepared(item, lyrics.kind, { marks, voiceless });
    if (lyrics.kind === "pasted") made.lines = timed(lyrics.text);
    const before = this.songs.find((p) => p.song.itemId === run.itemId);
    if (before) made.song.key = before.song.key;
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
    const best = copy(seed.best ?? []);
    const hasVoice = !seed.voiceless;
    const about = { itemId, title, thumbnail, ms: SONG_MS, source };
    return {
      song: { ...about, marks, reviewed, best, hasVoice, key: 0 },
      lines,
    } satisfies Prepared;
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
    this.watched.get(run.runId)?.(copy(run));
    if (!this.runs.includes(run)) this.watched.delete(run.runId);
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
    prepared.song.best = [];
    this.host.emit(EVT_KARAOKE_SONGS, null);
    return this.lyrics(prepared);
  }

  private async paste(itemId: number, text: string): Promise<KaraokeLyrics> {
    const prepared = this.find(itemId);
    checkText(text);
    await new Promise<void>((resolve) => this.host.clock.setTimeout(resolve, TIMING_MS));
    // There is nothing to find other words in.
    if (!prepared.song.hasVoice) throw commandError("no_voice", "nobody sings in it");
    prepared.lines = timed(text);
    Object.assign(prepared.song, { source: "pasted", reviewed: false, best: [] });
    this.host.emit(EVT_KARAOKE_SONGS, null);
    return this.lyrics(prepared);
  }

  // ───────────── singing ─────────────

  /** The song that is open hears of it, unless it is of a room. */
  private async setKey(itemId: number, key: unknown): Promise<null> {
    if (!Number.isInteger(key) || Math.abs(Number(key)) > KEY_MAX) {
      throw commandError("unknown", `a song goes from -6 to 6 semitones, not ${String(key)}`);
    }
    await new Promise<void>((resolve) => this.host.clock.setTimeout(resolve, SAVE_MS));
    if (this.noKey) throw commandError(this.noKey, "the catalog could not be written");
    this.find(itemId).song.key = Number(key);
    const here = this.isPlaying && !this.turn?.shared && this.sing!.itemId === itemId;
    if (!here || this.sounds === key) return null;
    this.sounds = Number(key);
    // Where it was. In pause there is nothing to say.
    if (this.sing!.phase === "playing") this.setSing({});
    return null;
  }

  private async open({ itemId, turn, after }: SingRequest): Promise<SingState> {
    if (this.refuses) throw commandError(this.refuses, "it could not be opened");
    const { hasVoice } = this.find(itemId).song;
    const { left } = this;
    if (after && left?.sing.runId === after && !left.turn?.shared) return this.goOn(itemId, left);
    return this.begin(itemId, hasVoice && turn ? { ...turn, ...FRESH } : null);
  }

  private goOn(itemId: number, { sing, turn }: Left): SingState {
    const score = sing.score && { ...sing.score, last: null };
    return this.begin(itemId, turn, { ms: sing.ms, score });
  }

  private begin(itemId: number, turn: Turn | null, from: Partial<SingState> = {}): SingState {
    this.clear();
    this.endCheck();
    this.left = null;
    this.turn = turn;
    this.sounds = turn?.shared ? 0 : this.find(itemId).song.key;
    // One that goes on has the turn that it began with.
    this.clean = !!turn?.clean;
    this.sing = { ...this.fresh(itemId), score: turn && NOTHING, ...from };
    const { runId } = this.sing;
    this.lastOrder = this.host.clock.now();
    this.host.clock.setTimeout(() => {
      if (this.sing?.runId === runId && this.sing.phase === "loading") {
        this.setSing({ phase: "paused", why: "asked" });
        this.tick();
      }
    }, OPEN_MS);
    return copy(this.sing);
  }

  private fresh(itemId: number): SingState {
    const none = { why: null, microphone: false, score: null, remote: false, error: null };
    const runId = `sing-${this.nextRun++}`;
    return { runId, itemId, phase: "loading", ms: 0, at: Date.now(), ...none };
  }

  /** Something else is going to be open. A room is told of what it had, and nobody else asks. */
  private clear(): void {
    this.stopTicking();
    if (!this.isPlaying || !this.turn?.shared) return;
    this.setSing({ phase: "ended", why: null, microphone: false });
    this.endShared("cut");
  }

  private endShared(how: SharedEnd): void {
    const { ends } = this;
    this.ends = null;
    ends?.(how);
  }

  private order(runId: string, order: SingOrder): boolean {
    if (this.check?.runId === runId) {
      this.lastOrder = this.host.clock.now();
      if (order.do === "stop") this.endCheck();
      return order.do === "stop" || order.do === "alive";
    }
    const sing = this.sing;
    // It was closed meanwhile: there is nobody to tell.
    if (!sing || sing.runId !== runId || !this.isPlaying) return false;
    if (sing.remote) return this.orderHeard(sing.runId, order);
    this.lastOrder = this.host.clock.now();
    const { turn } = this;
    // The others would hear it jump.
    if (turn?.shared && order.do === "seek") return false;
    switch (order.do) {
      case "play": {
        const microphone = !!turn && order.microphone;
        if (microphone && this.broken) {
          this.setSing({ phase: "paused", why: this.broken });
          break;
        }
        if (turn && !microphone) turn.counts = false;
        const score = turn?.counts ? sing.score : null;
        this.setSing({ phase: "playing", why: null, microphone, score });
        break;
      }
      case "pause":
        // The program has nothing to say of a second one.
        if (sing.phase !== "playing") break;
        this.setSing({ phase: "paused", why: "asked", microphone: false });
        break;
      case "seek":
        if (turn) turn.over = 0;
        this.setSing({ ms: order.ms, score: turn?.counts ? NOTHING : null });
        break;
      case "delay":
        if (turn) turn.delay = order.ms;
        break;
      case "stop":
        this.stopTicking();
        this.sing = null;
        this.endShared("left");
        break;
    }
    return true;
  }

  /** Nobody can tell whoever sings somewhere else to pause. */
  private orderHeard(runId: string, order: SingOrder): boolean {
    if (order.do !== "stop") return order.do === "volume" || order.do === "alive";
    this.clear();
    this.over = runId;
    return true;
  }

  /** The song goes with the clock, as the real one: a busy computer hears of it fewer times, and it
   * does not last longer. */
  private tick(since = this.host.clock.now()): void {
    this.ticking = this.host.clock.setTimeout(() => {
      if (!this.sing || !this.isPlaying) return;
      const now = this.host.clock.now();
      const quiet = (now - this.lastOrder) / this.host.speed;
      if (quiet >= CLOSE_MS) return this.leaves();
      if (this.sing.phase === "playing") {
        const from = this.sing.ms;
        const ms = Math.min(SONG_MS, from + Math.round(now - since));
        this.speak(ms, from);
        const score = this.count(ms);
        if (ms === SONG_MS) {
          this.setSing({ phase: "ended", ms, why: null, microphone: false, score });
          if (score?.record) this.host.emit(EVT_KARAOKE_SONGS, null);
          return this.endShared(score ?? NOTHING);
        }
        if (quiet > SILENCE_MS) {
          this.setSing({ phase: "paused", ms, why: "silence", microphone: false, score });
        } else this.setSing({ ms, score });
      }
      this.tick(now);
    }, POSITION_MS);
  }

  /** The program closes, and what it had waits. In a room it is still their turn, and nobody is told
   * anything else. */
  private leaves(): void {
    this.left = { sing: this.sing!, turn: this.turn };
    this.ends = null;
    this.setSing({ phase: "ended", why: "silence", microphone: false });
  }

  /** What the microphone hears until `ms`: who sings follows the notes, more or less. */
  private speak(ms: number, from = ms - POSITION_MS): void {
    const { runId, itemId, microphone, remote } = this.sing!;
    if (!microphone && !remote) return;
    const { lines } = this.find(itemId);
    const notes = notesFor(lines);
    for (let at = from + VOICE_MS; at <= ms; at += VOICE_MS) {
      const line = lines.findIndex((one) => one.start <= at && at < one.end);
      const pitch = notes.find((one) => one.start <= at && at < one.end)?.pitch;
      const voice: SingVoice = { runId, ms: at, note: null, level: 0, heard: false };
      if (line >= 0 && this.speaks) {
        const share = SHARES[this.verdictOf(line)];
        // Far from the note for as long as it takes to have that verdict.
        const right = (at - lines[line].start) / (lines[line].end - lines[line].start) < share;
        const sways = 0.35 * Math.sin(at / 90);
        voice.level = 0.62 + 0.08 * Math.sin(at / 210);
        voice.heard = true;
        voice.note = pitch == null ? null : pitch - 12 + sways + (right ? 0 : 3);
      }
      this.host.emit(EVT_KARAOKE_VOICE, voice);
    }
  }

  /** Whether there is a voice at all. */
  private get speaks(): boolean {
    return !!this.turn?.sings || this.person.heard === "voice";
  }

  private verdictOf(line: number): SingVerdict {
    const sings = this.turn?.sings ?? this.person.sings;
    return this.speaks ? sings[line % sings.length] : "missed";
  }

  /** The points until `ms`; at the end, whether they are a record. */
  private count(ms: number): SingScore | null {
    const { sing, turn } = this;
    if (!sing || !turn?.counts) return null;
    const { lines, song } = this.find(sing.itemId);
    const share = (line: number) => (this.speaks ? SHARES[this.verdictOf(line)] : 0);
    const { points, hits, best, over } = tally(lines, ms, share);
    // One at a time, as ymd tells them.
    turn.over = Math.min(turn.over + 1, over);
    const last = turn.over - 1;
    const mark = song.best.find((one) => one.difficulty === turn.difficulty);
    const record = !turn.shared && ms === SONG_MS && points > (mark?.points ?? 0);
    if (record) {
      const { difficulty, name } = turn;
      const others = song.best.filter((one) => one !== mark);
      song.best = [...others, { difficulty, name, points }].sort(
        (a, b) => LEVELS.indexOf(a.difficulty) - LEVELS.indexOf(b.difficulty),
      );
    }
    return {
      points,
      hits,
      last: last < 0 ? null : { line: last, verdict: this.verdictOf(last) },
      best,
      record,
    };
  }

  // ───────────── trying a microphone ─────────────

  private tryOut({ kind, clean }: SoundCheckRequest): SoundCheck {
    this.endCheck();
    this.clear();
    // The turn of a room keeps its place: a microphone is tried right before it.
    if (!this.left?.turn?.shared) this.left = null;
    if (this.isPlaying) this.setSing({ phase: "ended", why: null, microphone: false });
    this.sing = null;
    this.clean = clean && kind === "level";
    const runId = `check-${this.nextRun++}`;
    this.lastOrder = this.host.clock.now();
    const first: SoundCheck = {
      runId,
      kind,
      phase: "opening",
      level: 0,
      heard: false,
      progress: 0,
      delay: null,
      error: null,
    };
    this.check = first;
    this.checking = this.host.clock.setTimeout(() => this.listen(0), LISTEN_MS);
    return copy(first);
  }

  private listen(n: number): void {
    const { check } = this;
    if (!check) return;
    if (this.broken) {
      const code = this.broken === "permission" ? "microphone_blocked" : "microphone_failed";
      return this.endCheck({ phase: "error", error: { code, detail: "it does not open" } });
    }
    const quiet = (this.host.clock.now() - this.lastOrder) / this.host.speed;
    if (quiet > SILENCE_MS) return this.endCheck({ phase: "ended" });
    if (check.kind === "delay" && n === TONES) {
      if (this.late !== null) {
        return this.endCheck({ phase: "ended", progress: 1, delay: this.late });
      }
      const error = { code: "delay_unheard" as const, detail: "it did not hear the tones" };
      return this.endCheck({ phase: "error", error });
    }
    const speaks = this.person.heard === "voice" && n % 40 > 8;
    const level = check.kind === "level" && speaks ? 0.5 + 0.18 * Math.sin(n / 3) : 0;
    const heard = check.heard || level > 0;
    this.tellCheck({ phase: "running", level, heard, progress: n / TONES });
    const wait = check.kind === "level" ? POSITION_MS : TONE_MS;
    this.checking = this.host.clock.setTimeout(() => this.listen(n + 1), wait);
  }

  private tellCheck(change: Partial<SoundCheck>): void {
    this.check = { ...this.check!, ...change };
    if (this.check.kind === "level") this.check.progress = 0;
    this.host.emit(EVT_KARAOKE_CHECK, copy(this.check));
  }

  private endCheck(how: Partial<SoundCheck> = { phase: "ended" }): void {
    if (!this.check) return;
    if (this.checking !== null) this.host.clock.clearTimeout(this.checking);
    this.checking = null;
    this.tellCheck({ level: 0, ...how });
    this.check = null;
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

const LEVELS = ["easy", "normal", "hard"];
const NOTHING: SingScore = { points: 0, hits: 0, last: null, best: null, record: false };
/** What a turn has when it begins. */
const FRESH = { counts: true, over: 0, sings: null, shared: false };

/** What somebody has at `ms` who sings that much of each line. */
function tally(lines: LyricLine[], ms: number, shareOf: (line: number) => number) {
  const shares = lines.map((line, i) => {
    const went = Math.min(1, Math.max(0, (ms - line.start) / (line.end - line.start)));
    return went * shareOf(i);
  });
  const sung = shares.reduce((sum, share) => sum + share, 0) / lines.length;
  const whole = shares.filter((share) => share >= 0.7).length / lines.length;
  const best = shares.indexOf(Math.max(...shares));
  return {
    points: Math.round(9000 * sung + 1000 * whole),
    hits: Math.round(100 * sung),
    best: shares[best] >= 0.7 ? best : null,
    /** lines that are over */
    over: lines.filter((line) => line.end + 200 < ms).length,
  };
}

/** What somebody has at `ms` who sings each line like that, over and over. */
export const scoreOf = (lines: LyricLine[], sings: SingVerdict[], ms: number) =>
  tally(lines, ms, (line) => SHARES[sings[line % sings.length]]);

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
