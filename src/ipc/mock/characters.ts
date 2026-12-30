// The characters of the fake backend: those that were downloaded, the gallery, and the folder that
// somebody is painting. They are the two of ymd with other colours and names that do not exist.
import amate from "../../assets/stage/amate.json";
import amatePicture from "../../assets/stage/amate.webp";
import kiri from "../../assets/stage/kiri.json";
import kiriPicture from "../../assets/stage/kiri.webp";
import {
  TRIED,
  type CharacterData,
  type CharacterFault,
  type CharacterPiece,
  type CharacterTrial,
  type CommandError,
  type ErrorCode,
  type GalleryCharacter,
  type KaraokeCharacter,
} from "../types";
import type { MockClock } from "./clock";

/** What each thing takes. */
const LOOK_MS = 700;
const GET_MS = 600;
const TRY_MS = 500;
const FOLDER = "C:\\Users\\ana\\Documents\\mi-personaje";
/** The list has each drawing with half of its width and of its height. */
const SMALL = 1 / 2;

/** Where the colours of a sheet go: these hues, in degrees, turn so many more. */
interface Paint {
  from: number;
  to: number;
  by: number;
}
interface Model {
  data: CharacterData;
  picture: string;
  /** the row where what is painted begins */
  from: number;
}
const KIRI: Model = { data: kiri, picture: kiriPicture, from: 0 };
/** The cheeks are as red as the clothes, so the head stays as it is. */
const AMATE: Model = { data: amate, picture: amatePicture, from: amate.pieces.head.h };

interface Seed {
  id: string;
  name: string;
  author: string;
  of: Model;
  paint: Paint[];
  iris: string;
  bytes: number;
  /** how much bigger its head is than that of the model */
  head?: number;
  /** the version on this computer, if it is here */
  here?: number;
  /** the one of the gallery; null if it was withdrawn */
  there: number | null;
}

export const CHARACTER_SEED: Seed[] = [
  {
    ...{ id: "luna-3", name: "Luna", author: "Ana", of: KIRI, iris: "#1f8a8c", bytes: 318_204 },
    paint: [
      { from: 225, to: 300, by: -75 },
      { from: 300, to: 360, by: 75 },
    ],
    ...{ here: 1, there: 1 },
  },
  {
    ...{ id: "bruno-7", name: "Bruno", author: "Taller Kirie", of: AMATE, iris: "#7a4b12" },
    ...{ bytes: 296_431, here: 1, there: 2 },
    paint: [
      { from: 34, to: 60, by: 110 },
      { from: 0, to: 14, by: 215 },
    ],
  },
  {
    ...{ id: "sol-12", name: "Sol", author: "Eva", of: KIRI, iris: "#a8431f", bytes: 341_877 },
    paint: [{ from: 225, to: 300, by: 125 }],
    there: 1,
  },
  {
    ...{ id: "nube-15", name: "Nube", author: "Luis", of: AMATE, iris: "#2f5fb3", bytes: 287_950 },
    paint: [
      { from: 34, to: 60, by: 170 },
      { from: 0, to: 14, by: 260 },
    ],
    head: 1.35,
    there: 1,
  },
  {
    ...{ id: "brasa-2", name: "Brasa", author: "Sam", of: KIRI, iris: "#5d6b1c", bytes: 305_112 },
    paint: [{ from: 225, to: 360, by: -165 }],
    ...{ here: 1, there: null },
  },
];

function character(seed: Seed, version: number): KaraokeCharacter {
  const { data } = seed.of;
  const { head } = data.pieces;
  const by = seed.head ?? 1;
  return {
    id: seed.id,
    version,
    author: seed.author,
    license: "CC-BY-4.0",
    withdrawn: seed.there === null,
    data: {
      ...data,
      name: seed.name,
      pieces: { ...data.pieces, head: { ...head, scale: head.scale * by } },
      face: { ...data.face, scale: data.face.scale * by, iris: seed.iris },
    },
  };
}

const commandError = (code: ErrorCode, detail: string): CommandError => ({ code, detail });
const copy = <T>(v: T): T => structuredClone(v);

export class MockCharacters {
  private seeds = CHARACTER_SEED;
  private here: KaraokeCharacter[];
  private noGallery: ErrorCode | null = null;
  private noGet: ErrorCode | null = null;
  private noChoice = false;
  private wrong: { fault: CharacterFault; piece: CharacterPiece | null } | null = null;
  private trial: CharacterTrial | null = null;
  private readonly damaged = new Set<string>();
  /** what each folder that was tried is painted like */
  private tries = 0;

  constructor(
    private readonly host: { clock: MockClock; installed: () => boolean },
    downloaded: boolean,
  ) {
    this.here = downloaded
      ? this.seeds.flatMap((seed) => (seed.here ? [character(seed, seed.here)] : []))
      : [];
  }

  // ───────────── what a test can do ─────────────

  /** Only some of them are in the gallery, or none; and they can be called something else. */
  setGallery(seeds: Seed[]): void {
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
  setFault(fault: CharacterFault | null, piece: CharacterPiece | null = null): void {
    this.wrong = fault && { fault, piece };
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

  handle(cmd: string, a: Record<string, unknown>): unknown {
    // The lists of what is on the disk need no program.
    if (cmd !== "karaoke_characters" && !this.host.installed()) {
      throw commandError("karaoke_missing", "it is not installed");
    }
    const id = String(a.id);
    switch (cmd) {
      case "karaoke_characters":
        return copy(this.all());
      case "karaoke_character_sheet":
        return this.sheet(id);
      case "karaoke_gallery":
        return this.gallery();
      case "karaoke_character_get":
        return this.get(id);
      case "karaoke_character_remove":
        this.here = this.here.filter((one) => one.id !== id);
        return null;
      case "karaoke_character_template":
        return this.noChoice ? null : FOLDER;
      case "karaoke_character_try":
        return this.tryOut(a.again === true);
      case "karaoke_character_send":
        if (!this.trial?.character || this.wrong) {
          throw commandError("character_failed", "there is no character to send");
        }
        return null;
      case "karaoke_character_report":
        this.known(id);
        return null;
      default:
        throw commandError("unknown", `mock backend: unhandled command "${cmd}"`);
    }
  }

  private all(): KaraokeCharacter[] {
    const tried = this.trial?.character;
    return tried ? [...this.here, tried] : this.here;
  }

  private known(id: string): Seed {
    const seed = [...this.seeds, ...CHARACTER_SEED].find((one) => one.id === id);
    if (!seed) throw commandError("character_failed", "nobody has that id");
    return seed;
  }

  private wait = (ms: number) =>
    new Promise<void>((resolve) => this.host.clock.setTimeout(resolve, ms));

  private async sheet(id: string): Promise<ArrayBuffer> {
    if (this.damaged.has(id)) throw commandError("character_failed", "the sheet has changed");
    const { of, paint } = id === TRIED ? this.painted() : this.known(id);
    return bytesOf(await painted(of, paint, 1));
  }

  private async gallery(): Promise<GalleryCharacter[]> {
    await this.wait(LOOK_MS);
    if (this.noGallery) throw commandError(this.noGallery, "raw.githubusercontent.com: no answer");
    // Whoever has one that left the gallery knows it from now on.
    const left = this.seeds.flatMap(({ id, there }) => (there === null ? [id] : []));
    this.here = this.here.map((one) => ({ ...one, withdrawn: left.includes(one.id) }));
    const offered = this.seeds.flatMap((seed) =>
      seed.there === null ? [] : [{ seed, version: seed.there }],
    );
    return Promise.all(
      offered.map(async ({ seed, version }) => {
        const here = this.here.find((one) => one.id === seed.id);
        const state = !here ? "new" : here.version < version ? "newer" : "here";
        const small = await painted(seed.of, seed.paint, SMALL);
        return { character: character(seed, version), small, bytes: seed.bytes, state } as const;
      }),
    );
  }

  private async get(id: string): Promise<KaraokeCharacter> {
    const seed = this.known(id);
    await this.wait(GET_MS);
    if (this.noGet) throw commandError(this.noGet, "it was cut");
    if (seed.there === null) throw commandError("character_failed", "it is not in the gallery");
    const got = character(seed, seed.there);
    this.damaged.delete(id);
    const there = this.here.some((one) => one.id === id);
    this.here = there ? this.here.map((one) => (one.id === id ? got : one)) : [...this.here, got];
    return copy(got);
  }

  private async tryOut(again: boolean): Promise<CharacterTrial | null> {
    if (again && !this.trial) throw commandError("character_failed", "there is no folder yet");
    if (!again && this.noChoice) return null;
    await this.wait(TRY_MS);
    this.damaged.delete(TRIED);
    if (this.wrong) this.trial = { folder: FOLDER, character: null, ...this.wrong };
    else {
      this.tries++;
      const mine = { ...character(this.painted(), 1), id: TRIED };
      this.trial = { folder: FOLDER, character: mine, fault: null, piece: null };
    }
    return copy(this.trial);
  }

  /** The one of the folder: its colours are others each time that it is read. */
  private painted(): Seed {
    const paint = [{ from: 225, to: 360, by: 40 + 70 * this.tries }];
    const mine = { id: TRIED, name: "Mi personaje", author: "Ana", iris: "#6b3fb0" };
    return { ...mine, of: KIRI, paint, bytes: 0, there: 1 };
  }
}

/** A dot that can't be seen, where there is nothing to paint with. */
const DOT =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

const bytesOf = (dataUrl: string): ArrayBuffer =>
  Uint8Array.from(atob(dataUrl.split(",")[1]), (letter) => letter.charCodeAt(0)).buffer;

/** A sheet with other colours, as an address with all of it inside. */
async function painted(of: Model, paint: Paint[], size: number): Promise<string> {
  const canvas = document.createElement("canvas");
  const x = canvas.getContext("2d", { willReadFrequently: true });
  if (!x) return DOT;
  const image = new Image();
  image.src = of.picture;
  await image.decode();
  canvas.width = Math.round(image.naturalWidth * size);
  canvas.height = Math.round(image.naturalHeight * size);
  x.imageSmoothingQuality = "high";
  x.drawImage(image, 0, 0, image.naturalWidth * size, image.naturalHeight * size);
  const all = x.getImageData(0, 0, canvas.width, canvas.height);
  const first = Math.round(of.from * size) * canvas.width * 4;
  for (let i = first; i < all.data.length; i += 4) repaint(all.data, i, paint);
  x.putImageData(all, 0, 0);
  return canvas.toDataURL("image/png");
}

/** Turns the hue of a pixel, if it is one of those that change. Greys and skins stay. */
function repaint(data: Uint8ClampedArray, i: number, paint: Paint[]): void {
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
