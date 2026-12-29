import { useId } from "react";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../i18n";
import { LYRICS_MAX } from "../../ipc/types";
import { FieldFrame, formatCount } from "../../ui";
import { lengthOf } from "./lines";
import s from "./karaoke.module.css";

/** Where lyrics are pasted: plain text, that stays in this computer. */
export function LyricsField({
  value,
  rows = 8,
  onChange,
}: {
  value: string;
  rows?: number;
  onChange: (text: string) => void;
}) {
  const { t } = useTranslation();
  const id = useId();
  const locale = currentLocale();
  const count = lengthOf(value);
  const tooLong = count > LYRICS_MAX;
  return (
    <FieldFrame
      id={id}
      label={t("karaoke.field.label")}
      hint={t("karaoke.field.hint")}
      error={
        tooLong &&
        t("karaoke.field.tooLong", {
          // `count` would ask for a plural
          chars: formatCount(count, locale),
          max: formatCount(LYRICS_MAX, locale),
        })
      }
    >
      <textarea
        id={id}
        className={s.lyricsField}
        rows={rows}
        value={value}
        spellCheck={false}
        aria-invalid={tooLong || undefined}
        aria-describedby={`${id}-${tooLong ? "error" : "hint"}`}
        onChange={(e) => onChange(e.target.value)}
      />
    </FieldFrame>
  );
}
