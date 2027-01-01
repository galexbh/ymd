import { useMemo } from "react";
import type { CharacterData } from "../../../ipc/types";
import { useCharacters } from "../../../store/characters";

export interface Drawing {
  data: CharacterData;
  drawing: () => Promise<string>;
  /** it is the picture of the gallery, and not the sheet itself */
  small?: boolean;
}

/** The drawing of a character: the one on this computer or, if it is not here or can't be read, the
 * one of the gallery. It only changes with the character. */
export function useDrawing(id: string, from: "here" | "gallery" = "here"): Drawing | null {
  const here = useCharacters((st) => st.usable.find((one) => one.id === id));
  const small = useCharacters((st) => st.gallery?.find(({ one }) => one.id === id)?.small);
  const data = useCharacters((st) => st.gallery?.find(({ one }) => one.id === id)?.one.data);
  return useMemo(() => {
    if (here && from === "here") return { data: here.data, drawing: here.drawing };
    return small && data ? { data, drawing: () => Promise.resolve(small), small: true } : null;
  }, [here, small, data, from]);
}
