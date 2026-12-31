import { useState } from "react";
import { Flag, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../../i18n";
import { api } from "../../../ipc/commands";
import type { CommandError } from "../../../ipc/types";
import { useCharacters } from "../../../store/characters";
import { Button, ErrorNotice, Notice, formatBytes } from "../../../ui";
import { Get } from "./Gallery";
import { useDrawing, useLooked } from "./looks";
import { Doing, Fact, Stage } from "./parts";
import s from "./characters.module.css";

/** As people write it. */
const LICENSES: Record<string, string> = { "CC-BY-4.0": "CC BY 4.0" };

/** What there is to know of a character that somebody drew, and what can be done with it. */
export function Card({
  id,
  chosen,
  onChoose,
  onSay,
  onGone,
}: {
  id: string;
  chosen: string;
  onChoose: (id: string) => void;
  onSay: (text: string) => void;
  /** it is not on this computer any more */
  onGone: () => void;
}) {
  const { t } = useTranslation();
  const here = useCharacters((st) => st.mine?.find((one) => one.id === id));
  const there = useCharacters((st) => st.gallery?.find((one) => one.character.id === id));
  const damaged = useCharacters((st) => st.damaged.includes(id));
  const of = useDrawing(id);
  const [looked, watch] = useLooked();
  const [error, setError] = useState<CommandError | null>(null);
  const [told, setTold] = useState(false);
  /** it could not come back, so it is asked twice */
  const [sure, setSure] = useState<boolean | null>(null);
  const character = here ?? there?.character;
  if (!character) return null;
  const { author, license, withdrawn, data } = character;
  const { name } = data;
  const remove = async () => {
    await useCharacters.getState().remove(id);
    onSay(t("karaoke.characters.one.removed", { name }));
    onGone();
  };
  return (
    <div className={s.one} {...watch}>
      <Stage of={of} chosen={id === chosen} looked={looked} />
      <div className={s.told}>
        <dl className={s.facts}>
          <Fact name={t("karaoke.characters.one.author")}>{author}</Fact>
          <Fact name={t("karaoke.characters.one.license")}>
            {LICENSES[license] ?? license}
            {license in LICENSES && (
              <span className={s.note}>{t("karaoke.characters.one.ccBy")}</span>
            )}
          </Fact>
          {there && (
            <Fact name={t("karaoke.characters.one.size")}>
              {formatBytes(there.bytes, currentLocale())}
            </Fact>
          )}
        </dl>
        {withdrawn && (
          <Notice live={false} title={t("karaoke.characters.withdrawn")}>
            {t("karaoke.characters.one.withdrawnHint")}
          </Notice>
        )}
        {damaged && (
          <Notice tone="warning" live={false} title={t("karaoke.characters.damaged")}>
            {!withdrawn && t("karaoke.characters.one.damagedHint")}
          </Notice>
        )}
        {sure ? (
          <div
            className={s.sure}
            role="group"
            aria-label={t("karaoke.characters.one.sure", { name })}
          >
            <p>{t("karaoke.characters.one.sure", { name })}</p>
            <div className={s.actions}>
              <Doing autoFocus variant="danger" leadingIcon={Trash2} run={remove} onFail={setError}>
                {t("common.remove")}
              </Doing>
              <Button variant="ghost" onClick={() => setSure(false)}>
                {t("karaoke.characters.one.keep")}
              </Button>
            </div>
          </div>
        ) : (
          <div className={s.actions}>
            {!(damaged && withdrawn) && (
              <Get
                main
                character={character}
                chosen={chosen}
                onChoose={onChoose}
                onSay={onSay}
                onFail={setError}
              />
            )}
            {here && (
              <Doing
                variant="ghost"
                leadingIcon={Trash2}
                aria-label={t("karaoke.characters.one.removeNamed", { name })}
                autoFocus={sure === false}
                run={withdrawn ? () => setSure(true) : remove}
                onFail={setError}
              >
                {t("common.remove")}
              </Doing>
            )}
            <Doing
              variant="ghost"
              leadingIcon={Flag}
              run={() => api.karaokeCharacterReport(id).then(() => setTold(true))}
              onFail={setError}
            >
              {t("karaoke.characters.one.report")}
            </Doing>
          </div>
        )}
        {told && !error && (
          <p className={s.note} role="status">
            {t("karaoke.characters.one.reported")}
          </p>
        )}
        {error && <ErrorNotice code={error.code} detail={error.detail} />}
      </div>
    </div>
  );
}
