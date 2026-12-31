import { useEffect, useRef, useState, type RefObject } from "react";
import { setFullScreen, useFullScreen } from "../../store/fullScreen";

/** How long the bar and the cursor stay when nobody touches anything. */
export const REST_MS = 3000;

/** What is over whoever has to answer has its own keys. */
const isAnswer = (el: EventTarget | null) =>
  !!(el as Element | null)?.closest?.("dialog, [role=dialog]");

/** While a song plays, all there is to press is in the bar or next to the lyrics. */
function isPressing(screen: HTMLElement | null): boolean {
  const focused = document.activeElement;
  return !!screen && focused !== screen && screen.contains(focused);
}

/** The song in the whole screen, for as long as it is sung: whoever leaves the song leaves it too.
 *
 * It `rests` when nobody touches anything and there is only the song to look at. While `stays` there
 * is something to press, and other `news` are something else to read in the bar. */
export function useWholeScreen(
  screen: RefObject<HTMLElement | null>,
  stays: boolean,
  news: string | null = null,
) {
  const whole = useFullScreen((st) => st.on);
  const [still, setStill] = useState(false);
  /** The last that was touched is the keyboard: whoever uses it has to see where they are. */
  const byKeys = useRef(true);
  const plays = whole && !stays;

  useEffect(
    () => () => {
      if (useFullScreen.getState().asked) setFullScreen(false);
    },
    [],
  );

  useEffect(() => {
    if (!plays) return;
    let timer: ReturnType<typeof setTimeout>;
    let at = "";
    const wake = () => {
      clearTimeout(timer);
      timer = setTimeout(rest, REST_MS);
      setStill(false);
    };
    const rest = () => {
      if (isPressing(screen.current)) {
        if (byKeys.current) return wake();
        // The mouse left it there, and the keys still have to work.
        screen.current?.focus({ preventScroll: true });
      }
      setStill(true);
    };
    const onMove = ({ screenX, screenY }: MouseEvent) => {
      // It can be the page that moves, under a mouse that is still.
      const to = `${screenX} ${screenY}`;
      if (to !== at) wake();
      at = to;
    };
    const onPress = () => {
      byKeys.current = false;
      wake();
    };
    const onKey = () => {
      byKeys.current = true;
      wake();
    };
    const onFocus = () => {
      if (isPressing(screen.current)) wake();
    };
    wake();
    window.addEventListener("mousemove", onMove);
    window.addEventListener("pointerdown", onPress);
    window.addEventListener("keydown", onKey);
    window.addEventListener("focusin", onFocus);
    return () => {
      clearTimeout(timer);
      setStill(false);
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("pointerdown", onPress);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("focusin", onFocus);
    };
  }, [plays, news, screen]);

  const toggle = () => {
    const goes = !useFullScreen.getState().asked;
    setFullScreen(goes);
    // What was pressed to get there would keep the bar in sight.
    if (goes && !stays && isPressing(screen.current)) {
      screen.current?.focus({ preventScroll: true });
    }
  };

  /** Whether a key was for the screen. The rest are of the song. */
  const takes = (e: KeyboardEvent): boolean => {
    if (isAnswer(e.target)) return false;
    const toggles = e.key === "F11" || e.key.toLowerCase() === "f";
    // One that is held down does one thing: after leaving the screen, it does not leave the song.
    const leaves = e.key === "Escape" && (e.repeat || useFullScreen.getState().asked);
    if (!toggles && !leaves) return false;
    e.preventDefault();
    if (e.repeat) return true;
    if (toggles) toggle();
    else setFullScreen(false);
    return true;
  };

  return { whole, rests: plays && still, toggle, takes };
}
