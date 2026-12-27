import { useEffect, useState } from "react";
import { api, toCommandError } from "../../ipc/commands";
import type { CommandError, SeparationOptions } from "../../ipc/types";
import { depById, useDeps } from "../../store/deps";

/** What there is to choose from for a file, while it is of use. It is asked for again when the
 * separator changes. */
export function useSeparationOptions(itemId: number, wanted: boolean) {
  const separator = useDeps((st) => depById(st.report, "separator"));
  const [options, setOptions] = useState<SeparationOptions | null>(null);
  const [error, setError] = useState<CommandError | null>(null);
  useEffect(() => {
    if (!wanted) return;
    let alive = true;
    const ask = async () => {
      try {
        const found = await api.separationOptions(itemId);
        if (!alive) return;
        setOptions(found);
        setError(null);
      } catch (e) {
        if (alive) setError(toCommandError(e));
      }
    };
    void ask();
    return () => {
      alive = false;
    };
  }, [itemId, wanted, separator]);
  return { options, error };
}
