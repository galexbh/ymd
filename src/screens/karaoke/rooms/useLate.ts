import { useEffect, useState } from "react";

/** Whether it has been so for that long. */
export function useLate(is: boolean, ms: number): boolean {
  const [late, setLate] = useState(false);
  if (late && !is) setLate(false);
  useEffect(() => {
    if (!is) return;
    const timer = setTimeout(() => setLate(true), ms);
    return () => clearTimeout(timer);
  }, [is, ms]);
  return is && late;
}
