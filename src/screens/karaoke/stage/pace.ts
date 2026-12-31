// Whether this computer can draw the stage without the song looking stuck.

/** Fewer frames a second than these are few, or than this part of what the screen has: a television
 * can have only 30. */
const ENOUGH = 40;
const MOST = 0.75;
/** And this long with few of them is too much. */
const SECONDS = 3;
/** Nobody was looking: a frame this late says nothing of the computer. */
const AWAY_MS = 500;

export class Pace {
  private since: number | null = null;
  private last = 0;
  private frames = 0;
  private slow = 0;
  private enough = ENOUGH;
  /** the most frames a second that were seen before drawing anything */
  private screen = 0;

  /** The time between two frames with nothing to draw. */
  rests(gap: number): void {
    if (gap <= 0) return;
    this.screen = Math.max(this.screen, 1000 / gap);
    this.enough = Math.min(ENOUGH, MOST * this.screen);
  }

  /** The time of a frame. Says whether it has been slow for too long, and then it starts again. */
  isSlow(now: number): boolean {
    if (this.since === null || now - this.last > AWAY_MS) {
      this.start(now);
      return false;
    }
    this.last = now;
    this.frames++;
    const went = now - this.since;
    if (went < 1000) return false;
    this.slow = (this.frames * 1000) / went < this.enough ? this.slow + 1 : 0;
    this.since = now;
    this.frames = 0;
    if (this.slow < SECONDS) return false;
    this.start(now);
    return true;
  }

  /** The song stopped, or something else is being drawn. */
  reset(): void {
    this.since = null;
  }

  private start(now: number): void {
    this.since = this.last = now;
    this.frames = this.slow = 0;
  }
}

/** The frames that are enough to know how many the screen has. */
const REST = 12;

/** Looks at the screen while the pictures of the stage are on their way. Gives what stops it. */
export function watch(pace: Pace): () => void {
  let left = REST;
  let last: number | null = null;
  const look = (now: number) => {
    if (last !== null) pace.rests(now - last);
    last = now;
    if (left-- > 0) frame = requestAnimationFrame(look);
  };
  let frame = requestAnimationFrame(look);
  return () => cancelAnimationFrame(frame);
}
