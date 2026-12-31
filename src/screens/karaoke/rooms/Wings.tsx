import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import drape from "../../../assets/stage/drape.webp";
import props from "../../../assets/stage/props.webp";
import sky from "../../../assets/stage/sky.webp";
import { useCharacters, type Performer } from "../../../store/characters";
import { cx } from "../../../ui";
import { inksOf } from "../stage/painter";
import { drawingOf, picture } from "../stage/pictures";
import type { Art } from "../stage/scenery";
import { WingsPainter, type WingsInks } from "./paint";
import { planOf, type Plan, type Scene } from "./plan";
import s from "./wings.module.css";

export { QUIET } from "./plan";
export type { Plan, Scene } from "./plan";

/** In less than this nothing would be seen. */
const LEAST = 40;
/** The usual size of the letters of the page. */
const LETTERS = 16;

const loadArt = async (): Promise<Art> => {
  const [one, two, three] = await Promise.all([props, sky, drape].map(picture));
  return { props: one, sky: two, drape: three };
};

const wingsInks = (canvas: HTMLElement): WingsInks => {
  const style = getComputedStyle(canvas);
  const ink = (name: string) => style.getPropertyValue(name).trim();
  return {
    ...inksOf(canvas),
    coral: ink("--sing-progress"),
    rose: ink("--sing-right"),
    plum: ink("--sing-track"),
  };
};

/** The theater of paper of a room. It is for the eyes: whoever uses it says the same in text, in the
 * room itself or among its children, that go in its grid. */
export function Wings({
  scene,
  ticket = false,
  className,
  children,
}: {
  scene: Scene;
  /** there is something to press under the door */
  ticket?: boolean;
  className?: string;
  children?: (plan: Plan) => ReactNode;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const painter = useRef<WingsPainter | null>(null);
  const [size, setSize] = useState<{ w: number; h: number; letters: number } | null>(null);
  const [art, setArt] = useState<Art | null>(null);
  const [drawings] = useState(() => new Map<Performer, HTMLImageElement>());
  /** how many of them are here; null until those of the first picture are */
  const [drawn, setDrawn] = useState<number | null>(null);
  /** what the last picture was made with: with another one, there is no way in between */
  const before = useRef<unknown[]>([]);

  useLayoutEffect(() => {
    const el = canvas.current;
    if (!el) return;
    const fit = () => {
      const letters = parseFloat(getComputedStyle(document.documentElement).fontSize) / LETTERS;
      setSize({ w: el.clientWidth, h: el.clientHeight, letters: letters || 1 });
    };
    fit();
    const sizes = new ResizeObserver(fit);
    sizes.observe(el);
    return () => sizes.disconnect();
  }, []);

  useEffect(() => {
    void useCharacters.getState().load();
    if (!canvas.current?.getContext("2d")) return;
    let gone = false;
    loadArt().then(
      (all) => gone || setArt(all),
      // It comes with ymd. Without it, what matters is in text.
      () => {},
    );
    return () => {
      gone = true;
    };
  }, []);

  const { caller, outside } = scene;
  const cast = [...scene.people.map((one) => one.who), caller, outside.who].filter((who) => !!who);
  const who = cast.map((one) => `${one.id} ${one.version}`).join();
  const actors = useRef(cast);
  useEffect(() => void (actors.current = cast));
  useEffect(() => {
    if (!art) return;
    let gone = false;
    const missing = [...new Set(actors.current)].filter((one) => !drawings.has(one));
    Promise.all(
      missing.map((one) =>
        drawingOf(one).then(
          (image) => void drawings.set(one, image),
          // One that can't be read gives way to one of ymd, and that is another scene.
          () => {},
        ),
      ),
    ).then(() => gone || setDrawn(drawings.size));
    return () => {
      gone = true;
    };
  }, [art, drawings, who]);

  useEffect(() => {
    const el = canvas.current;
    if (!el || !art) return;
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const made = new WingsPainter(el, art, drawings, wingsInks(el), still);
    painter.current = made;
    return () => {
      made.close();
      painter.current = null;
    };
  }, [art, drawings]);

  const plan = size && planOf(size.w, size.h, scene.people.length, ticket, size.letters);
  useEffect(() => {
    if (!plan || !painter.current || drawn === null || plan.w < LEAST || plan.h < LEAST) return;
    const now = [painter.current, plan.w, plan.h];
    const atOnce = now.some((one, i) => one !== before.current[i]);
    before.current = now;
    painter.current.show(scene, plan, atOnce);
  });

  const style = plan
    ? ({
        "--opening": `${plan.opening}px`,
        "--column": `${plan.column}px`,
        "--slots": plan.slots,
      } as CSSProperties)
    : undefined;
  return (
    <div className={cx(s.wings, className)} style={style} data-testid="wings">
      <canvas ref={canvas} className={s.scene} aria-hidden="true" />
      {plan && children?.(plan)}
    </div>
  );
}
