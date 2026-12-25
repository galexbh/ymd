// The ymd mark ("Fichas"): three filed cards, the front one with a download arrow cut out of it.
// Single source of the brand. `scripts/brand.mjs` draws every other brand file from here, and
// `Logo.tsx` renders it in the app: after a change, run `node scripts/brand.mjs`.

/** A rounded box as a closed subpath. */
const box = (x: number, y: number, w: number, h: number, r: number) =>
  `M${x + r} ${y}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}` +
  `h${2 * r - w}a${r} ${r} 0 0 1 ${-r} ${-r}v${2 * r - h}a${r} ${r} 0 0 1 ${r} ${-r}z`;

/** The arrow of the 64 grid, on its own: the app icon paints it instead of cutting it out. */
export const ARROW_64 =
  "M29.5 30h5a2 2 0 0 1 2 2v7H44a1.5 1.5 0 0 1 1.08 2.54l-12 12.5a1.5 1.5 0 0 1-2.16 0l-12-12.5" +
  "A1.5 1.5 0 0 1 20 39h7.5v-7a2 2 0 0 1 2-2z";

export type MarkGrid = 16 | 24 | 64;

/**
 * One path per grid, to fill with `evenodd` so the arrow reads as a hole. 16 and 24 are their own
 * drawings, with every straight edge on a whole pixel; anything larger uses the 64 master.
 */
export const MARK: Record<MarkGrid, string> = {
  64: box(18, 5, 28, 5, 2.5) + box(12, 14, 40, 6, 3) + box(6, 24, 52, 35, 8) + ARROW_64,
  24:
    box(8, 3, 8, 1, 0.5) + box(6, 5, 12, 2, 1) + box(3, 8, 18, 13, 3) + "M10 11h4v3h3l-5 5-5-5h3z",
  16: box(5, 2, 6, 1, 0.5) + box(4, 4, 8, 1, 0.5) + box(2, 6, 12, 8, 2) + "M7 7h2v3h2l-3 3-3-3h2z",
};

export const gridFor = (size: number): MarkGrid => (size <= 16 ? 16 : size <= 24 ? 24 : 64);

/** The "ymd" wordmark, drawn to sit 84 units to the right of the 64 mark (176 × 64 lockup). */
export const WORD =
  "M0.85 20H7.15L11 33.2L14.85 20H21.15L10.07 58H3.76L7.85 44ZM26 20H32V44H26ZM26 29A10 10 0 0 1 46 29V44H40V29A4 4 0 0 0 32 29V44H26ZM40 29A10 10 0 0 1 60 29V44H54V29A4 4 0 0 0 46 29V44H40ZM65 32A13 13 0 1 1 91 32A13 13 0 1 1 65 32ZM71 32A7 7 0 1 0 85 32A7 7 0 1 0 71 32ZM85 8H91V44H85Z";
