// A stage as it is, in small: put together by the same code that puts together the large one. While
// somebody looks at it, it blooms.
import { useEffect, useRef, useState } from "react";
import type { Art } from "../../../store/venues";
import { layoutOf } from "../stage/layout";
import { inksOf } from "../stage/painter";
import { Scenery } from "../stage/scenery";
import { Show } from "../stage/show";
import { BLOOM_AT, LIGHTS_AT, type Streak } from "../stage/streak";
import s from "./venues.module.css";

/** It is put together at this width, and seen smaller. */
const WIDTH = 760;
/** In less than this nothing would be seen. */
const LEAST = 24;
/** It goes on for so long, and then it is still again. */
const SHOW_S = 4.5;
const SILENCE = { ms: 0, voice: 0, pitch: 0 };

const went = (count: number): Streak => ({ count, line: null, verdict: null });

export function VenuePicture({
  art,
  looked = false,
}: {
  /** its pieces; it has to be the same function */
  art: () => Promise<Art>;
  looked?: boolean;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [scenery, setScenery] = useState<Scenery | null>(null);
  useEffect(() => {
    const el = canvas.current;
    if (!el?.getContext("2d")) return;
    // There can be hundreds: only the ones that are in sight are asked for and take memory.
    let attempt = 0;
    const leave = () => {
      attempt++;
      el.width = el.height = 0;
      delete el.dataset.drawn;
      setScenery(null);
    };
    const come = async () => {
      const at = ++attempt;
      const pieces = await art();
      const { width, height } = el.getBoundingClientRect();
      if (at !== attempt || height < LEAST) return;
      const dense = (width * (window.devicePixelRatio || 1)) / WIDTH;
      el.width = Math.round(WIDTH * dense);
      el.height = Math.round((el.width * height) / width);
      const layout = layoutOf(WIDTH, (WIDTH * height) / width, 0);
      setScenery(new Scenery(pieces, inksOf(el), { ...layout, poster: null }, dense));
      el.dataset.drawn = "";
    };
    let inSight = false;
    const sight = new IntersectionObserver((seen) => {
      const now = seen[seen.length - 1].isIntersecting;
      if (now === inSight) return;
      inSight = now;
      if (!now) leave();
      // One that can't be read is said by whoever shows it.
      else come().catch(() => {});
    });
    sight.observe(el);
    return () => {
      sight.disconnect();
      leave();
    };
  }, [art]);
  useEffect(() => {
    const el = canvas.current;
    const x = el?.getContext("2d");
    if (!el || !x || !scenery) return;
    const dense = el.width / WIDTH;
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const show = new Show(0, still);
    show.go({ at: "song", who: 0 });
    show.went(went(looked ? BLOOM_AT : LIGHTS_AT));
    show.curtain = 0;
    show.lights = 1;
    const paint = (seconds: number) => {
      x.setTransform(dense, 0, 0, dense, 0, 0);
      scenery.behind(x, show, seconds);
      scenery.front(x, show);
    };
    paint(0);
    if (!looked || still) return;
    let frame = 0;
    let [before, all] = [0, 0];
    const next = (now: number) => {
      const seconds = before ? Math.min(0.05, (now - before) / 1000) : 0;
      before = now;
      all += seconds;
      show.step(seconds, SILENCE);
      paint(all);
      if (all < SHOW_S) frame = requestAnimationFrame(next);
    };
    frame = requestAnimationFrame(next);
    return () => cancelAnimationFrame(frame);
  }, [scenery, looked]);
  return <canvas ref={canvas} className={s.picture} aria-hidden="true" />;
}
