// The characters of the fake backend: those that were downloaded, the gallery, and the folder that
// somebody is painting. They are the two of ymd with other colours and names that do not exist.
import amate from "../../assets/stage/amate.json";
import amatePicture from "../../assets/stage/amate.webp";
import kiri from "../../assets/stage/kiri.json";
import kiriPicture from "../../assets/stage/kiri.webp";
import { TRIED, type CharacterData, type KaraokeCharacter } from "../types";
import {
  MockShelf,
  bytesOf,
  turnHue,
  DOT,
  type MockSeed,
  type Paint,
  type ShelfHost,
} from "./shelf";

/** The list has each drawing with half of its width and of its height. */
const SMALL = 1 / 2;

interface Model {
  data: CharacterData;
  picture: string;
  /** the row where what is painted begins */
  from: number;
}
const KIRI: Model = { data: kiri, picture: kiriPicture, from: 0 };
/** The cheeks are as red as the clothes, so the head stays as it is. */
const AMATE: Model = { data: amate, picture: amatePicture, from: amate.pieces.head.h };

interface Seed extends MockSeed {
  of: Model;
  paint: Paint[];
  iris: string;
  /** how much bigger its head is than that of the model */
  head?: number;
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

export class MockCharacters extends MockShelf<KaraokeCharacter, Seed> {
  protected readonly words = { one: "character", all: "karaoke_characters" } as const;
  protected readonly galleryCmd = "karaoke_gallery";
  protected readonly folder = "C:\\Users\\ana\\Documents\\mi-personaje";
  /** what each folder that was tried is painted like */
  private tries = 0;

  constructor(host: ShelfHost, downloaded: boolean) {
    super(host, CHARACTER_SEED, downloaded);
  }

  protected made = character;

  protected async sheet({ of, paint }: Seed): Promise<ArrayBuffer> {
    return bytesOf(await painted(of, paint, 1));
  }

  protected async offer({ of, paint }: Seed): Promise<object> {
    return { small: await painted(of, paint, SMALL) };
  }

  protected tried(): void {
    this.tries++;
  }

  /** The one of the folder: its colours are others each time that it is read. */
  protected mine(): Seed {
    const paint = [{ from: 225, to: 360, by: 40 + 70 * this.tries }];
    const mine = { id: TRIED, name: "Mi personaje", author: "Ana", iris: "#6b3fb0" };
    return { ...mine, of: KIRI, paint, bytes: 0, there: 1 };
  }
}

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
  for (let i = first; i < all.data.length; i += 4) turnHue(all.data, i, paint);
  x.putImageData(all, 0, 0);
  return canvas.toDataURL("image/png");
}
