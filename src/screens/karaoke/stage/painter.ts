// The canvas of the stage: when it is drawn, at what size, and in which order. While the song plays
// it goes with the frames of the player, and by itself only while something is still moving.
import type { KaraokeNote } from "../../../ipc/types";
import type { Art } from "../../../store/venues";
import { fold, heightOf, noteAt, scaleOf, type Scale } from "../notes";
import { FRAME_MS, phaseOf, type Heard } from "../singer";
import type { Character } from "./characters";
import { drawCharacter, shrink, sizeOf, type Sheet } from "./drawing";
import { aloneIn, isSeen, layoutOf, type Layout } from "./layout";
import type { Pace } from "./pace";
import { Scenery, type StageInks } from "./scenery";
import type { Actor, Moment, Show } from "./show";

/** A frame that comes late is not made up for. */
const LATE_S = 0.05;
/** The drawings are not worth more pixels than these across. */
const WIDEST = 2560;

/** One of those who sing, with the picture of their character. */
export interface Seat {
  data: Character;
  image: HTMLImageElement;
}

export interface Pictures {
  seats: Seat[];
  /** null: only the characters, for a computer that can't do more */
  art: Art | null;
  cover: HTMLImageElement | null;
}

export const inksOf = (canvas: HTMLElement): StageInks => {
  const style = getComputedStyle(canvas);
  const ink = (name: string) => style.getPropertyValue(name).trim();
  return {
    night: ink("--sing-ground"),
    paper: ink("--sing-ink"),
    lamp: ink("--sing-focus"),
    beam: ink("--sing-ink"),
    bare: ink("--sing-board"),
  };
};

export class Painter {
  private readonly scale: Scale;
  private readonly ink: StageInks;
  private readonly unfollow: () => void;
  private layout: Layout | null = null;
  private dense = 1;
  private pictures: Pictures | null = null;
  private scenery: Scenery | null = null;
  /** each one as they are seen when they wait */
  private small: Sheet[] = [];
  private last = 0;
  private frame: number | undefined;
  private played = false;

  constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly x: CanvasRenderingContext2D,
    private readonly singer: Heard,
    private readonly show: Show,
    private readonly notes: KaraokeNote[],
    private readonly pace: Pace,
    /** it has been too slow for too long */
    private readonly onSlow: () => void,
    /** there are no notes to leave room for */
    private readonly alone = false,
  ) {
    this.scale = scaleOf(notes);
    this.ink = inksOf(canvas);
    pace.reset();
    this.unfollow = singer.onFrame((frame) => this.draw(frame));
    show.changed = () => this.wake();
  }

  close(): void {
    this.unfollow();
    this.show.changed = () => {};
    if (this.frame !== undefined) cancelAnimationFrame(this.frame);
  }

  /** The canvas has another size. Says where the notes go. */
  fit(): Layout {
    // Putting it together again takes a while, and it is not what is slow.
    this.pace.reset();
    const { width, height } = this.canvas.getBoundingClientRect();
    this.dense = Math.min(window.devicePixelRatio || 1, WIDEST / Math.max(1, width));
    this.canvas.width = Math.round(width * this.dense);
    this.canvas.height = Math.round(height * this.dense);
    this.layout = this.alone
      ? aloneIn(width, height)
      : layoutOf(width, height, this.show.actors.length - 1);
    this.show.resize(this.layout);
    this.prepare();
    return this.layout;
  }

  /** What it is drawn with, once it is here. */
  dress(pictures: Pictures): void {
    this.pictures = pictures;
    this.prepare();
  }

  private prepare(): void {
    const { pictures, layout, dense } = this;
    if (!pictures || !layout || !isSeen(layout)) return;
    const { art, cover, seats } = pictures;
    this.scenery = art && new Scenery(art, this.ink, layout, dense);
    if (cover) this.scenery?.hang(cover);
    const tall = layout.waiting[0]?.h ?? 0;
    this.small = seats.map(({ data, image }) => shrink(image, sizeOf(data, tall) * dense));
    this.paint();
    this.wake();
  }

  private get plays(): boolean {
    return phaseOf(this.singer.view) === "playing";
  }

  /** `frame` is its time; without one, something else changed. */
  private draw(frame?: number): void {
    if (this.plays) {
      // What changed is seen in the next frame, that is on its way.
      if (frame === undefined) return;
      if (!this.show.still && this.pace.isSlow(frame)) this.onSlow();
    } else {
      this.pace.reset();
      if (this.played) this.show.settle();
    }
    this.played = this.plays;
    if (this.show.still) return;
    if (frame !== undefined && frame - this.last < FRAME_MS) return this.wake();
    const seconds = frame === undefined ? 0 : Math.min(LATE_S, (frame - this.last) / 1000);
    if (frame !== undefined) this.last = frame;
    this.show.step(seconds, this.moment());
    this.paint();
    this.wake();
  }

  /** With the song stopped nobody else draws. */
  private wake(): void {
    if (this.show.still) return this.paint();
    if (this.frame !== undefined || this.plays || !this.show.moves) return;
    this.frame = requestAnimationFrame((frame) => {
      this.frame = undefined;
      this.draw(frame);
    });
  }

  private moment(): Moment {
    const { singer, scale } = this;
    const ms = singer.heard();
    const last = singer.voices[singer.voices.length - 1];
    const pitch = noteAt(this.notes, ms)?.pitch ?? null;
    return {
      ms,
      // What is not a voice does not move the mouth: the music can come in through the microphone.
      voice: last?.heard ? singer.loudness() : 0,
      pitch: pitch === null ? 0 : 2 * heightOf(fold(pitch, scale), scale) - 1,
    };
  }

  private paint(): void {
    const { x, layout, show, scenery, pictures, dense } = this;
    if (!pictures || !layout || !isSeen(layout)) return;
    x.setTransform(dense, 0, 0, dense, 0, 0);
    if (scenery) scenery.behind(x, show, this.last / 1000);
    else {
      x.fillStyle = this.ink.bare;
      x.fillRect(0, 0, layout.w, layout.h);
    }
    const { front } = show;
    const act = () => front.forEach((actor) => this.act(actor, layout));
    for (const actor of show.actors) if (!front.includes(actor)) this.act(actor, layout);
    for (const { spot } of front) scenery?.light(x, spot.x * layout.w, show.lights);
    const inFront = scenery !== null && show.inFront;
    if (!inFront) act();
    scenery?.front(x, show);
    if (inFront) act();
  }

  private act({ seat, spot, puppet }: Actor, layout: Layout): void {
    const one = this.pictures?.seats[seat];
    if (!one) return;
    const h = spot.h * layout.h;
    const small = this.small[seat];
    const fits = small && sizeOf(one.data, h) * this.dense <= small.scale * 1.2;
    const sheet = fits ? small : { image: one.image, scale: 1 };
    const feet = { x: spot.x * layout.w, y: spot.y * layout.h };
    drawCharacter(this.x, sheet, one.data, puppet.pose, feet, h, this.ink.night);
  }
}
