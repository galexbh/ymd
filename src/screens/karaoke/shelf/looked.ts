import { useState } from "react";

/** Whether somebody is over something, or has the keyboard in it. */
export function useLooked() {
  const [over, setOver] = useState(false);
  const [inside, setInside] = useState(false);
  const watch = {
    onPointerEnter: () => setOver(true),
    onPointerLeave: () => setOver(false),
    onFocus: () => setInside(true),
    onBlur: () => setInside(false),
  };
  return [over || inside, watch] as const;
}
