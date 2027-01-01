import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { NAME_MAX, useSinging } from "../../../../store/singing";
import { TextField } from "../../../../ui";
import { CharactersDialog } from "../../characters/CharactersDialog";
import { CharacterPick } from "../../stage/CharacterPick";
import type { Me } from "./useMe";
import s from "./entry.module.css";

/** With which name and as whom somebody comes in. */
export function MeField({ me }: { me: Me }) {
  const { t } = useTranslation();
  const id = useId();
  const [picking, setPicking] = useState(false);
  const { name, missing } = me;
  const called = name.trim() || t("karaoke.before.someone", { n: 1 });
  return (
    <div className={s.field}>
      <h3 className={s.label}>{t("karaoke.online.me.title")}</h3>
      <div className={s.me}>
        <CharacterPick seat={0} name={called} onPick={() => setPicking(true)} />
        <TextField
          ref={me.field}
          label={t("karaoke.online.me.name")}
          hideLabel
          fieldClassName={s.grow}
          value={name}
          placeholder={t("karaoke.online.me.name")}
          maxLength={NAME_MAX}
          autoComplete="off"
          aria-invalid={missing || undefined}
          aria-describedby={missing ? id : undefined}
          onChange={(e) => useSinging.getState().setName(0, e.target.value)}
        />
      </div>
      {missing && (
        <p id={id} className={s.wrong} role="alert">
          {t("karaoke.online.me.missing")}
        </p>
      )}
      {picking && <CharactersDialog seat={0} name={called} onClose={() => setPicking(false)} />}
    </div>
  );
}
