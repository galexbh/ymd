// The stages of karaoke. A stage is only a drawing with its pieces: it has no code, moves like all of
// them and changes no points. In the code they are venues: `stage` is where they act, whichever it is.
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

/** What a stage is made of. Of `side`, `bloom`, `branch` and `curtain` only the left one is drawn: the
 * other one is the same in a mirror. `valance` and `floor` repeat from side to side. */
export type VenuePiece =
  | "sky"
  | "curtain"
  | "side"
  | "valance"
  | "floor"
  | "bloom"
  | "branch"
  | "lampA"
  | "lampB"
  | "petalA"
  | "petalB";

interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}
/** A piece: a picture, and the part of it that is the piece. */
export interface Cut extends Box {
  image: HTMLImageElement;
}
/** Everything that a stage is made of. */
export type Art = Record<VenuePiece, Cut>;

/** A stage that can be used. */
export interface Venue {
  id: string;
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
  boxes: Record<Exclude<VenuePiece, "sky" | "curtain">, Box>,
  files: [props: string, sky: string, drape: string],
): Venue {
  const read = async (): Promise<Art> => {
    const [props, sky, drape] = await Promise.all(files.map(picture));
    const cut = (box: Box): Cut => ({ ...box, image: props });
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
  return { id, art };
}

/** The one of always, and where they sing if what was chosen is not there. */
export const THEATER = included("theater", theater, [theaterProps, theaterSky, theaterDrape]);

/** They come with ymd: they are always there, and need no internet. */
export const VENUES: Venue[] = [
  THEATER,
  included("patio", patio, [patioProps, patioSky, patioDrape]),
  included("terrace", terrace, [terraceProps, terraceSky, terraceDrape]),
];
