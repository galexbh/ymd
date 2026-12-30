import { useId } from "react";
import { useTranslation } from "react-i18next";
import { TRIED, type KaraokeCharacter } from "../../../ipc/types";
import { INCLUDED, useCharacters } from "../../../store/characters";
import { ErrorNotice, cx } from "../../../ui";
import { useDrawing, useLooked } from "./looks";
import { CardButton, Stage } from "./parts";
import s from "./characters.module.css";

/** The characters that there are, to choose who acts for somebody. */
export function Yours({
  name,
  chosen,
  onChoose,
  onCard,
  onRetry,
}: {
  /** who sings */
  name: string;
  chosen: string;
  onChoose: (id: string) => void;
  onCard: (id: string) => void;
  /** what was pressed goes away */
  onRetry: () => void;
}) {
  const { t } = useTranslation();
  const about = useId();
  const mine = useCharacters((st) => st.mine);
  const error = useCharacters((st) => st.mineError);
  const damaged = useCharacters((st) => st.damaged);
  const noteOf = ({ id, author, withdrawn }: KaraokeCharacter) => {
    if (damaged.includes(id)) return t("karaoke.characters.damaged");
    if (id === TRIED) return t("karaoke.characters.yours");
    if (withdrawn) return t("karaoke.characters.withdrawn");
    return t("karaoke.characters.by", { author });
  };
  const choice = (id: string, called: string, note: string, onOpen?: () => void) => (
    <Choice
      key={id}
      id={id}
      name={called}
      note={note}
      chosen={id === chosen}
      disabled={damaged.includes(id)}
      onChoose={() => onChoose(id)}
      onOpen={onOpen}
    />
  );
  return (
    <>
      <p id={about} className={s.about}>
        {t("karaoke.characters.for", { name })}
      </p>
      {error && (
        <ErrorNotice
          code={error.code}
          detail={error.detail}
          actions={[
            {
              label: t("common.retry"),
              primary: true,
              onClick: () => {
                onRetry();
                void useCharacters.getState().load();
              },
            },
          ]}
        />
      )}
      <div role="radiogroup" aria-labelledby={about} className={s.grid}>
        {INCLUDED.map(({ id, data }) => choice(id, data.name, t("karaoke.characters.included")))}
        {mine?.map((one) => choice(one.id, one.data.name, noteOf(one), () => onCard(one.id)))}
      </div>
    </>
  );
}

function Choice({
  id,
  name,
  note,
  chosen,
  disabled,
  onChoose,
  onOpen,
}: {
  id: string;
  name: string;
  note: string;
  chosen: boolean;
  disabled: boolean;
  onChoose: () => void;
  onOpen?: () => void;
}) {
  const own = useId();
  const of = useDrawing(id);
  const [looked, watch] = useLooked();
  return (
    <div className={cx("card", s.card)} data-chosen={chosen || undefined} {...watch}>
      <label className={s.choice} data-disabled={disabled || undefined} title={`${name} · ${note}`}>
        <input
          type="radio"
          name="character"
          className={s.radio}
          checked={chosen}
          disabled={disabled}
          data-autofocus={chosen || undefined}
          aria-labelledby={`${own}-name`}
          aria-describedby={`${own}-note`}
          onChange={onChoose}
        />
        <Stage of={disabled ? null : of} chosen={chosen} looked={looked} />
        <span id={`${own}-name`} className={s.name}>
          {name}
        </span>
        <span id={`${own}-note`} className={s.note}>
          {note}
        </span>
      </label>
      {onOpen && <CardButton id={id} name={name} onOpen={onOpen} />}
    </div>
  );
}
