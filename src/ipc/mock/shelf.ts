// What the characters and the stages of the fake backend have in common: those that were downloaded,
// the gallery, and the folder that somebody is painting.
import { TRIED, type CommandError, type ErrorCode, type GalleryState } from "../types";
import type { MockClock } from "./clock";

/** What each thing takes. */
const LOOK_MS = 700;
const GET_MS = 600;
const TRY_MS = 500;

/** Where the colours of a sheet go: these hues, in degrees, turn so many more. */
export interface Paint {
  from: number;
  to: number;
  by: number;
}

export interface MockSeed {
  id: string;
  name: string;
  author: string;
  bytes: number;
  /** the version on this computer, if it is here */
  here?: number;
  /** the one of the gallery; null if it was withdrawn */
  there: number | null;
}

interface Drawn {
  id: string;
  version: number;
  withdrawn: boolean;
}

export interface ShelfHost {
  clock: MockClock;
  installed: () => boolean;
}

export const commandError = (code: ErrorCode, detail: string): CommandError => ({ code, detail });
const copy = <T>(v: T): T => structuredClone(v);

export abstract class MockShelf<T extends Drawn, S extends MockSeed> {
  /** how one is called in the commands, and the command that lists the ones that there are */
  protected abstract readonly words: { one: "character" | "venue"; all: string };
  protected abstract readonly galleryCmd: string;
  protected abstract readonly folder: string;
  /** one of them, in some version */
  protected abstract made(seed: S, version: number): T;
  protected abstract sheet(seed: S): Promise<ArrayBuffer>;
  /** what else the gallery says of one */
  protected abstract offer(seed: S): Promise<object>;
  /** the folder was read */
  protected abstract tried(): void;
  /** the one of the folder */
  protected abstract mine(): S;

  private here: T[] | null = null;
  private noGallery: ErrorCode | null = null;
  private noGet: ErrorCode | null = null;
  private noChoice = false;
  private wrong: { fault: string; piece: string | null } | null = null;
  private trial: { one: T | null; fault: string | null; piece: string | null } | null = null;
  private readonly damaged = new Set<string>();

  constructor(
    private readonly host: ShelfHost,
    private seeds: S[],
    private readonly downloaded: boolean,
  ) {
    this.first = seeds;
  }
  /** all of them, whatever the gallery has now */
  private readonly first: S[];

  // ───────────── what a test can do ─────────────

  /** Only some of them are in the gallery, or none; and they can be called something else. */
  setGallery(seeds: S[]): void {
    this.seeds = seeds;
  }

  /** What asking for the gallery fails with from now on; null = it works. */
  setGalleryFails(code: ErrorCode | null): void {
    this.noGallery = code;
  }

  /** What downloading one fails with from now on; null = it works. */
  setGetFails(code: ErrorCode | null): void {
    this.noGet = code;
  }

  /** What is wrong with the folder from the next time that it is read; null = nothing. */
  setFault(fault: string | null, piece: string | null = null): void {
    this.wrong = fault ? { fault, piece } : null;
  }

  /** Whoever is asked for a folder chooses none. */
  setFolderCancels(cancel: boolean): void {
    this.noChoice = cancel;
  }

  /** Its drawing changed on the disk, so it is not given. */
  damage(id: string): void {
    this.damaged.add(id);
  }

  // ───────────── commands ─────────────

  /** Whether it is one of its commands. */
  knows = (cmd: string): boolean =>
    cmd === this.words.all ||
    cmd === this.galleryCmd ||
    cmd.startsWith(`karaoke_${this.words.one}_`);

  handle(cmd: string, a: Record<string, unknown>): unknown {
    if (cmd === this.words.all) return copy(this.all());
    // The list of what is on the disk needs no program.
    if (!this.host.installed()) throw commandError("karaoke_missing", "it is not installed");
    if (cmd === this.galleryCmd) return this.gallery();
    const id = String(a.id);
    switch (cmd.slice(`karaoke_${this.words.one}_`.length)) {
      case "sheet":
        return this.given(id);
      case "get":
        return this.get(id);
      case "remove":
        this.here = this.owned().filter((one) => one.id !== id);
        return null;
      case "template":
        return this.noChoice ? null : this.folder;
      case "try":
        return this.tryOut(a.again === true);
      case "send":
        if (!this.trial?.one || this.wrong) throw this.failed("there is nothing to send");
        return null;
      case "report":
        this.known(id);
        return null;
      default:
        throw commandError("unknown", `mock backend: unhandled command "${cmd}"`);
    }
  }

  protected failed = (detail: string): CommandError =>
    commandError(`${this.words.one}_failed`, detail);

  protected known(id: string): S {
    const seed = [...this.seeds, ...this.first].find((one) => one.id === id);
    if (!seed) throw this.failed("nobody has that id");
    return seed;
  }

  private owned(): T[] {
    this.here ??= this.downloaded
      ? this.seeds.flatMap((seed) => (seed.here ? [this.made(seed, seed.here)] : []))
      : [];
    return this.here;
  }

  private all(): T[] {
    const tried = this.trial?.one;
    return tried ? [...this.owned(), tried] : this.owned();
  }

  private wait = (ms: number) =>
    new Promise<void>((resolve) => this.host.clock.setTimeout(resolve, ms));

  private async given(id: string): Promise<ArrayBuffer> {
    if (this.damaged.has(id)) throw this.failed("the sheet has changed");
    return this.sheet(id === TRIED ? this.mine() : this.known(id));
  }

  private async gallery(): Promise<object[]> {
    await this.wait(LOOK_MS);
    if (this.noGallery) throw commandError(this.noGallery, "raw.githubusercontent.com: no answer");
    // Whoever has one that left the gallery knows it from now on.
    const left = this.seeds.flatMap(({ id, there }) => (there === null ? [id] : []));
    this.here = this.owned().map((one) => ({ ...one, withdrawn: left.includes(one.id) }));
    const offered = this.seeds.flatMap((seed) =>
      seed.there === null ? [] : [{ seed, version: seed.there }],
    );
    return Promise.all(
      offered.map(async ({ seed, version }) => {
        const here = this.owned().find((one) => one.id === seed.id);
        const state: GalleryState = !here ? "new" : here.version < version ? "newer" : "here";
        const more = await this.offer(seed);
        return { [this.words.one]: this.made(seed, version), ...more, bytes: seed.bytes, state };
      }),
    );
  }

  private async get(id: string): Promise<T> {
    const seed = this.known(id);
    await this.wait(GET_MS);
    if (this.noGet) throw commandError(this.noGet, "it was cut");
    if (seed.there === null) throw this.failed("it is not in the gallery");
    const got = this.made(seed, seed.there);
    this.damaged.delete(id);
    const here = this.owned();
    this.here = here.some((one) => one.id === id)
      ? here.map((one) => (one.id === id ? got : one))
      : [...here, got];
    return copy(got);
  }

  private async tryOut(again: boolean): Promise<object | null> {
    if (again && !this.trial) throw this.failed("there is no folder yet");
    if (!again && this.noChoice) return null;
    await this.wait(TRY_MS);
    this.damaged.delete(TRIED);
    if (this.wrong) this.trial = { one: null, ...this.wrong };
    else {
      this.tried();
      this.trial = { one: { ...this.made(this.mine(), 1), id: TRIED }, fault: null, piece: null };
    }
    const { one, fault, piece } = copy(this.trial);
    return { folder: this.folder, [this.words.one]: one, fault, piece };
  }
}

/** A dot that can't be seen, where there is nothing to paint with. */
export const DOT =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

export const bytesOf = (dataUrl: string): ArrayBuffer =>
  Uint8Array.from(atob(dataUrl.split(",")[1]), (letter) => letter.charCodeAt(0)).buffer;

/** Turns the hue of a pixel, if it is one of those that change. Greys and skins stay. */
export function turnHue(data: Uint8ClampedArray, i: number, paint: Paint[]): void {
  const [r, g, b] = [data[i], data[i + 1], data[i + 2]];
  const [max, min] = [Math.max(r, g, b), Math.min(r, g, b)];
  const chroma = max - min;
  if (chroma < 14) return;
  const sixth =
    max === r
      ? ((g - b) / chroma + 6) % 6
      : max === g
        ? (b - r) / chroma + 2
        : (r - g) / chroma + 4;
  const hue = 60 * sixth;
  const by = paint.find(({ from, to }) => hue >= from && hue < to)?.by;
  // The skins are warm and pale; the clothes with their hue are not.
  if (by === undefined || (hue < 60 && chroma / max < 0.62)) return;
  const at = (((hue + by) % 360) + 360) % 360;
  const channel = (n: number) => {
    const k = (n + at / 60) % 6;
    return max - chroma * Math.max(0, Math.min(k, 4 - k, 1));
  };
  [data[i], data[i + 1], data[i + 2]] = [channel(5), channel(3), channel(1)];
}
