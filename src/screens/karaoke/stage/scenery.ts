// The paper theater on a canvas. What does not move is put together once, at the size it is seen,
// and after that it is only copied: a frame is some thirty pictures.
import parts from "../../../assets/stage/props.json";
import type { Box, Layout } from "./layout";
import { clamp, ease, spring } from "./motion";
import type { Petal, Show } from "./show";

type Canvas = CanvasRenderingContext2D;
export type PropName = keyof typeof parts;

/** The pictures of the theater. */
export interface Art {
  props: HTMLImageElement;
  sky: HTMLImageElement;
  drape: HTMLImageElement;
}

/** The colours of ymd on the stage, as the theme has them. */
export interface StageInks {
  /** the shadows, and the night when the lights are off */
  night: string;
  paper: string;
  lamp: string;
  beam: string;
  /** behind everybody, without a theater */
  bare: string;
}

/** Where the lamps hang, in parts of the width. */
const LAMPS: [PropName, number][] = [
  ["lampPink", 0.095],
  ["lampCream", 0.292],
];
/** How much of the night there is with the lights off. */
const DARK = 0.4;

function put(x: Canvas, { props }: Art, name: PropName, to: Box) {
  const { x: left, y: top, w, h } = parts[name];
  x.drawImage(props, left, top, w, h, to.x, to.y, to.w, to.h);
}

/** Half of the stage, and the same in a mirror. */
function twice(x: Canvas, w: number, half: () => void) {
  half();
  x.save();
  x.translate(w, 0);
  x.scale(-1, 1);
  half();
  x.restore();
}

/** What is put together once for each size of the stage. */
export class Scenery {
  private readonly floor: HTMLCanvasElement;
  private readonly valance: HTMLCanvasElement;
  private readonly lamp: HTMLCanvasElement;
  private readonly beam: HTMLCanvasElement;
  /** the whole set, while neither the lights nor what blooms are changing */
  private set: { key: string; canvas: HTMLCanvasElement } | null = null;
  private poster: HTMLCanvasElement | null = null;

  constructor(
    private readonly art: Art,
    private readonly ink: StageInks,
    private readonly to: Layout,
    /** pixels of the screen in each one of the page */
    private readonly dense: number,
  ) {
    const { w, h, floor, valance } = to;
    this.floor = this.made(w, floor, (x) => {
      const tile = (parts.floor.w * floor) / parts.floor.h;
      for (let at = 0; at < w; at += Math.max(1, tile - 0.5)) {
        put(x, art, "floor", { x: at, y: 0, w: tile, h: floor });
      }
    });
    this.valance = this.made(w, valance + 8, (x) => {
      const tiles = Math.max(1, Math.round(w / ((parts.valance.w * valance) / parts.valance.h)));
      const tile = w / tiles;
      this.shade(x, 8, 3);
      for (let i = 0; i < tiles; i++) {
        put(x, art, "valance", { x: i * tile, y: 0, w: tile + 0.6, h: valance });
      }
    });
    // Light is a colour of ymd with a shape: the shape is drawn first.
    this.lamp = this.made(160, 160, (x) => {
      const shape = x.createRadialGradient(80, 80, 0, 80, 80, 80);
      shape.addColorStop(0, "rgb(0 0 0 / 0.62)");
      shape.addColorStop(0.4, "rgb(0 0 0 / 0.22)");
      shape.addColorStop(1, "rgb(0 0 0 / 0)");
      x.fillStyle = shape;
      x.fillRect(0, 0, 160, 160);
      tint(x, ink.lamp, 160, 160);
    });
    this.beam = this.made(420, h, (x) => {
      const shape = x.createLinearGradient(0, 0, 0, h);
      shape.addColorStop(0, "rgb(0 0 0 / 0.3)");
      shape.addColorStop(1, "rgb(0 0 0 / 0.05)");
      x.fillStyle = shape;
      x.beginPath();
      x.moveTo(175, 0);
      x.lineTo(245, 0);
      x.lineTo(400, h);
      x.lineTo(20, h);
      x.fill();
      tint(x, ink.beam, 420, h);
    });
  }

  /** The cover of the song, in its frame of paper. */
  hang(cover: HTMLImageElement): void {
    const { poster } = this.to;
    if (!poster) return;
    const { w } = poster;
    this.poster = this.made(w + 40, w + 40, (x) => {
      x.save();
      this.shade(x, 8, 4);
      x.fillStyle = this.ink.paper;
      x.fillRect(15, 15, w + 10, w + 10);
      x.restore();
      // The middle of it: some are wide, with nothing at the sides.
      const side = Math.min(cover.naturalWidth, cover.naturalHeight);
      const left = (cover.naturalWidth - side) / 2;
      const top = (cover.naturalHeight - side) / 2;
      x.drawImage(cover, left, top, side, side, 20, 20, w, w);
    });
  }

  /** What is behind who sings. */
  behind(x: Canvas, show: Show, seconds: number): void {
    const { to, art } = this;
    const { lights, bloom } = show;
    const calm = (lights === 0 || lights === 1) && (bloom === 0 || bloom === 1);
    if (calm) x.drawImage(this.setOf(lights, bloom), 0, 0, to.w, to.h);
    else this.build(x, lights, bloom);
    if (bloom > 0) this.branches(x, show);
    LAMPS.forEach(([name, across], i) => {
      const h = Math.min(118, to.h * 0.25);
      const w = (h * parts[name].w) / parts[name].h;
      const swings = show.still ? 0 : Math.sin(seconds * 1.1 + i * 2) * 0.025;
      x.save();
      x.translate(to.w * across, to.valance - 8);
      x.rotate(swings + show.sway * 0.02 * lights);
      put(x, art, name, { x: -w / 2, y: 0, w, h });
      if (lights > 0) {
        x.globalCompositeOperation = "lighter";
        x.globalAlpha = lights * show.glow;
        x.drawImage(this.lamp, -h, -h * 0.48, 2 * h, 2 * h);
      }
      x.restore();
    });
    const poster = show.scene.at === "results" ? to.posterAtEnd : to.poster;
    // Those who are even need its room.
    if (this.poster && poster && show.even.length === 0) {
      x.save();
      x.translate(poster.x + poster.w / 2, poster.y + poster.h / 2);
      x.rotate(0.05);
      const side = poster.w + 40;
      x.drawImage(this.poster, -side / 2, -side / 2, side, side);
      x.restore();
    }
  }

  /** The light over who sings. */
  light(x: Canvas, across: number, lights: number): void {
    x.save();
    x.globalAlpha = 0.4 + 0.45 * lights;
    x.drawImage(this.beam, across - 210, 0, 420, this.to.h);
    x.restore();
  }

  /** What is in front of everybody. */
  front(x: Canvas, { petals, curtain }: Show): void {
    const { to, art } = this;
    for (const petal of petals) this.petal(x, petal);
    const side = { x: 0, y: 0, w: to.side, h: to.h - to.floor * 0.28 };
    twice(x, to.w, () => put(x, art, "side", side));
    if (curtain > 0) {
      const half = to.w / 2;
      const w = Math.max((art.drape.width * to.h) / art.drape.height, half);
      const open = 1 - curtain ** 2 * (3 - 2 * curtain);
      twice(x, to.w, () => {
        x.save();
        x.beginPath();
        x.rect(0, 0, half, to.h);
        x.clip();
        x.drawImage(art.drape, half * (1 - open) - w, 0, w, to.h);
        x.restore();
      });
    }
    x.drawImage(this.valance, 0, 0, to.w, to.valance + 8);
  }

  private petal(x: Canvas, petal: Petal): void {
    const name = petal.coral ? "petalCoral" : "petalPink";
    const h = (petal.size * parts[name].h) / parts[name].w;
    x.save();
    x.translate(petal.x * this.to.w + Math.sin(petal.sway) * 22, petal.y);
    x.rotate(petal.turn);
    x.scale(1, 0.55 + 0.45 * Math.cos(petal.sway * 1.4));
    put(x, this.art, name, { x: -petal.size / 2, y: -h / 2, w: petal.size, h });
    x.restore();
  }

  private branches(x: Canvas, { bloom, sway }: Show): void {
    const { w, h, side } = this.to;
    const long = Math.min(330, w * 0.3);
    const grown = 1 - spring(bloom);
    const branch = (size: number, down: number) => {
      const wide = long * size;
      const high = (wide * parts.branch.h) / parts.branch.w;
      x.save();
      x.globalAlpha = clamp(ease(bloom) * 1.6);
      x.translate(side * 0.45, h * down);
      x.rotate(-grown * 0.9 - sway * 0.012);
      put(x, this.art, "branch", { x: -10, y: -high * 0.72, w: wide, h: high });
      x.restore();
    };
    branch(1, 0.42);
    x.save();
    x.translate(w, 0);
    x.scale(-1, 1);
    branch(0.78, 0.8);
    x.restore();
  }

  private setOf(lights: number, bloom: number): HTMLCanvasElement {
    const key = `${lights} ${bloom}`;
    if (this.set?.key !== key) {
      const { w, h } = this.to;
      this.set = { key, canvas: this.made(w, h, (x) => this.build(x, lights, bloom)) };
    }
    return this.set.canvas;
  }

  /** The sky, the terraces that come up when it blooms, the night and the floor. */
  private build(x: Canvas, lights: number, bloom: number): void {
    const { to, art, ink } = this;
    const { sky } = art;
    const cover = Math.max(to.w / sky.width, to.h / sky.height);
    const high = sky.height * cover;
    x.drawImage(sky, 0, Math.min(0, (to.h - high) * 0.16), sky.width * cover, high);
    if (bloom > 0) {
      const half = to.w / 2 + 0.5;
      const h = (half * parts.terrace.h) / parts.terrace.w;
      const y = to.h - to.floor * 0.62 - h * ease(bloom) * 0.86;
      x.save();
      x.globalAlpha = clamp(bloom * 2);
      twice(x, to.w, () => put(x, art, "terrace", { x: 0, y, w: half, h }));
      x.restore();
    }
    if (lights < 1) {
      x.save();
      x.globalAlpha = DARK * (1 - lights);
      x.fillStyle = ink.night;
      x.fillRect(0, 0, to.w, to.h);
      x.restore();
    }
    x.drawImage(this.floor, 0, to.h - to.floor, to.w, to.floor);
  }

  private shade(x: Canvas, blur: number, down: number): void {
    x.shadowColor = this.ink.night;
    x.shadowBlur = blur * this.dense;
    x.shadowOffsetY = down * this.dense;
  }

  private made(w: number, h: number, draw: (x: Canvas) => void): HTMLCanvasElement {
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(w * this.dense));
    canvas.height = Math.max(1, Math.round(h * this.dense));
    const x = canvas.getContext("2d");
    if (!x) return canvas;
    x.scale(this.dense, this.dense);
    x.imageSmoothingQuality = "high";
    draw(x);
    return canvas;
  }
}

/** Gives a colour to a shape, and leaves it as transparent as it was. */
function tint(x: Canvas, ink: string, w: number, h: number) {
  x.globalCompositeOperation = "source-in";
  x.fillStyle = ink;
  x.fillRect(0, 0, w, h);
}
