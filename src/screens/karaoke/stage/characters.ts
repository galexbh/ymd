// Who acts for each one of those who sing. A character is only a drawing with its pieces and where
// each one joins the others: it has no code, moves like all of them and gives no advantage. Which
// ones there are is in `store/characters.ts`.
import { useEffect, useMemo } from "react";
import { INCLUDED, useCharacters, type Performer } from "../../../store/characters";

export type {
  CharacterData as Character,
  CharacterPiece as PieceName,
  PieceData as Piece,
  Point,
} from "../../../ipc/types";
export type { Performer } from "../../../store/characters";

/** The one that each of those who sing together chose. Without a choice, or if it is no longer there,
 * they have the one of ymd that fewer of them have. */
export function castOf(
  ids: (string | null | undefined)[],
  performers: Performer[] = useCharacters.getState().performers,
): Performer[] {
  const cast = ids.map((id) => performers.find((one) => one.id === id));
  const seen = (who: Performer) => cast.filter((one) => one === who).length;
  cast.forEach((one, seat) => {
    if (!one) cast[seat] = INCLUDED.reduce((few, who) => (seen(who) < seen(few) ? who : few));
  });
  return cast.map((one) => one ?? INCLUDED[0]);
}

/** The same, for as long as somebody looks: one that is removed gives way to one of ymd. */
export function useCast(ids: (string | null | undefined)[]): Performer[] {
  const performers = useCharacters((st) => st.performers);
  useEffect(() => void useCharacters.getState().load(), []);
  return useMemo(() => castOf(ids, performers), [ids, performers]);
}
