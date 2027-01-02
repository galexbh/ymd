import { useEffect, useRef, useState } from "react";
import { Mic } from "lucide-react";
import { useTranslation } from "react-i18next";
import { api } from "../../../ipc/commands";
import { isClean, isDeaf, microphoneOf, useSinging } from "../../../store/singing";
import { Button, Icon, Select, Switch } from "../../../ui";
import { MicLevel } from "../MicLevel";
import { NoiseSwitch } from "../NoiseSwitch";
import s from "./room.module.css";

/** What the list says for these two; no device has such an id. */
const SYSTEM = "";
const LISTENS = "-";
/** It is open only to try it: whoever forgets it does not leave it so. */
const TRY_MS = 20_000;

/** The own microphone, which is the one of **Antes de cantar**, with or without its noise, and whether
 * the others hear it. Without one there is only listening. */
export function MyVoice({
  listens,
  muted,
  onListen,
  onMute,
}: {
  listens: boolean;
  muted: boolean;
  onListen: (listens: boolean) => void;
  onMute: (muted: boolean) => void;
}) {
  const { t } = useTranslation();
  const singing = useSinging();
  const { devices, choose, loadDevices } = singing;
  const [trying, setTrying] = useState(false);
  const select = useRef<HTMLSelectElement>(null);
  const deaf = isDeaf(singing);
  useEffect(() => {
    // Without the list there is still the one of the system.
    loadDevices().catch(() => {});
  }, [loadDevices]);
  useEffect(() => {
    if (deaf && !listens) void api.roomListen(true).catch(() => {});
  }, [deaf, listens]);
  useEffect(() => {
    if (!trying) return;
    const timer = setTimeout(() => setTrying(false), TRY_MS);
    return () => clearTimeout(timer);
  }, [trying]);

  // The button that was pressed goes away.
  const settle = () => select.current?.focus();
  const microphones = devices?.microphones ?? [];
  const usual = microphones.find((one) => one.default)?.name;
  const tries = trying && !listens;
  return (
    <div className={s.voice}>
      <Icon icon={Mic} size={18} className={s.rowIcon} />
      <Select
        ref={select}
        label={t("karaoke.before.microphone")}
        hideLabel
        fieldClassName={s.microphone}
        value={listens ? LISTENS : (microphoneOf(singing) ?? SYSTEM)}
        onChange={({ target: { value } }) => {
          if (value !== LISTENS) choose({ microphone: value === SYSTEM ? null : value });
          if ((value === LISTENS) !== listens) onListen(value === LISTENS);
        }}
        options={[
          ...(deaf
            ? []
            : [
                {
                  value: SYSTEM,
                  label: usual
                    ? t("karaoke.before.systemNamed", { name: usual })
                    : t("karaoke.before.system"),
                },
              ]),
          ...microphones.map(({ id, name }) => ({ value: id, label: name })),
          { value: LISTENS, label: t("karaoke.room.voice.listen") },
        ]}
      />
      {tries && (
        <div className={s.trying}>
          <MicLevel
            microphone={microphoneOf(singing)}
            clean={isClean(singing)}
            on
            onRetry={settle}
          />
        </div>
      )}
      {deaf ? (
        <Button size="sm" onClick={() => void loadDevices().catch(() => {})}>
          {t("karaoke.room.voice.again")}
        </Button>
      ) : (
        !listens && (
          <Button size="sm" onClick={() => setTrying(!tries)}>
            {t(`karaoke.room.voice.${tries ? "done" : "try"}`)}
          </Button>
        )
      )}
      {!listens && (
        <div className={s.switches}>
          {!deaf && <NoiseSwitch />}
          <Switch
            checked={muted}
            onChange={onMute}
            label={t("karaoke.room.voice.mute")}
            description={t("karaoke.room.voice.muteHint")}
          />
        </div>
      )}
    </div>
  );
}
