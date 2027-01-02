import { useTranslation } from "react-i18next";
import { isClean, isEarKnown, useSinging } from "../../store/singing";
import { Switch } from "../../ui";

/** Takes the noise that never stops out of what the microphone hears. It is of the microphone that is
 * going to be used, and the same before singing and in a room. */
export function NoiseSwitch({ className }: { className?: string }) {
  const { t } = useTranslation();
  const clean = useSinging(isClean);
  const known = useSinging(isEarKnown);
  return (
    <Switch
      className={className}
      checked={clean}
      // It would be of no microphone.
      disabled={!known}
      onChange={(on) => useSinging.getState().setClean(on)}
      label={t("karaoke.before.clean")}
      description={t("karaoke.before.cleanHint")}
    />
  );
}
