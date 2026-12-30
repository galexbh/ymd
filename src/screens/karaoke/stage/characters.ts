// Who can sing on the stage. A character is only a picture with its pieces and where each one joins
// the others: it has no code, moves like all of them and gives no advantage. More can come from
// somewhere else with the same data.
import amate from "../../../assets/stage/amate.json";
import amatePicture from "../../../assets/stage/amate.webp";
import kiri from "../../../assets/stage/kiri.json";
import kiriPicture from "../../../assets/stage/kiri.webp";

export interface Point {
  x: number;
  y: number;
}

export type PieceName = "head" | "torso" | "armL" | "foreL" | "armR" | "foreR" | "legL" | "legR";

/** A piece in the picture. */
export interface Piece {
  x: number;
  y: number;
  w: number;
  h: number;
  /** what a pixel of the picture measures in the character */
  scale: number;
  /** where it joins the body, from the corner of the piece */
  pivot: Point;
  /** seen in a mirror: the same drawing can be on both sides */
  flip?: boolean;
}

/** Facing the right, with its feet at the origin. `L` is the free side, and `R` has the microphone.
 * What measures something is in units of its own: it is `tall` of them. */
export interface Character {
  name: string;
  tall: number;
  pieces: Record<PieceName, Piece>;
  /** from the hip */
  joints: Record<"neck" | "shoulderL" | "shoulderR" | "hipL" | "hipR", Point>;
  /** from the shoulder to the elbow, and from the hip to the floor */
  arm: number;
  leg: number;
  /** the microphone, from the elbow */
  mic: Point;
  /** ymd draws the eyes and the mouth, from the neck */
  face: {
    scale: number;
    eyes: Point[];
    mouth: Point;
    eye: { w: number; h: number };
    ink: string;
    white: string;
    iris: string;
    brow: string;
    lips: string;
    tongue: string;
  };
}

export interface Included {
  id: string;
  picture: string;
  data: Character;
}

export const CHARACTERS: Included[] = [
  { id: "kiri", picture: kiriPicture, data: kiri },
  { id: "amate", picture: amatePicture, data: amate },
];

/** The one that somebody chose. Without a choice, or if it is no longer there, those who sing
 * together don't look alike. */
export const characterOf = (id: string | null | undefined, seat: number): Included =>
  CHARACTERS.find((one) => one.id === id) ?? CHARACTERS[seat % CHARACTERS.length];
