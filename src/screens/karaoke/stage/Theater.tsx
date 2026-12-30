import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import drape from "../../../assets/stage/drape.webp";
import props from "../../../assets/stage/props.webp";
import sky from "../../../assets/stage/sky.webp";
import type { KaraokeNote, KaraokePulse } from "../../../ipc/types";
import type { Heard } from "../singer";
import { useCast } from "./characters";
import type { Box } from "./layout";
import { Pace, watch } from "./pace";
import { drawingOf, picture } from "./pictures";
import { Show, type Scene } from "./show";
import type { Streak } from "./streak";
import { Painter, type Pictures } from "./painter";
import s from "./stage.module.css";

const loadArt = async () => {
  const [one, two, three] = await Promise.all([props, sky, drape].map(picture));
  return { props: one, sky: two, drape: three };
};

const place = ({ x, y, w, h }: Box): CSSProperties => ({ left: x, top: y, width: w, height: h });

/** A theater of paper, with a character for each one who sings and the notes hanging in the middle.
 * It is for the eyes: what happens in it is said somewhere else. */
export function Theater({
  singer,
  notes,
  pulse,
  cast,
  scene,
  streak,
  cover,
  decor,
  alone = false,
  onSlow,
  children,
}: {
  singer: Heard;
  notes: KaraokeNote[];
  /** null until it is known, or if it can't be */
  pulse: KaraokePulse | null;
  /** the character of each one, in the order in which they sing; null if nobody chose it */
  cast: (string | null)[];
  scene: Scene;
  streak: Streak;
  /** the picture of the song */
  cover: string | null;
  /** false: only the characters */
  decor: boolean;
  /** a smaller one, for a character that is being tried: it has no notes */
  alone?: boolean;
  onSlow: () => void;
  /** the notes; they are not there when nobody sings */
  children?: ReactNode;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [box, setBox] = useState<Box | null>(null);
  const [show] = useState(
    () => new Show(cast.length, matchMedia("(prefers-reduced-motion: reduce)").matches),
  );
  const [pace] = useState(() => new Pace());
  useEffect(() => watch(pace), [pace]);
  const slow = useRef(onSlow);
  useEffect(() => void (slow.current = onSlow), [onSlow]);

  const { at, who } = scene;
  const record = scene.at === "results" && scene.record;
  useEffect(
    () => show.go(at === "results" ? { at, who, record } : { at, who }),
    [show, at, who, record],
  );
  useEffect(() => show.went(streak), [show, streak]);
  useEffect(() => {
    if (pulse) show.hear(pulse);
  }, [show, pulse]);

  const characters = useCast(cast);
  const [pictures, setPictures] = useState<Omit<Pictures, "cover"> | null>(null);
  useEffect(() => {
    if (!canvas.current?.getContext("2d")) return;
    let gone = false;
    const seats = characters.map(async (one) => ({
      data: one.data,
      image: await drawingOf(one),
    }));
    Promise.all([Promise.all(seats), decor ? loadArt() : null]).then(
      ([seats, art]) => gone || setPictures({ seats, art }),
      // One that can't be read gives way to one of ymd, and that is another cast.
      () => {},
    );
    return () => {
      gone = true;
    };
  }, [characters, decor]);
  const [poster, setPoster] = useState<HTMLImageElement | null>(null);
  useEffect(() => {
    if (!cover || !decor) return;
    let gone = false;
    // It can come from far away: nobody waits for it.
    picture(cover).then(
      (image) => gone || setPoster(image),
      () => {},
    );
    return () => {
      gone = true;
    };
  }, [cover, decor]);

  const painter = useRef<Painter | null>(null);
  useEffect(() => {
    const el = canvas.current;
    const x = el?.getContext("2d");
    if (!el || !x) return;
    const made = new Painter(el, x, singer, show, notes, pace, () => slow.current(), alone);
    painter.current = made;
    const fit = () => setBox(made.fit().notes);
    fit();
    const sizes = new ResizeObserver(fit);
    sizes.observe(el);
    return () => {
      sizes.disconnect();
      made.close();
      painter.current = null;
    };
  }, [singer, show, notes, pace, alone]);
  useEffect(() => {
    if (pictures) painter.current?.dress({ ...pictures, cover: poster });
  }, [pictures, poster, singer, show, notes, pace, alone]);

  return (
    <div className={s.theater} data-testid="stage" data-scene={at} data-decor={decor}>
      <canvas ref={canvas} className={s.canvas} aria-hidden="true" />
      {!alone && scene.at !== "turn" && scene.at !== "results" && (
        <div className={s.notes} style={box ? place(box) : undefined}>
          {children}
        </div>
      )}
    </div>
  );
}
