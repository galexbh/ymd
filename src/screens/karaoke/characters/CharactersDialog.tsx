// The window where each one chooses who acts for them.
import { useMemo } from "react";
import { ImageOff } from "lucide-react";
import { useTranslation } from "react-i18next";
import { api } from "../../../ipc/commands";
import { TRIED, type CharacterFault, type CharacterPiece } from "../../../ipc/types";
import { INCLUDED, useCharacters } from "../../../store/characters";
import { useSinging } from "../../../store/singing";
import { Icon } from "../../../ui";
import { Frame } from "../shelf/parts";
import type { Kind, PictureProps } from "../shelf/kind";
import { ShelfDialog } from "../shelf/ShelfDialog";
import { Trying } from "../shelf/Trying";
import { useCast } from "../stage/characters";
import { useDrawing } from "./looks";
import { Model } from "./Model";
import s from "../shelf/shelf.module.css";

const CAST = [TRIED];

const KIND: Kind = {
  name: "characters",
  use: useCharacters,
  included: INCLUDED.map(({ id, data }) => ({ id, name: () => data.name })),
  template: api.karaokeCharacterTemplate,
  send: api.karaokeCharacterSend,
  report: api.karaokeCharacterReport,
  Picture,
  Trying: ({ still }) => <Trying still={still} cast={CAST} />,
  fault: (t, trial) => {
    const fault = trial.fault as CharacterFault;
    const piece = t(`karaoke.characters.piece.${(trial.piece as CharacterPiece) ?? "some"}`);
    const Piece = piece.charAt(0).toLocaleUpperCase() + piece.slice(1);
    return {
      title: t(`karaoke.characters.fault.${fault}.title`, { piece, Piece }),
      body: t(`karaoke.characters.fault.${fault}.body`),
    };
  },
  look: { grid: s.grid, one: s.one, empty: s.stage },
};

export function CharactersDialog({
  seat,
  name,
  onClose,
}: {
  /** the place of who is choosing among those who sing */
  seat: number;
  name: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { cast, characters, setCharacter } = useSinging();
  const ids = useMemo(() => cast.map((_, i) => characters[i]), [cast, characters]);
  return (
    <ShelfDialog
      kind={KIND}
      about={t("karaoke.characters.for", { name })}
      chosen={useCast(ids)[seat].id}
      onChoose={(id) => setCharacter(seat, id)}
      onClose={onClose}
    />
  );
}

/** A character on its bit of stage, that moves while somebody looks at it. */
function Picture({ id, from, chosen, looked }: PictureProps) {
  const of = useDrawing(id, from);
  return (
    <Frame className={s.stage} chosen={chosen}>
      {of ? <Model {...of} looked={looked} /> : <Icon icon={ImageOff} size={28} />}
    </Frame>
  );
}
