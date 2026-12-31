// Who goes where on the stage. The notes have a place of their own at the right of who sings, so
// nobody is ever over them: when there is little room, it is the character that shrinks.

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Where somebody stands: the middle of their feet, and how tall they are. */
export interface Spot {
  x: number;
  y: number;
  h: number;
}

export interface Layout {
  w: number;
  h: number;
  /** the frame of the theater: what hangs above, the floor, and the curtain at each side */
  valance: number;
  floor: number;
  side: number;
  /** the paper with the notes */
  notes: Box;
  /** who sings, and the same one in front of the curtain or at the end */
  lead: Spot;
  winner: Spot;
  /** those who wait their turn, and those who did not win */
  waiting: Spot[];
  others: Spot[];
  /** the cover of the song, and where it is at the end; null when there is no room */
  poster: Box | null;
  posterAtEnd: Box | null;
}

/** How far a character that sings gets from the middle of its feet, for how tall it is. */
export const REACH = { left: 0.36, right: 0.25 };
/** In less than this nothing would be seen of a theater. */
const LEAST = 40;
export const isSeen = ({ w, h }: Layout) => w >= LEAST && h >= LEAST;
/** From this height on there is room for something under the notes. */
const ROOMY = 330;

const spots = (xs: number[], y: number, h: number): Spot[] => xs.map((x) => ({ x, y, h }));

/** Where those who are even at the end stand, all as big as each other, and the others behind. */
export interface Even {
  front: Spot[];
  behind: Spot[];
}

/** By how many are even, in parts of the width: the results take the other half. */
const EVEN: Record<number, [front: number[], behind: number[]]> = {
  2: [
    [0.135, 0.33],
    [0.2325, 0.43],
  ],
  3: [[0.095, 0.245, 0.395], [0.17]],
  4: [[0.08, 0.193, 0.306, 0.419], []],
};

export function evenIn({ w, lead }: Layout, count: number): Even {
  const [front, behind] = EVEN[count] ?? EVEN[4];
  // Each one fits before the next.
  const h = Math.min(lead.h, ((front[1] - front[0]) * w) / (REACH.left + REACH.right));
  const row = (xs: number[], y: number, h: number) => xs.map((x) => ({ x: x * w, y, h }));
  return { front: row(front, lead.y, h), behind: row(behind, lead.y - 10, h * 0.62) };
}

/** A smaller stage, for one character and nothing else. */
export function aloneIn(w: number, h: number): Layout {
  const whole = layoutOf(w, h, 0);
  const tall = Math.min(h * 0.72, w / 2 / REACH.left);
  const lead = { x: w / 2, y: whole.lead.y, h: tall };
  return { ...whole, lead, winner: lead, poster: null, posterAtEnd: null };
}

export function layoutOf(w: number, h: number, waiting: number): Layout {
  const valance = Math.min(46, h * 0.1);
  const floor = Math.min(96, h * 0.22);
  const side = Math.min(92, w * 0.075);
  const ground = h - floor * 0.5;
  const roomy = h >= ROOMY;

  const top = valance + h * 0.05;
  const notes = { x: w * 0.335, y: top, w: w * 0.59, h: roomy ? h * 0.485 : h - top - 12 };

  // A column of 30 %, and what sticks out of who sings has to be in it.
  const tall = Math.min(h * 0.75, (w * 0.3) / (REACH.left + REACH.right));
  // With everybody at the sides of who sings, the third one needs some room.
  const crowd = waiting > 2;
  const at = crowd && !roomy ? 0.16 : 0.185;
  const lead = { x: Math.max(w * at, REACH.left * tall), y: ground, h: tall };
  const winner = { ...lead, x: w * 0.205 };

  const under = [[0.6], [0.55, 0.74], [0.52, 0.68, 0.84]][waiting - 1] ?? [];
  const beside = [0.3, 0.085, 0.244].slice(0, waiting);
  const cast = roomy
    ? spots(
        under.map((x) => x * w),
        ground + floor * 0.15,
        Math.min(h * 0.31, h - floor * 0.35 - (notes.y + notes.h) - 6),
      )
    : spots(
        beside.map((x) => x * w),
        ground - floor * 0.12,
        tall * 0.45,
      );
  const others = spots(
    (crowd ? [0.3, 0.065, 0.39] : [0.335, 0.075]).slice(0, waiting).map((x) => x * w),
    ground - 10,
    tall * (crowd ? 0.55 : 0.67),
  );
  const size = Math.min(104, h * 0.23);
  const poster = (x: number): Box | null =>
    roomy ? { x: x * w - size / 2, y: ground - size + 6, w: size, h: size } : null;
  return {
    ...{ w, h, valance, floor, side, notes, lead, winner, others },
    waiting: cast,
    poster: poster(0.365),
    posterAtEnd: crowd ? null : poster(0.46),
  };
}
