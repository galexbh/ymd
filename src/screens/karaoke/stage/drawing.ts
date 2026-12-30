// The paper of a character on a canvas: its pieces, and the face, that ymd draws.
import type { Character, Piece, Point } from "./characters";
import { fitOf } from "./extent";
import type { Pose } from "./gestures";
import { clamp } from "./motion";
import { assemble, type Placed } from "./skeleton";

type Canvas = CanvasRenderingContext2D;

/** The picture of a character at the size it is seen. */
export interface Sheet {
  image: CanvasImageSource;
  /** how many of its pixels there are for each one of the original */
  scale: number;
}

const FULL_TURN = 2 * Math.PI;
const radians = (degrees: number) => (degrees * Math.PI) / 180;

/** A smaller copy, for who is seen small: it takes less memory and looks better. */
export function shrink(image: HTMLImageElement, scale: number): Sheet {
  if (scale >= 0.8) return { image, scale: 1 };
  const small = document.createElement("canvas");
  small.width = Math.ceil(image.naturalWidth * scale);
  small.height = Math.ceil(image.naturalHeight * scale);
  const x = small.getContext("2d");
  if (!x) return { image, scale: 1 };
  x.imageSmoothingQuality = "high";
  x.scale(scale, scale);
  x.drawImage(image, 0, 0);
  return { image: small, scale };
}

/** What a unit of a character measures on the screen, in a place for somebody this tall. */
const unitOf = (who: Character, height: number) => (height / who.tall) * fitOf(who);

/** Pixels of the screen that a pixel of the picture takes in that place. */
export const sizeOf = (who: Character, height: number) =>
  unitOf(who, height) * who.pieces.torso.scale;

/** A character with its feet at a place, as tall as asked if it is not too big for it. */
export function drawCharacter(
  x: Canvas,
  sheet: Sheet,
  who: Character,
  pose: Pose,
  feet: Point,
  height: number,
  shadow: string,
) {
  const unit = unitOf(who, height);
  x.save();
  x.translate(feet.x, feet.y);
  x.scale(unit, unit);
  x.save();
  x.globalAlpha *= 0.34 * clamp(1 + pose.y / 60, 0.5, 1);
  x.fillStyle = shadow;
  x.beginPath();
  x.ellipse(pose.x * 0.4, 4, 190, 24, 0, 0, FULL_TURN);
  x.fill();
  x.restore();
  for (const placed of assemble(who, pose)) {
    drawPiece(x, sheet, who.pieces[placed.piece], placed);
    if (placed.piece === "head") drawFace(x, who, pose, placed);
  }
  x.restore();
}

/** Only the head, in the middle of a square. */
export function drawPortrait(x: Canvas, sheet: Sheet, who: Character, pose: Pose, side: number) {
  const { head } = who.pieces;
  const unit = (side * 0.94) / (Math.max(head.w, head.h) * head.scale);
  const middle = { x: head.w / 2 - head.pivot.x, y: head.h / 2 - head.pivot.y };
  const neck: Placed = {
    piece: "head",
    x: side / 2 / unit - middle.x * head.scale,
    y: side / 2 / unit - middle.y * head.scale,
    turn: 0,
  };
  x.save();
  x.scale(unit, unit);
  drawPiece(x, sheet, head, neck);
  drawFace(x, who, pose, neck);
  x.restore();
}

function drawPiece(x: Canvas, { image, scale }: Sheet, piece: Piece, at: Placed) {
  x.save();
  x.translate(at.x, at.y);
  x.rotate(radians(at.turn));
  x.scale(piece.flip ? -piece.scale : piece.scale, piece.scale);
  x.drawImage(
    image,
    piece.x * scale,
    piece.y * scale,
    piece.w * scale,
    piece.h * scale,
    -piece.pivot.x,
    -piece.pivot.y,
    piece.w,
    piece.h,
  );
  x.restore();
}

function drawFace(x: Canvas, { face }: Character, pose: Pose, neck: Placed) {
  x.save();
  x.translate(neck.x, neck.y);
  x.rotate(radians(neck.turn));
  x.scale(face.scale, face.scale);
  x.lineCap = x.lineJoin = "round";
  face.eyes.forEach((eye, i) => {
    x.save();
    x.translate(eye.x, eye.y);
    // The one that is farther is a bit narrower.
    drawEye(x, face, pose, face.eye.w * (i ? 0.92 : 1));
    drawBrow(x, face, pose, face.eye.w * (i ? 0.92 : 1), i ? 1 : -1);
    x.restore();
  });
  x.translate(face.mouth.x, face.mouth.y);
  drawMouth(x, face, pose);
  x.restore();
}

type Face = Character["face"];

/** A line with a curve. */
function curve(x: Canvas, from: Point, by: Point, to: Point) {
  x.beginPath();
  x.moveTo(from.x, from.y);
  x.quadraticCurveTo(by.x, by.y, to.x, to.y);
  x.stroke();
}

function oval(x: Canvas, fill: string, at: Point, w: number, h: number) {
  x.fillStyle = fill;
  x.beginPath();
  x.ellipse(at.x, at.y, w, h, 0, 0, FULL_TURN);
  x.fill();
}

function drawEye(x: Canvas, face: Face, { joy, eyes }: Pose, w: number) {
  x.strokeStyle = face.ink;
  if (joy > 0.5 || eyes < 0.14) {
    // Closed: up with joy, and down in a blink.
    const way = joy > 0.5 ? -1 : 1;
    x.lineWidth = 7.5;
    curve(x, { x: -w, y: -3 * way }, { x: 0, y: 15 * way }, { x: w, y: -3 * way });
    return;
  }
  const { h } = face.eye;
  const open = h * eyes;
  oval(x, face.white, { x: 0, y: 1 }, w * 1.08, open * 1.02);
  x.save();
  x.clip();
  oval(x, face.iris, { x: 2, y: 1 }, w * 0.8, h * 0.94);
  oval(x, face.ink, { x: 2, y: 0 }, w * 0.5, h * 0.66);
  oval(x, face.white, { x: 6, y: -h * 0.36 }, w * 0.27, w * 0.27);
  x.restore();
  x.strokeStyle = face.ink;
  x.lineWidth = 7;
  const lid = { x: -w * 0.1, y: -open * 1.38 };
  curve(x, { x: -w * 1.18, y: -open * 0.42 }, lid, { x: w * 1.16, y: -open * 0.5 });
}

function drawBrow(x: Canvas, face: Face, { brow }: Pose, w: number, side: number) {
  const y = -face.eye.h - 13 - brow * 9;
  const tilt = side * 2;
  x.strokeStyle = face.brow;
  x.lineWidth = 6;
  curve(x, { x: -w * 0.9, y: y - tilt }, { x: 0, y: y - 6 }, { x: w * 0.9, y: y + tilt });
}

/** Under this it is only a line. */
const SHUT = 0.07;

function drawMouth(x: Canvas, face: Face, { mouth, wide, joy }: Pose) {
  if (mouth < SHUT) {
    x.strokeStyle = face.lips;
    x.lineWidth = 6;
    curve(x, { x: -14, y: -2 }, { x: 1, y: 9 + joy * 4 }, { x: 16, y: -3 });
    return;
  }
  const w = 13 + 13 * mouth + 5 * wide * mouth + 5 * joy;
  const h = 6 + 27 * mouth;
  x.fillStyle = face.lips;
  x.beginPath();
  x.moveTo(-w, -h * 0.34);
  x.quadraticCurveTo(0, -h * 0.62, w, -h * 0.34);
  x.quadraticCurveTo(w * 1.02, h * 0.72, 0, h * 0.86);
  x.quadraticCurveTo(-w * 1.02, h * 0.72, -w, -h * 0.34);
  x.closePath();
  x.fill();
  x.save();
  x.clip();
  oval(x, face.tongue, { x: 1, y: h * 0.84 }, w * 0.72, h * 0.5);
  if (mouth > 0.3) {
    x.fillStyle = face.white;
    x.fillRect(-w * 0.72, -h * 0.66, w * 1.44, h * 0.3);
  }
  x.restore();
}
