// The wings of paper on a canvas: the line of who is going to sing, seen from behind the curtain, and
// the door of the theater, seen from the street. It is a still picture: it is drawn again only when
// the room changes, and gets from one picture to the other in a quarter of a second.
import parts from "../../../assets/stage/props.json";
import type { Performer } from "../../../store/characters";
import { drawCharacter, shrink, sizeOf, type Sheet } from "../stage/drawing";
import { REST, type Pose } from "../stage/gestures";
import { ease, mix } from "../stage/motion";
import type { Art, PropName, StageInks } from "../stage/scenery";
import { LAMPS, lookOf, middleOf, type Plan, type Scene } from "./plan";

type Canvas = CanvasRenderingContext2D;

export interface WingsInks extends StageInks {
  coral: string;
  rose: string;
  plum: string;
}

const CHANGE_MS = 280;
/** The drawings are not worth more pixels than these across. */
const WIDEST = 2560;
/** The part of the drape without its hem, as it hangs behind everything. */
const CLOTH = 505;
/** A drawing that was made for somebody this much taller, or shorter, is still good. */
const NEAR = 24;

const STANDS: Pose = { ...REST, rest: 1 };
/** Whoever is not ready is a little sleepy. */
const WAITS: Pose = { ...STANDS, eyes: 0.9 };

const ratio = (name: PropName) => parts[name].w / parts[name].h;

/** What is between one picture and the next. */
interface Seen {
  x: number;
  lit: number;
  bright: number;
}

export interface Region {
  x: number;
  y: number;
  w: number;
  h: number;
}

export class WingsPainter {
  private readonly seen = new Map<number, Seen>();
  /** from 0 to 1: how open the door is, and how closed the curtain */
  private door = 0;
  private curtain = 0;
  /** each one as big as they are seen */
  private readonly sheets = new Map<Performer, { sheet: Sheet; tall: number }>();
  private readonly aside = document.createElement("canvas");
  private dense = 1;
  private look = "";
  private frame: number | undefined;

  constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly art: Art,
    /** the drawings that are here; whoever has none is not seen yet */
    private readonly drawings: Map<Performer, HTMLImageElement>,
    private readonly ink: WingsInks,
    /** for who asked for less motion */
    private readonly still: boolean,
  ) {}

  close(): void {
    if (this.frame !== undefined) cancelAnimationFrame(this.frame);
    this.frame = undefined;
  }

  /** Goes from what is seen to this. With `at once` there is no way in between: it is the first
   * picture, or it has another size. */
  show(scene: Scene, plan: Plan, atOnce: boolean): void {
    const look = `${lookOf(scene, plan)} ${this.drawings.size}`;
    if (look === this.look && !atOnce) return;
    this.look = look;
    this.close();
    const to = new Map(
      scene.people.map(({ id, lit, bright }, i) => {
        const seen: Seen = { x: middleOf(plan, i), lit: Number(lit), bright: Number(bright) };
        return [id, seen] as const;
      }),
    );
    for (const id of [...this.seen.keys()]) if (!to.has(id)) this.seen.delete(id);
    // Whoever is new comes from the door.
    const comes = plan.w - plan.door / 2;
    const from = new Map(
      [...to].map(([id, seen]) => [id, this.seen.get(id) ?? { ...seen, x: comes }]),
    );
    const [doorWas, curtainWas] = [this.door, this.curtain];
    const [door, curtain] = [Number(scene.door === "open"), Number(scene.curtain === "shut")];
    const began = performance.now();
    const step = (now: number) => {
      const share = atOnce || this.still ? 1 : ease((now - began) / CHANGE_MS);
      for (const [id, seen] of to) {
        const was = from.get(id) ?? seen;
        this.seen.set(id, {
          x: mix(was.x, seen.x, share),
          lit: mix(was.lit, seen.lit, share),
          bright: mix(was.bright, seen.bright, share),
        });
      }
      this.door = mix(doorWas, door, share);
      this.curtain = mix(curtainWas, curtain, share);
      this.paint(scene, plan);
      this.frame = share < 1 ? requestAnimationFrame(step) : undefined;
    };
    step(began);
  }

  private paint(scene: Scene, plan: Plan): void {
    const { w, h } = plan;
    this.dense = Math.min(window.devicePixelRatio || 1, WIDEST / Math.max(1, w));
    const { dense } = this;
    const [wide, high] = [Math.round(w * dense), Math.round(h * dense)];
    if (this.canvas.width !== wide || this.canvas.height !== high) {
      [this.canvas.width, this.canvas.height] = [wide, high];
      this.sheets.clear();
    }
    const x = this.canvas.getContext("2d");
    if (!x) return;
    x.setTransform(dense, 0, 0, dense, 0, 0);
    x.imageSmoothingQuality = "high";
    x.clearRect(0, 0, w, h);
    if (scene.view === "inside") this.inside(x, scene, plan);
    else this.outside(x, scene, plan);
  }

  // ───────────── from behind the curtain ─────────────

  private inside(x: Canvas, scene: Scene, plan: Plan): void {
    const { w, h, opening, column, slots } = plan;
    const { people, lamps } = scene;
    const floor = Math.min(70, h * 0.24);
    const valance = Math.min(34, h * 0.12);
    const ground = h - floor * 0.42;

    this.cloth(x, w, h);
    this.boards(x, w, h, floor);
    this.wayOut(x, plan, floor, valance);
    this.doorway(x, scene, plan, ground);

    // Where somebody else could stand.
    for (let i = people.length; i < slots; i++) {
      this.cross(x, middleOf(plan, i), ground - 3, Math.min(17, column * 0.12));
    }

    const lamp = Math.min(118, h * 0.33, column * 0.95);
    const tall = Math.min((h - valance) * 0.7, column * 1.95);
    if (lamps !== null) {
      const each = (w - opening - plan.door) / LAMPS;
      for (let i = 0; i < LAMPS; i++) {
        this.lamp(x, i, opening + each * (i + 0.5), valance - 6, lamp, Number(i < lamps));
      }
    }
    const standing = people.flatMap((one) => {
      const seen = this.seen.get(one.id);
      return seen ? [{ ...one, seen }] : [];
    });
    if (lamps === null) {
      const aside = Math.min(column * 0.3, tall * 0.2);
      standing.forEach(({ seen }, i) => {
        this.cone(x, seen.x, valance, ground, column, seen.lit);
        this.lamp(x, i, seen.x - aside, valance - 6, lamp, seen.lit);
      });
    }
    for (const { who, away, seen } of standing) {
      if (away) this.shape(x, who, seen.x, ground, tall);
      else this.person(x, who, seen.x, ground, tall, seen.bright);
    }

    const tiles = Math.max(1, Math.round(w / (ratio("valance") * valance)));
    x.save();
    this.shade(x, 8, 3);
    for (let i = 0; i < tiles; i++) {
      this.put(x, "valance", { x: (i * w) / tiles, y: 0, w: w / tiles + 0.6, h: valance });
    }
    x.restore();
  }

  /** The curtain, from behind: it is dark there. */
  private cloth(x: Canvas, w: number, h: number): void {
    const { drape } = this.art;
    const high = h * 1.12;
    const wide = (drape.width / CLOTH) * high;
    for (let at = 0, i = 0; at < w; at += Math.max(1, wide - 1), i++) {
      const mirror = i % 2 === 1;
      x.save();
      x.translate(mirror ? at + wide : at, 0);
      if (mirror) x.scale(-1, 1);
      x.drawImage(drape, 0, 0, drape.width, CLOTH, 0, 0, wide, high);
      x.restore();
    }
    this.night(x, 0.56, w, h);
  }

  /** The way out to sing, with the light of the stage on the floor. */
  private wayOut(x: Canvas, plan: Plan, floor: number, valance: number): void {
    const { h, opening } = plan;
    const { art, ink } = this;
    const foot = h - floor * 0.62;
    x.save();
    x.beginPath();
    x.rect(0, 0, opening, foot);
    x.clip();
    // The moon is seen in the middle.
    const high = h * 1.18;
    const wide = (art.sky.width / art.sky.height) * high;
    x.drawImage(art.sky, opening * 0.5 - wide * 0.157, -high * 0.05, wide, high);
    const town = opening * 1.7;
    const roofs = town / ratio("terrace");
    this.put(x, "terrace", { x: -opening * 0.1, y: foot - roofs * 0.72, w: town, h: roofs });
    if (this.curtain > 0) {
      const cloth = Math.max((art.drape.width * h) / art.drape.height, opening);
      const left = -cloth * (1 - this.curtain);
      x.drawImage(art.drape, 0, 0, art.drape.width, CLOTH, left, 0, cloth, h);
    }
    x.restore();

    x.save();
    x.globalAlpha = 0.05 + 0.15 * (1 - this.curtain);
    x.fillStyle = ink.lamp;
    x.beginPath();
    x.moveTo(opening, valance);
    x.lineTo(opening + plan.column * 0.95, h);
    x.lineTo(opening, h);
    x.fill();
    x.restore();

    const side = Math.min(opening * 0.46, ratio("side") * foot);
    x.save();
    x.translate(opening + 5, 0);
    x.scale(-1, 1);
    this.put(x, "side", { x: 0, y: 0, w: side, h: foot + 4 });
    x.restore();
    x.save();
    this.shade(x, 7, 2);
    x.fillStyle = ink.paper;
    x.fillRect(opening, 0, 5, foot + 3);
    x.restore();
  }

  private doorway(x: Canvas, { caller }: Scene, plan: Plan, ground: number): void {
    const { w, h, door } = plan;
    const high = Math.min(h * 0.68, Math.max(door * 1.35, h * 0.5));
    const wide = high * 0.53;
    // Without room, the end of the wall cuts it.
    const middle = Math.max(w - door / 2, w - door + wide / 2 + 12);
    this.leaf(x, { x: middle - wide / 2, y: ground + 2 - high, w: wide, h: high }, this.door);
    if (caller) this.person(x, caller, middle - wide * 0.02, ground, high * 0.9, 1);
  }

  // ───────────── from the street ─────────────

  private outside(x: Canvas, { outside: { lamp, who } }: Scene, { w, h }: Plan): void {
    const { art, ink } = this;
    const cover = Math.max(w / art.sky.width, (h * 1.25) / art.sky.height);
    x.drawImage(art.sky, 0, -h * 0.06, art.sky.width * cover, art.sky.height * cover);
    const floor = Math.min(70, h * 0.24);
    const ground = h - floor * 0.42;
    // The town, behind.
    const town = Math.min(w * 0.46, h * 0.86 * ratio("terrace"));
    const roofs = town / ratio("terrace");
    x.save();
    x.translate(w, 0);
    x.scale(-1, 1);
    this.put(x, "terrace", { x: 0, y: h - floor * 0.7 - roofs * 0.86, w: town, h: roofs });
    x.restore();
    if (!lamp) this.night(x, 0.34, w, h);
    this.boards(x, w, h, floor);

    // The theater: a house of paper with an awning.
    const house = {
      x: w * 0.12,
      w: Math.min(w * 0.42, h * 1.5),
      h: Math.min(h * 0.82, h - 26),
    };
    x.save();
    this.shade(x, 12, 4);
    x.fillStyle = ink.paper;
    x.fillRect(house.x - 4, ground - house.h - 4, house.w + 8, house.h + 4);
    x.restore();
    x.fillStyle = ink.plum;
    x.fillRect(house.x, ground - house.h, house.w, house.h);

    const awning = Math.min(30, h * 0.12);
    const high = Math.min(house.h * 0.72, house.w * 0.8);
    const wide = high * 0.56;
    const middle = house.x + house.w * 0.5;
    const pane = {
      x: middle - house.w * 0.405,
      y: ground - high * 0.86,
      w: house.w * 0.13,
      h: high * 0.42,
    };
    this.paper(x, pane, lamp ? ink.lamp : ink.night);
    x.fillStyle = ink.paper;
    x.fillRect(pane.x + pane.w / 2 - 1.5, pane.y, 3, pane.h);
    this.leaf(x, { x: middle - wide / 2, y: ground + 2 - high, w: wide, h: high }, 0, lamp);

    const tiles = Math.max(3, Math.round(house.w / (ratio("valance") * awning)));
    const each = (house.w + 24) / tiles;
    x.save();
    this.shade(x, 8, 4);
    for (let i = 0; i < tiles; i++) {
      const y = ground - high - awning * 1.35;
      this.put(x, "valance", { x: house.x - 12 + i * each, y, w: each + 0.6, h: awning });
    }
    x.restore();

    // The lamp hangs from above, over whoever waits.
    const [hangs, down] = [house.x + house.w + Math.min(52, h * 0.17), h * 0.16];
    x.fillStyle = ink.paper;
    x.fillRect(hangs - 0.75, 0, 1.5, down + 3);
    this.lamp(x, 0, hangs, down, Math.min(120, h * 0.4), Number(lamp));
    if (who) {
      const at = middle + wide * 0.5 + high * 0.46;
      this.person(x, who, at, ground + 3, high * 1.02, lamp ? 1 : 0.55);
    }
  }

  // ───────────── pieces ─────────────

  private put(x: Canvas, name: PropName, to: Region): void {
    const { x: left, y: top, w, h } = parts[name];
    x.drawImage(this.art.props, left, top, w, h, to.x, to.y, to.w, to.h);
  }

  private boards(x: Canvas, w: number, h: number, floor: number): void {
    const tile = Math.max(1, ratio("floor") * floor);
    for (let at = 0; at < w; at += tile - 0.5) {
      this.put(x, "floor", { x: at, y: h - floor, w: tile, h: floor });
    }
  }

  /** A door in its frame, with the moon outside. `light`: there is some behind its window. */
  private leaf(x: Canvas, { x: left, y: top, w, h }: Region, open: number, light = false): void {
    const { ink, art } = this;
    const [middle, foot] = [left + w / 2, top + h];
    x.save();
    this.shade(x, 9, 3);
    x.fillStyle = ink.paper;
    x.beginPath();
    x.roundRect(left - 6, top - 6, w + 12, h + 6, [12, 12, 0, 0]);
    x.fill();
    x.restore();
    x.save();
    x.beginPath();
    x.roundRect(left, top, w, h, [7, 7, 0, 0]);
    x.clip();
    const high = h * 1.5;
    const wide = (art.sky.width / art.sky.height) * high;
    x.drawImage(art.sky, left + w * 0.42 - wide * 0.157, top - high * 0.02, wide, high);
    const leaf = w * (1 - 0.8 * open);
    x.fillStyle = ink.coral;
    x.beginPath();
    x.moveTo(left + w, top);
    x.lineTo(left + w - leaf, top + h * 0.05 * open);
    x.lineTo(left + w - leaf, foot + h * 0.02 * open);
    x.lineTo(left + w, foot);
    x.fill();
    if (open < 0.4) {
      // Seen from the front it has a panel, a round window and a knob.
      x.globalAlpha = 1 - open * 2.5;
      const panel = { x: middle - w * 0.27, y: foot - h * 0.42, w: w * 0.54, h: h * 0.3 };
      this.paper(x, panel, ink.rose, false);
      x.fillStyle = light ? ink.lamp : ink.night;
      x.strokeStyle = ink.paper;
      x.lineWidth = Math.max(2, w * 0.035);
      x.beginPath();
      x.arc(middle, top + h * 0.3, w * 0.2, 0, 2 * Math.PI);
      x.fill();
      x.stroke();
      x.fillStyle = ink.lamp;
      x.beginPath();
      x.arc(left + w * 0.14, foot - h * 0.46, Math.max(3, w * 0.055), 0, 2 * Math.PI);
      x.fill();
    }
    x.restore();
  }

  /** A flat sheet, with its edge. */
  private paper(x: Canvas, { x: left, y: top, w, h }: Region, fill: string, shadow = true): void {
    x.save();
    if (shadow) this.shade(x, 5, 2);
    x.fillStyle = this.ink.paper;
    x.fillRect(left - 3, top - 3, w + 6, h + 6);
    x.restore();
    x.fillStyle = fill;
    x.fillRect(left, top, w, h);
  }

  /** `i` says which of the two it is: they alternate. */
  private lamp(x: Canvas, i: number, at: number, top: number, h: number, lit: number): void {
    const name = i % 2 ? "lampCream" : "lampPink";
    const w = h * ratio(name);
    const place = { x: at - w / 2, y: top, w, h };
    this.shaded(x, 0.62 * (1 - lit), place, (to) => this.put(to, name, place));
    if (lit <= 0) return;
    const [middle, far] = [top + h * 0.5, h * 0.95];
    const glow = x.createRadialGradient(at, middle, 0, at, middle, far);
    glow.addColorStop(0, this.ink.lamp);
    glow.addColorStop(1, "transparent");
    x.save();
    x.globalCompositeOperation = "lighter";
    x.globalAlpha = 0.42 * lit;
    x.fillStyle = glow;
    x.fillRect(at - far, middle - far, 2 * far, 2 * far);
    x.restore();
  }

  /** The light of a lamp, that gets to the floor. */
  private cone(
    x: Canvas,
    at: number,
    top: number,
    foot: number,
    column: number,
    lit: number,
  ): void {
    if (lit <= 0) return;
    x.save();
    x.globalAlpha = 0.13 * lit;
    x.fillStyle = this.ink.beam;
    x.beginPath();
    x.moveTo(at - column * 0.13, top);
    x.lineTo(at + column * 0.13, top);
    x.lineTo(at + column * 0.44, foot + 8);
    x.lineTo(at - column * 0.44, foot + 8);
    x.fill();
    x.restore();
  }

  /** A mark of tape on the floor. */
  private cross(x: Canvas, at: number, y: number, size: number): void {
    x.save();
    x.translate(at, y);
    x.scale(1, 0.42);
    x.globalAlpha = 0.75;
    x.strokeStyle = this.ink.paper;
    x.lineWidth = size * 0.42;
    x.beginPath();
    x.moveTo(-size, -size);
    x.lineTo(size, size);
    x.moveTo(size, -size);
    x.lineTo(-size, size);
    x.stroke();
    x.restore();
  }

  /** Somebody, looking at the stage, that is at their left. */
  private person(
    x: Canvas,
    who: Performer,
    at: number,
    foot: number,
    tall: number,
    bright: number,
  ): void {
    const draw = this.drawn(who, at, foot, tall, bright > 0.5 ? STANDS : WAITS);
    if (draw) this.shaded(x, 0.6 * (1 - bright), around(at, foot, tall), draw);
  }

  /** The place that waits for somebody: their shape, of the colour of the night. */
  private shape(x: Canvas, who: Performer, at: number, foot: number, tall: number): void {
    const draw = this.drawn(who, at, foot, tall, WAITS);
    if (!draw) return;
    x.save();
    x.globalAlpha = 0.5;
    this.shaded(x, 0.86, around(at, foot, tall), draw, this.ink.plum);
    x.restore();
  }

  private drawn(who: Performer, at: number, foot: number, tall: number, pose: Pose) {
    const sheet = this.sheetOf(who, tall);
    if (!sheet) return null;
    return (to: Canvas) => {
      to.save();
      to.translate(at, foot);
      to.scale(-1, 1);
      drawCharacter(to, sheet, who.data, pose, { x: 0, y: 0 }, tall, this.ink.night);
      to.restore();
    };
  }

  /** The same with the night over it, that never gets out of its shape. All of it has to be in
   * `region`. */
  private shaded(
    x: Canvas,
    night: number,
    region: Region,
    draw: (to: Canvas) => void,
    ink = this.ink.night,
  ): void {
    if (night <= 0.01) return draw(x);
    const { aside, dense } = this;
    const to = aside.getContext("2d");
    if (!to) return;
    const [left, top] = [Math.floor(region.x * dense), Math.floor(region.y * dense)];
    const [wide, high] = [Math.ceil(region.w * dense) + 1, Math.ceil(region.h * dense) + 1];
    // A new size leaves it empty too.
    if (aside.width < wide || aside.height < high) {
      aside.width = Math.max(aside.width, wide);
      aside.height = Math.max(aside.height, high);
    }
    to.setTransform(1, 0, 0, 1, 0, 0);
    to.clearRect(0, 0, wide, high);
    to.setTransform(dense, 0, 0, dense, -left, -top);
    to.imageSmoothingQuality = "high";
    draw(to);
    to.save();
    to.setTransform(1, 0, 0, 1, 0, 0);
    to.globalCompositeOperation = "source-atop";
    to.globalAlpha = night;
    to.fillStyle = ink;
    to.fillRect(0, 0, wide, high);
    to.restore();
    x.save();
    x.setTransform(1, 0, 0, 1, 0, 0);
    x.drawImage(aside, 0, 0, wide, high, left, top, wide, high);
    x.restore();
  }

  private sheetOf(who: Performer, tall: number): Sheet | null {
    const image = this.drawings.get(who);
    if (!image) return null;
    const known = this.sheets.get(who);
    if (known && Math.abs(known.tall - tall) < NEAR) return known.sheet;
    const sheet = shrink(image, sizeOf(who.data, tall) * this.dense);
    this.sheets.set(who, { sheet, tall });
    return sheet;
  }

  private night(x: Canvas, much: number, w: number, h: number): void {
    x.save();
    x.globalAlpha = much;
    x.fillStyle = this.ink.night;
    x.fillRect(0, 0, w, h);
    x.restore();
  }

  private shade(x: Canvas, blur: number, down: number): void {
    x.shadowColor = this.ink.night;
    x.shadowBlur = blur * this.dense;
    x.shadowOffsetY = down * this.dense;
  }
}

/** Where somebody this tall can be drawn, with their shadow. */
export const around = (at: number, foot: number, tall: number): Region => ({
  x: at - tall * 0.6,
  y: foot - tall * 1.3,
  w: tall * 1.2,
  h: tall * 1.4,
});
