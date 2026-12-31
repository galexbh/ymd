import { useEffect, useRef } from "react";
import type { Performer } from "./characters";
import { drawPortrait, shrink } from "./drawing";
import { REST } from "./gestures";
import { drawingOf } from "./pictures";

/** The head of a character. Whoever shows it says who it is. */
export function Portrait({ character, size }: { character: Performer; size: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const el = canvas.current;
    const x = el?.getContext("2d");
    if (!el || !x) return;
    let gone = false;
    drawingOf(character).then(
      (image) => {
        if (gone) return;
        const dense = window.devicePixelRatio || 1;
        el.width = el.height = Math.round(size * dense);
        const { data } = character;
        const { w, h } = data.pieces.head;
        const sheet = shrink(image, (size * dense) / Math.max(w, h));
        x.scale(dense, dense);
        drawPortrait(x, sheet, data, REST, size);
      },
      () => {},
    );
    return () => {
      gone = true;
    };
  }, [character, size]);
  return <canvas ref={canvas} style={{ width: size, height: size }} aria-hidden="true" />;
}
