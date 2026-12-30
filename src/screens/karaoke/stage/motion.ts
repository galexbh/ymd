// How things get from one place to another on the stage. Everything goes from 0 to 1.

export const clamp = (value: number, low = 0, high = 1) => Math.min(high, Math.max(low, value));

export const mix = (from: number, to: number, share: number) => from + (to - from) * share;

/** Fast at first, and it stops little by little. */
export const ease = (share: number) => 1 - (1 - clamp(share)) ** 3;

/** The same, but it goes a little too far and comes back, as paper does. */
export function spring(share: number): number {
  const left = clamp(share) - 1;
  return 1 + 2.25 * left ** 3 + 1.25 * left ** 2;
}

/** One step closer, without going past it. */
export const toward = (value: number, target: number, step: number) =>
  value < target ? Math.min(target, value + step) : Math.max(target, value - step);
