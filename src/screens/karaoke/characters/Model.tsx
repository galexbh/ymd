import { useEffect, useRef } from "react";
import type { CharacterData } from "../../../ipc/types";
import { picture } from "../stage/pictures";
import { Posing, partOf } from "./posing";
import s from "./characters.module.css";

/** A character, whole, on its bit of stage. Whoever shows it says who it is. */
export function Model({
  data,
  drawing,
  small = false,
  looked,
}: {
  data: CharacterData;
  /** the address of its drawing, once it is here; it has to be the same function */
  drawing: () => Promise<string>;
  /** it is the picture of the gallery */
  small?: boolean;
  /** somebody looks at it closely */
  looked: boolean;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const posing = useRef<Posing | null>(null);
  const now = useRef(looked);

  useEffect(() => {
    const el = canvas.current;
    const x = el?.getContext("2d");
    if (!el || !x) return;
    // There can be hundreds: only the ones that are in sight take memory.
    let attempt = 0;
    const leave = () => {
      attempt++;
      posing.current?.close();
      posing.current = null;
      el.width = el.height = 0;
      delete el.dataset.drawn;
    };
    const come = async () => {
      const at = ++attempt;
      const image = await picture(await drawing());
      if (at !== attempt) return;
      const part = small ? partOf(data, image.naturalWidth) : 1;
      const shadow = getComputedStyle(el).getPropertyValue("--sing-ground").trim();
      const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
      const made = new Posing(el, x, data, image, part, shadow, still);
      posing.current = made;
      made.fit();
      el.dataset.drawn = "";
      made.look(now.current);
    };
    const sight = new IntersectionObserver((seen) => {
      if (!seen[seen.length - 1].isIntersecting) leave();
      // One that can't be read is said by whoever shows it.
      else if (!posing.current) come().catch(() => {});
    });
    const sizes = new ResizeObserver(() => posing.current?.fit());
    sight.observe(el);
    sizes.observe(el);
    return () => {
      sight.disconnect();
      sizes.disconnect();
      leave();
    };
  }, [data, drawing, small]);

  useEffect(() => {
    now.current = looked;
    posing.current?.look(looked);
  }, [looked]);

  return <canvas ref={canvas} className={s.model} aria-hidden="true" />;
}
