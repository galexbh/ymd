import { useMemo, useRef, useState } from "react";
import { TRIED, type RoomMe } from "../../../../ipc/types";
import type { Performer } from "../../../../store/characters";
import { useSinging } from "../../../../store/singing";
import { useCast } from "../../stage/characters";

/** Whoever uses this computer, in the rooms: the one who sings first when they sing here. */
export function useMe() {
  const name = useSinging((st) => st.cast[0]);
  const character = useSinging((st) => st.characters[0]);
  const [who] = useCast(useMemo(() => [character], [character]));
  const field = useRef<HTMLInputElement>(null);
  const [asked, setAsked] = useState(false);
  return {
    name,
    who,
    field,
    /** nobody can be told who comes in */
    missing: asked && !name.trim(),
    /** Who comes in, which is remembered; null if they have no name yet, and then it is asked for. */
    ask: (): RoomMe | null => {
      if (!name.trim()) {
        setAsked(true);
        field.current?.focus();
        return null;
      }
      useSinging.getState().remember();
      return meOf(name, who);
    },
  };
}
export type Me = ReturnType<typeof useMe>;

/** The one of the folder that somebody is trying is only in this computer: the others see one of
 * ymd. */
const meOf = (name: string, { id, version }: Performer): RoomMe => ({
  name: name.trim(),
  character: id === TRIED ? null : { id, version },
});
