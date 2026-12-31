import { useEffect, type RefObject } from "react";

/** When something comes in place of another one, what was pressed is gone: whoever uses the keyboard
 * goes on from here. */
export function useArrival(ref: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const at = document.activeElement;
    if (!at || at === document.body) ref.current?.focus({ preventScroll: true });
  }, [ref]);
}
