// The stages of the fake backend: those that were downloaded, the gallery, and the folder that somebody
// is painting. They are two of ymd with other colours and names that do not exist.
import patio from "../../assets/stage/patio.json";
import patioDrape from "../../assets/stage/patio-drape.webp";
import patioProps from "../../assets/stage/patio-props.webp";
import patioSky from "../../assets/stage/patio-sky.webp";
import terrace from "../../assets/stage/terrace.json";
import terraceDrape from "../../assets/stage/terrace-drape.webp";
import terraceProps from "../../assets/stage/terrace-props.webp";
import terraceSky from "../../assets/stage/terrace-sky.webp";
import { TRIED, type KaraokeVenue, type VenueBox, type VenueData } from "../types";
import { DOT, MockShelf, bytesOf, turnHue, type MockSeed, type ShelfHost } from "./shelf";

/** What `ymd-karaoke` leaves each one at. */
const SKY = { w: 1060, h: 596 };
const CURTAIN = { w: 432, h: 540 };

type Props = Omit<VenueData["pieces"], "sky" | "curtain">;
interface Model {
  props: Props;
  files: [props: string, sky: string, drape: string];
}
const PATIO: Model = { props: patio, files: [patioProps, patioSky, patioDrape] };
const TERRACE: Model = { props: terrace, files: [terraceProps, terraceSky, terraceDrape] };

interface Seed extends MockSeed {
  of: Model;
  /** how many degrees all of its colours turn */
  turn: number;
}

export const VENUE_SEED: Seed[] = [
  {
    ...{ id: "muelle-31", name: "Muelle", author: "Ana", of: TERRACE, turn: 170, bytes: 255_943 },
    ...{ here: 1, there: 1 },
  },
  {
    ...{ id: "invernadero-32", name: "Invernadero", author: "Taller Kirie", of: PATIO, turn: 300 },
    ...{ bytes: 252_155, here: 1, there: 2 },
  },
  {
    ...{ id: "faro-35", name: "Faro", author: "Eva", of: TERRACE, turn: 230, bytes: 248_310 },
    there: 1,
  },
  {
    ...{ id: "cometa-38", name: "Cometa", author: "Luis", of: PATIO, turn: 90, bytes: 261_004 },
    there: 1,
  },
  {
    ...{ id: "duna-30", name: "Duna", author: "Sam", of: TERRACE, turn: 320, bytes: 243_777 },
    ...{ here: 1, there: null },
  },
];

/** The whole sheet: the sky, the curtain under it, and the rest on their right. Every number is even. */
function piecesOf({ props }: Model): VenueData["pieces"] {
  const even = (n: number) => 2 * Math.round(n / 2);
  const moved = ({ x, y, w, h }: VenueBox): VenueBox => ({
    ...{ x: SKY.w + 2 + 2 * x, y: 2 * y, w: even(2 * w), h: even(2 * h) },
  });
  const boxes = Object.entries(props).map(([name, box]) => [name, moved(box)]);
  return {
    sky: { x: 0, y: 0, ...SKY },
    curtain: { x: 0, y: SKY.h + 2, ...CURTAIN },
    ...(Object.fromEntries(boxes) as Props),
  };
}

const venue = (seed: Seed, version: number): KaraokeVenue => ({
  ...{ id: seed.id, version, author: seed.author, license: "CC-BY-4.0" },
  withdrawn: seed.there === null,
  data: { name: seed.name, pieces: piecesOf(seed.of) },
});

export class MockVenues extends MockShelf<KaraokeVenue, Seed> {
  protected readonly words = { one: "venue", all: "karaoke_venues" } as const;
  protected readonly galleryCmd = "karaoke_venue_gallery";
  protected readonly folder = "C:\\Users\\ana\\Documents\\mi-escenario";
  /** what each folder that was tried is painted like */
  private tries = 0;

  constructor(host: ShelfHost, downloaded: boolean) {
    super(host, VENUE_SEED, downloaded);
  }

  override handle(cmd: string, a: Record<string, unknown>): unknown {
    if (cmd !== "karaoke_venue_small") return super.handle(cmd, a);
    return painted(this.known(String(a.id)), 1 / 2).then(bytesOf);
  }

  protected made = venue;
  protected sheet = async (seed: Seed) => bytesOf(await painted(seed, 1));
  /** Its picture is asked for apart. */
  protected offer = () => Promise.resolve({});
  protected tried(): void {
    this.tries++;
  }
  protected mine(): Seed {
    const turn = 60 * this.tries;
    return {
      ...{ id: TRIED, name: "Mi escenario", author: "Ana", of: PATIO, turn, bytes: 0, there: 1 },
    };
  }
}

/** A sheet with other colours, as an address with all of it inside. */
async function painted({ of, turn }: Seed, size: number): Promise<string> {
  const canvas = document.createElement("canvas");
  const x = canvas.getContext("2d", { willReadFrequently: true });
  if (!x) return DOT;
  const [props, sky, drape] = await Promise.all(
    of.files.map(async (file) => {
      const image = new Image();
      image.src = file;
      await image.decode();
      return image;
    }),
  );
  const wide = SKY.w + 2 + 2 * props.naturalWidth;
  const tall = Math.max(SKY.h + 2 + CURTAIN.h, 2 * props.naturalHeight);
  [canvas.width, canvas.height] = [wide * size, tall * size];
  x.scale(size, size);
  x.imageSmoothingQuality = "high";
  const { sky: up, curtain } = piecesOf(of);
  x.drawImage(sky, up.x, up.y, up.w, up.h);
  x.drawImage(drape, curtain.x, curtain.y, curtain.w, curtain.h);
  x.drawImage(props, SKY.w + 2, 0, 2 * props.naturalWidth, 2 * props.naturalHeight);
  const all = x.getImageData(0, 0, canvas.width, canvas.height);
  for (let i = 0; i < all.data.length; i += 4) {
    turnHue(all.data, i, [{ from: 0, to: 360, by: turn }]);
  }
  x.putImageData(all, 0, 0);
  return canvas.toDataURL("image/png");
}
