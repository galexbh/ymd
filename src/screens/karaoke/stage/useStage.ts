import { useEffect, useState } from "react";
import { useSinging } from "../../../store/singing";

/** What there is around the notes. */
export type Around = "whole" | "plain" | "none";
/** What a computer that can't keep up leaves aside. */
const LESS: Record<Around, Around> = { whole: "plain", plain: "none", none: "none" };
/** How long it is told. */
const LESS_MS = 8000;

/** What there is around the notes, whether it has just been made smaller, and what makes it so. It
 * only gets smaller: the next song looks again at what this computer can do. */
export function useStage(): [Around, boolean, () => void] {
  const [stage, setStage] = useState<Around>(() =>
    useSinging.getState().stage ? "whole" : "none",
  );
  const [saving, setSaving] = useState(false);
  const saveFrames = () => {
    setStage((now) => LESS[now]);
    setSaving(true);
  };
  useEffect(() => {
    if (!saving) return;
    const timer = setTimeout(() => setSaving(false), LESS_MS);
    return () => clearTimeout(timer);
  }, [saving, stage]);
  return [stage, saving, saveFrames];
}
