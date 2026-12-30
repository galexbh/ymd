// What is chosen of the stage before singing: who acts for each one, and whether there is one.
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useSinging } from "../../../store/singing";
import { Checkbox } from "../../../ui";
import { useCast } from "./characters";
import { Portrait } from "./Portrait";
import s from "./stage.module.css";

/** The character of who has this seat. Pressing it is to choose another one. */
export function CharacterPick({
  seat,
  name,
  onPick,
}: {
  seat: number;
  name: string;
  onPick: () => void;
}) {
  const { t } = useTranslation();
  const { cast, characters } = useSinging();
  const chosen = useCast(useMemo(() => cast.map((_, i) => characters[i]), [cast, characters]))[
    seat
  ];
  return (
    <>
      <button
        type="button"
        className={s.pick}
        aria-label={t("karaoke.show.character", { name, character: chosen.data.name })}
        aria-haspopup="dialog"
        title={t("karaoke.show.change")}
        onClick={onPick}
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
