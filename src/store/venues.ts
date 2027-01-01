// The stages of karaoke: the three that come with ymd, those that were downloaded, and the one of a
// folder that is being tried. How they are kept is in `shelf.ts`. A stage is only a drawing with its
// pieces: it has no code, moves like all of them and changes no points. In the code they are venues:
// `stage` is where they act, whichever it is.
import patio from "../assets/stage/patio.json";
import patioDrape from "../assets/stage/patio-drape.webp";
import patioProps from "../assets/stage/patio-props.webp";
import patioSky from "../assets/stage/patio-sky.webp";
import theater from "../assets/stage/props.json";
import theaterDrape from "../assets/stage/drape.webp";
import theaterProps from "../assets/stage/props.webp";
import theaterSky from "../assets/stage/sky.webp";
import terrace from "../assets/stage/terrace.json";
import terraceDrape from "../assets/stage/terrace-drape.webp";
import terraceProps from "../assets/stage/terrace-props.webp";
import terraceSky from "../assets/stage/terrace-sky.webp";

import { api } from "../ipc/commands";
import type { KaraokeVenue, VenueBox, VenueData, VenuePiece } from "../ipc/types";
import { makeShelf, type Offered, type Tried } from "./shelf";

/** A piece: a picture, and the part of it that is the piece. */
export interface Cut extends VenueBox {
  image: HTMLImageElement | HTMLCanvasElement;
}
/** Everything that a stage is made of. */
export type Art = Record<VenuePiece, Cut>;

/** A stage that can be used, wherever it comes from. */
export interface Venue {
  id: string;
  version: number;
  /** null for those of ymd, that are called in the language of each one */
  name: string | null;
  /** its pieces, ready to be drawn: they are read the first time */
  art: () => Promise<Art>;
}

async function picture(src: string): Promise<HTMLImageElement> {
  const image = new Image();
  image.src = src;
  await image.decode();
  return image;
}

const whole = (image: HTMLImageElement): Cut => ({
  ...{ image, x: 0, y: 0, w: image.naturalWidth, h: image.naturalHeight },
});

function included(
  id: string,
  boxes: Record<Exclude<VenuePiece, "sky" | "curtain">, VenueBox>,
  files: [props: string, sky: string, drape: string],
): Venue {
  const read = async (): Promise<Art> => {
    const [props, sky, drape] = await Promise.all(files.map(picture));
    const cut = (box: VenueBox): Cut => ({ ...box, image: props });
    return {
      sky: whole(sky),
      curtain: whole(drape),
      side: cut(boxes.side),
      valance: cut(boxes.valance),
      floor: cut(boxes.floor),
      bloom: cut(boxes.bloom),
      branch: cut(boxes.branch),
      lampA: cut(boxes.lampA),
      lampB: cut(boxes.lampB),
      petalA: cut(boxes.petalA),
      petalB: cut(boxes.petalB),
    };
  };
  let known: Promise<Art> | null = null;
  const art = () => {
    // One that could not be read is read again the next time.
    known ??= read().catch((e: unknown) => {
      known = null;
      throw e;
    });
    return known;
  };
  return { id, version: 0, name: null, art };
}

/** The one of always, and where they sing if what was chosen is not there. */
export const THEATER = included("theater", theater, [theaterProps, theaterSky, theaterDrape]);

/** They come with ymd: they are always there, and need no internet. */
export const VENUES: Venue[] = [
  THEATER,
  included("patio", patio, [patioProps, patioSky, patioDrape]),
  included("terrace", terrace, [terraceProps, terraceSky, terraceDrape]),
];

/** A piece that fills its cell. Alone, and with nothing behind it that could be seen, it is drawn much
 * faster while the lights change. */
function solid({ image, x, y, w, h }: Cut): Cut {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [w, h];
  canvas.getContext("2d", { alpha: false })?.drawImage(image, x, y, w, h, 0, 0, w, h);
  return { image: canvas, x: 0, y: 0, w, h };
}

/** The pieces of a sheet that somebody drew, or of the small one of the gallery. */
async function artOf({ pieces }: VenueData, sheet: ArrayBuffer, size = 1): Promise<Art> {
  const address = URL.createObjectURL(new Blob([sheet], { type: "image/png" }));
  try {
    const image = await picture(address);
    const cut = ({ x, y, w, h }: VenueBox): Cut => ({
      ...{ image, x: x * size, y: y * size, w: w * size, h: h * size },
    });
    return {
      sky: solid(cut(pieces.sky)),
      curtain: solid(cut(pieces.curtain)),
      side: cut(pieces.side),
      valance: cut(pieces.valance),
      floor: cut(pieces.floor),
      bloom: cut(pieces.bloom),
      branch: cut(pieces.branch),
      lampA: cut(pieces.lampA),
      lampB: cut(pieces.lampB),
      petalA: cut(pieces.petalA),
      petalB: cut(pieces.petalB),
    };
  } finally {
    URL.revokeObjectURL(address);
  }
}

const shelf = makeShelf<KaraokeVenue, Offered<KaraokeVenue>, Tried<KaraokeVenue>, Art, Venue>({
  included: VENUES,
  ask: {
    mine: api.karaokeVenues,
    gallery: async () =>
      (await api.karaokeVenueGallery()).map(({ venue: one, ...rest }) => ({ one, ...rest })),
    get: api.karaokeVenueGet,
    remove: api.karaokeVenueRemove,
    tryOut: async (again) => {
      const trial = await api.karaokeVenueTry(again);
      if (!trial) return null;
      const { venue: one, ...rest } = trial;
      return { one, ...rest };
    },
  },
  read: async ({ id, data }) => artOf(data, await api.karaokeVenueSheet(id)),
  free: () => {},
  make: ({ id, version, data: { name } }, art) => ({ id, version, name, art }),
});

export const useVenues = shelf.store;

/** So many are asked for at once: the rest wait for their turn. */
const AT_ONCE = 4;
/** The small ones that were seen since the window was opened. */
let small = new Map<string, Promise<Art>>();
let asking = 0;
const waiting: (() => void)[] = [];

/** How one of the gallery looks, before it is downloaded. Who shows it asks for it when it is in
 * sight: there can be hundreds. */
export function smallOf({ id, version, data }: KaraokeVenue): Promise<Art> {
  const key = `${id} ${version}`;
  const known = small.get(key);
  if (known) return known;
  const mine = small;
  const ask = async () => {
    if (asking >= AT_ONCE) await new Promise<void>((go) => waiting.push(go));
    else asking++;
    try {
      // Nobody looks any more.
      if (mine !== small) throw new Error("the window was closed");
      return await artOf(data, await api.karaokeVenueSmall(id), 1 / 2);
    } finally {
      const next = waiting.shift();
      if (next) next();
      else asking--;
    }
  };
  const art = ask();
  small.set(key, art);
  // One that could not be read is asked for again the next time that it is in sight.
  art.catch(() => void (mine.get(key) === art && mine.delete(key)));
  return art;
}

/** The window is closed: of all that was seen in it, only the stage that was chosen stays in memory. */
export function forgetSeen(chosen: string | null): void {
  small = new Map();
  shelf.keepOnly(chosen);
}

export function resetVenuesStore(): void {
  small = new Map();
  shelf.reset();
}
