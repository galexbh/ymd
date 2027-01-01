import { useId, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { TRIED } from "../../../ipc/types";
import type { Drawn } from "../../../store/shelf";
import { ErrorNotice, cx } from "../../../ui";
import type { Kind } from "./kind";
import { useLooked } from "./looked";
import { CardButton } from "./parts";
import s from "./shelf.module.css";

/** The ones that there are, to choose one. */
export function Yours({
  kind,
  about,
  chosen,
  onChoose,
  onCard,
  onRetry,
  children,
}: {
  kind: Kind;
  /** what is being chosen */
  about: string;
  chosen: string;
  onChoose: (id: string) => void;
  onCard: (id: string) => void;
  /** what was pressed goes away */
  onRetry: () => void;
  /** another choice, after all of them */
  children?: ReactNode;
}) {
  const { t } = useTranslation();
  const own = useId();
  const mine = kind.use((st) => st.mine);
  const error = kind.use((st) => st.mineError);
  const damaged = kind.use((st) => st.damaged);
  const noteOf = ({ id, author, withdrawn }: Drawn) => {
    if (damaged.includes(id)) return t("karaoke.characters.damaged");
    if (id === TRIED) return t("karaoke.characters.yours");
    if (withdrawn) return t("karaoke.characters.withdrawn");
    return t("karaoke.characters.by", { author });
  };
  const choice = (id: string, name: string, note: string, onOpen?: () => void) => (
    <Choice
      key={id}
      name={name}
      note={note}
      chosen={id === chosen}
      disabled={damaged.includes(id)}
      picture={(looked) => <kind.Picture id={id} chosen={id === chosen} looked={looked} />}
      onChoose={() => onChoose(id)}
      more={onOpen && <CardButton id={id} name={name} onOpen={onOpen} />}
    />
  );
  return (
    <>
      <p id={own} className={s.about}>
        {about}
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
                void kind.use.getState().load();
              },
            },
          ]}
        />
      )}
      <div role="radiogroup" aria-labelledby={own} className={kind.look.grid}>
        {kind.included.map(({ id, name }) => choice(id, name(t), t("karaoke.characters.included")))}
        {mine?.map((one) => choice(one.id, one.data.name, noteOf(one), () => onCard(one.id)))}
        {children}
      </div>
    </>
  );
}

export function Choice({
  name,
  note,
  chosen,
  disabled = false,
  picture,
  onChoose,
  more,
}: {
  name: string;
  note: string;
  chosen: boolean;
  disabled?: boolean;
  picture: (looked: boolean) => ReactNode;
  onChoose: () => void;
  /** the button of what there is to know of it */
  more?: ReactNode;
}) {
  const own = useId();
  const [looked, watch] = useLooked();
  return (
    <div className={cx("card", s.card)} data-chosen={chosen || undefined} {...watch}>
      <label className={s.choice} data-disabled={disabled || undefined} title={`${name} · ${note}`}>
        <input
          type="radio"
          name="choice"
          className={s.radio}
          checked={chosen}
          disabled={disabled}
          data-autofocus={chosen || undefined}
          aria-labelledby={`${own}-name`}
          aria-describedby={`${own}-note`}
          onChange={onChoose}
        />
        {picture(looked)}
        <span id={`${own}-name`} className={s.name}>
          {name}
        </span>
        <span id={`${own}-note`} className={s.note}>
          {note}
        </span>
      </label>
      {more}
    </div>
  );
}
