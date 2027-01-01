// How much lower or higher a song sounds, a semitone at a time. Every tap is seen at once, and what
// could not be saved goes back to what it was.
import { Minus, Plus, type LucideIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { toCommandError } from "../../ipc/commands";
import { KEY_MAX, type KaraokeSong } from "../../ipc/types";
import { keyOf, useKaraoke } from "../../store/karaoke";
import { Icon } from "../../ui";
import { settle, tell, troubleText } from "./rooms/ask";
import form from "./before.module.css";
import bar from "./sing.module.css";

const LOOKS = {
  form: { group: form.key, button: form.keyStep, value: form.keyValue },
  bar: { group: bar.sync, button: bar.move, value: bar.keyValue },
};

/** In the `form` of «Antes de cantar», or in the `bar` under the song, where it has its name too. */
export function KeyStep({ song, look }: { song: KaraokeSong; look: keyof typeof LOOKS }) {
  const { t } = useTranslation();
  const key = useKaraoke(keyOf(song));
  const { group, button, value } = LOOKS[look];
  const change = (next: number) => {
    settle();
    const saved = useKaraoke.getState().setKey(song, next);
    saved.catch((e: unknown) => {
      const { body } = troubleText(t, toCommandError(e).code);
      tell({ title: t("karaoke.key.unsaved"), body });
    });
  };
  const step = (by: number, name: string, icon: LucideIcon) => {
    const ends = Math.abs(key + by) > KEY_MAX;
    return (
      <button
        type="button"
        className={button}
        aria-label={name}
        title={name}
        // Disabled for good, it would lose the focus.
        aria-disabled={ends || undefined}
        // The space bar still has to stop the song after using it.
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => ends || change(key + by)}
      >
        <Icon icon={icon} size={16} />
      </button>
    );
  };
  return (
    <div className={group} role="group" aria-label={t("karaoke.key.label")}>
      {look === "bar" && <span aria-hidden="true">{t("karaoke.key.label")}</span>}
      {step(-1, t("karaoke.key.lower"), Minus)}
      <output className={value} data-testid="song-key">
        {key === 0 ? (
          t("karaoke.key.none")
        ) : (
          <>
            <span aria-hidden="true">
              {key > 0 ? "+" : "−"}
              {Math.abs(key)}
            </span>
            <span className="visually-hidden">
              {t(`karaoke.key.${key > 0 ? "up" : "down"}`, { count: Math.abs(key) })}
            </span>
          </>
        )}
      </output>
      {step(1, t("karaoke.key.higher"), Plus)}
    </div>
  );
}
