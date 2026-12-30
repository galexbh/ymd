// Whether this computer can draw the stage without the song looking stuck.

/** Fewer frames a second than these are few. */
const ENOUGH = 40;
/** And this long with few of them is too much. */
const SECONDS = 3;
/** Nobody was looking: a frame this late says nothing of the computer. */
const AWAY_MS = 500;

export class Pace {
  private since: number | null = null;
  private last = 0;
  private frames = 0;
  private slow = 0;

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
    this.slow = (this.frames * 1000) / went < ENOUGH ? this.slow + 1 : 0;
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
