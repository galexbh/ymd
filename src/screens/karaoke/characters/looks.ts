import { useMemo, useState } from "react";
import type { CharacterData, GalleryState } from "../../../ipc/types";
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
  const here = useCharacters((st) => st.performers.find((one) => one.id === id));
  const small = useCharacters((st) => st.gallery?.find((one) => one.character.id === id)?.small);
  const data = useCharacters(
    (st) => st.gallery?.find((one) => one.character.id === id)?.character.data,
  );
  return useMemo(() => {
    if (here && from === "here") return { data: here.data, drawing: here.drawing };
    return small && data ? { data, drawing: () => Promise.resolve(small), small: true } : null;
  }, [here, small, data, from]);
}

/** Where a character is. One whose drawing can't be read has to be downloaded again. */
export const useWhere = (id: string): GalleryState =>
  useCharacters((st) => {
    if (st.damaged.includes(id)) return "new";
    return st.gallery?.find((one) => one.character.id === id)?.state ?? "here";
  });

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
