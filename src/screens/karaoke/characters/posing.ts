// A character by itself, whole, on a canvas of its own. It is still until somebody looks at it: then
// it says hello, sways for a moment, and is still again.
import type { CharacterData } from "../../../ipc/types";
import { drawCharacter, shrink, sizeOf, type Sheet } from "../stage/drawing";
import { REACH } from "../stage/layout";
import { toward } from "../stage/motion";
import { idle } from "../stage/pulse";
import { Puppet } from "../stage/puppet";
import { FRAME_MS } from "../singer";

/** It moves for this long each time, and stops in this much more. */
const LOOKED_S = 3.4;
const FADES_S = 0.6;
const LATE_S = 0.05;
/** How much of the music of a song it moves with. */
const POWER = 0.6;

export class Posing {
  private readonly puppet = new Puppet(0, false);
  private sheet: Sheet | null = null;
  private box = { w: 0, h: 0, tall: 0, dense: 1 };
  private frame: number | undefined;
  private last = 0;
  private since = 0;
  private left = 0;
  private power = 0;

  constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly x: CanvasRenderingContext2D,
    private readonly who: CharacterData,
    private readonly image: HTMLImageElement,
    /** what a pixel of the sheet measures in this picture of it */
    private readonly part: number,
    private readonly shadow: string,
    /** for who asked for less motion */
    private readonly still: boolean,
  ) {
    this.puppet.freeze();
  }

  close(): void {
    if (this.frame !== undefined) cancelAnimationFrame(this.frame);
    this.frame = undefined;
  }

  /** The canvas has another size. */
  fit(): void {
    const { width: w, height: h } = this.canvas.getBoundingClientRect();
    const dense = window.devicePixelRatio || 1;
    const tall = Math.min(h * 0.9, w / 2 / REACH.left);
    this.box = { w, h, tall, dense };
    this.canvas.width = Math.round(w * dense);
    this.canvas.height = Math.round(h * dense);
    this.sheet =
      this.part < 1
        ? { image: this.image, scale: this.part }
        : shrink(this.image, sizeOf(this.who, tall) * dense);
    this.paint();
  }

  look(on: boolean): void {
    if (this.still) return;
    this.left = on ? LOOKED_S : 0;
    if (!on) return;
    if (this.puppet.gesture === null) this.puppet.play("hello");
    this.wake();
  }

  private wake(): void {
    if (this.frame !== undefined) return;
    this.last = performance.now();
    this.frame = requestAnimationFrame(this.next);
  }

  private readonly next = (now: number) => {
    this.frame = requestAnimationFrame(this.next);
    if (now - this.last < FRAME_MS) return;
    const seconds = Math.min(LATE_S, (now - this.last) / 1000);
    this.last = now;
    this.since += seconds;
    this.left -= seconds;
    this.power = toward(this.power, this.left > 0 ? POWER : 0, (seconds * POWER) / FADES_S);
    const groove = idle(this.since, this.power);
    this.puppet.update(seconds, { groove, voice: 0, pitch: 0 });
    if (this.left <= 0 && this.power === 0 && this.puppet.gesture === null) {
      this.close();
      this.puppet.freeze();
    }
    this.paint();
  };

  private paint(): void {
    const { x, sheet, box } = this;
    if (!sheet || box.w === 0) return;
    x.setTransform(box.dense, 0, 0, box.dense, 0, 0);
    x.clearRect(0, 0, box.w, box.h);
    x.imageSmoothingQuality = "high";
    const feet = { x: box.w / 2, y: box.h * 0.95 };
    drawCharacter(x, sheet, this.who, this.puppet.pose, feet, box.tall, this.shadow);
  }
}

/** The picture of the gallery is smaller than the sheet, and its data are for the sheet: how much
 * smaller it is can be known from where the pieces end. */
export function partOf({ pieces }: CharacterData, width: number): number {
  const ends = Math.max(...Object.values(pieces).map(({ x, w }) => x + w));
  const off = (part: number) => Math.abs(Math.log(width / ends / part));
  return [1, 1 / 2, 1 / 4].reduce((best, part) => (off(part) < off(best) ? part : best));
}
