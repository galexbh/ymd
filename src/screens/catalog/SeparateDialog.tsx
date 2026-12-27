import { useId, useState } from "react";
import { ExternalLink, MicVocal } from "lucide-react";
import { useTranslation } from "react-i18next";
import { openItem } from "../../app/native";
import { currentLocale } from "../../i18n";
import { toCommandError } from "../../ipc/commands";
import type {
  CommandError,
  HistoryItem,
  SeparationOutput,
  SeparationQuality,
} from "../../ipc/types";
import { useSeparations } from "../../store/separations";
import {
  Button,
  Checkbox,
  Dialog,
  ErrorNotice,
  IconButton,
  SegmentedControl,
  Tooltip,
  formatBytes,
} from "../../ui";
import { useSeparationOptions } from "./useSeparationOptions";
import s from "./catalog.module.css";

/** The last choice, for as long as ymd is open. */
let last: { outputs: SeparationOutput[]; quality: SeparationQuality } = {
  outputs: ["instrumental"],
  quality: "fast",
};

/** Asks what to save and how, and separates the voice of a catalog entry. */
export function SeparateDialog({
  item,
  open,
  onClose,
}: {
  item: HistoryItem;
  open: boolean;
  onClose: () => void;
}) {
  // A new one each time: it starts with the last choice, whatever file it was for.
  return open ? <Asking item={item} onClose={onClose} /> : null;
}

function Asking({ item, onClose }: { item: HistoryItem; onClose: () => void }) {
  const { t } = useTranslation();
  const about = useId();
  const what = useId();
  const [outputs, setOutputs] = useState(last.outputs);
  const [wanted, setWanted] = useState(last.quality);
  const [starting, setStarting] = useState(false);
  const [failed, setFailed] = useState<CommandError | null>(null);
  const { options, error } = useSeparationOptions(item.id, true);
  const unsupported = options?.best === "unsupported";
  const quality = unsupported ? "fast" : wanted;
  const missing = quality === "best" && options?.best === "missing";
  const offered: SeparationOutput[] =
    item.kind === "video" ? ["instrumental", "vocals", "karaoke"] : ["instrumental", "vocals"];
  const chosen = offered.filter((o) => outputs.includes(o));

  const start = async () => {
    setStarting(true);
    try {
      const req = { itemId: item.id, outputs: chosen, quality };
      await useSeparations.getState().start(req, missing);
      // The karaoke of a video is not forgotten because a song has none.
      last = { outputs, quality };
      onClose();
    } catch (e) {
      setFailed(toCommandError(e));
      setStarting(false);
    }
  };
  const problem = failed ?? error;

  return (
    <Dialog
      open
      onClose={onClose}
      title={t("separate.action")}
      describedBy={about}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button
            variant="primary"
            leadingIcon={MicVocal}
            loading={starting}
            // Whether it has to be downloaded is said before the click, not after.
            disabled={chosen.length === 0 || (quality === "best" && !options)}
            onClick={() => void start()}
          >
            {t(missing ? "separate.startMissing" : "separate.start")}
          </Button>
        </>
      }
    >
      <div className={s.dialog}>
        <div id={about} className={s.dialog}>
          <p className={s.dialogTitle}>{item.title}</p>
          <p>{t("separate.dialog.about")}</p>
        </div>
        <div role="group" aria-labelledby={what} className={s.choices}>
          <h3 id={what} className={s.choicesTitle}>
            {t("separate.dialog.save")}
          </h3>
          {offered.map((output) => {
            const made = options?.made.includes(output);
            const name = t(`separate.outputs.${output}.name`);
            const hint = t(`separate.outputs.${output}.hint`);
            const openIt = () =>
              openItem({ kind: "separation", id: item.id, output, folder: false });
            return (
              <div key={output} className={s.choice}>
                <Checkbox
                  checked={outputs.includes(output)}
                  onCheckedChange={(on) =>
                    setOutputs(on ? [...outputs, output] : outputs.filter((o) => o !== output))
                  }
                  label={name}
                  description={made ? `${hint} ${t("separate.dialog.made")}` : hint}
                />
                {made && (
                  <Tooltip align="end" content={t("ledger.action.open")}>
                    <IconButton
                      icon={ExternalLink}
                      size="sm"
                      aria-label={t("separate.dialog.openNamed", { name })}
                      onClick={() => void openIt().catch((e) => setFailed(toCommandError(e)))}
                    />
                  </Tooltip>
                )}
              </div>
            );
          })}
        </div>
        <div className={s.choices}>
          <h3 className={s.choicesTitle}>{t("separate.dialog.quality")}</h3>
          <SegmentedControl<SeparationQuality>
            label={t("separate.dialog.quality")}
            value={quality}
            onChange={setWanted}
            className={s.quality}
            options={[
              { value: "fast", label: t("separate.quality.fast.name") },
              {
                value: "best",
                label: t("separate.quality.best.name"),
                disabled: unsupported,
              },
            ]}
          />
          <div className={s.dialogNote} aria-live="polite">
            <p>{t(`separate.quality.${quality}.hint`)}</p>
            {missing && (
              <p>
                {t("separate.quality.best.missing", {
                  size: formatBytes(options.bestSize, currentLocale()),
                })}
              </p>
            )}
            {unsupported && <p>{t("separate.quality.best.unsupported")}</p>}
          </div>
        </div>
        {problem && <ErrorNotice code={problem.code} detail={problem.detail} />}
      </div>
    </Dialog>
  );
}
