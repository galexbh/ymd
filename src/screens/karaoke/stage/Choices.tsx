// What is chosen of the stage before singing: who acts for each one, and whether there is one.
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useSinging } from "../../../store/singing";
import { Checkbox } from "../../../ui";
import { CHARACTERS, castOf } from "./characters";
import { Portrait } from "./Portrait";
import s from "./stage.module.css";

/** The character of who has this seat. Pressing it brings the next one. */
export function CharacterPick({ seat, name }: { seat: number; name: string }) {
  const { t } = useTranslation();
  const { cast, characters } = useSinging();
  const all = useMemo(() => castOf(cast.map((_, i) => characters[i])), [cast, characters]);
  const chosen = all[seat];
  const next = CHARACTERS[(CHARACTERS.indexOf(chosen) + 1) % CHARACTERS.length];
  return (
    <>
      <button
        type="button"
        className={s.pick}
        aria-label={t("karaoke.show.character", { name, character: chosen.data.name })}
        title={t("karaoke.show.change", { character: next.data.name })}
        onClick={() => useSinging.getState().setCharacter(seat, next.id)}
      >
        <Portrait key={chosen.id} character={chosen} size={36} />
      </button>
      <span className="visually-hidden" role="status">
        {chosen.data.name}
      </span>
    </>
  );
}

export function StageChoice() {
  const { t } = useTranslation();
  const { stage, choose } = useSinging();
  return (
    <Checkbox
      checked={!stage}
      onCheckedChange={(without) => choose({ stage: !without })}
      label={t("karaoke.show.without")}
      description={t("karaoke.show.withoutHint")}
    />
  );
}
