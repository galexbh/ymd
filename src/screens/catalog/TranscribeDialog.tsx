import { useId, useMemo, useState } from "react";
import { Captions } from "lucide-react";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../i18n";
import { toCommandError } from "../../ipc/commands";
import type { CommandError, HistoryItem } from "../../ipc/types";
import { depById, useDeps } from "../../store/deps";
import { useTranscripts } from "../../store/transcripts";
import { Button, Checkbox, Dialog, ErrorNotice, Select } from "../../ui";
import { isUnderstood, languageOptions } from "./languages";
import s from "./catalog.module.css";

/** Asks how to do it and starts the transcript of a catalog entry. */
export function TranscribeDialog({
  item,
  open,
  onClose,
}: {
  item: HistoryItem;
  open: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const locale = currentLocale();
  const about = useId();
  const [language, setLanguage] = useState("");
  const [useCaptions, setUseCaptions] = useState(true);
  // Not for every system. Without it there is only what the site has.
  const transcriber = useDeps((st) => !!depById(st.report, "transcriber")?.canInstall);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<CommandError | null>(null);
  const options = useMemo(() => {
    const languages = languageOptions(locale).flatMap((o) => {
      if (!transcriber || isUnderstood(o.value)) return [o];
      // Only the site can have the text of the rest.
      const label = t("transcript.dialog.captionsOnly", { language: o.label });
      return useCaptions ? [{ ...o, label }] : [];
    });
    return [{ value: "", label: t("transcript.dialog.detect") }, ...languages];
  }, [t, locale, transcriber, useCaptions]);

  const close = () => {
    setError(null);
    onClose();
  };
  const start = async () => {
    setStarting(true);
    try {
      await useTranscripts.getState().start({
        itemId: item.id,
        language: language || null,
        useCaptions: useCaptions || !transcriber,
      });
      close();
    } catch (e) {
      setError(toCommandError(e));
    } finally {
      setStarting(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={close}
      title={t("transcript.action")}
      describedBy={open ? about : undefined}
      footer={
        <>
          <Button variant="ghost" onClick={close}>
            {t("common.cancel")}
          </Button>
          <Button
            variant="primary"
            leadingIcon={Captions}
            loading={starting}
            onClick={() => void start()}
          >
            {t("transcript.action")}
          </Button>
        </>
      }
    >
      <div className={s.dialog}>
        <div id={about} className={s.dialog}>
          <p className={s.dialogTitle}>{item.title}</p>
          <p>{t(`transcript.dialog.${transcriber ? "any" : "site"}.${item.kind}`)}</p>
        </div>
        <Select
          label={t("transcript.dialog.language")}
          hint={t(`transcript.dialog.${transcriber ? "any" : "site"}.languageHint`)}
          options={options}
          value={language}
          onChange={(e) => setLanguage(e.target.value)}
        />
        {transcriber && (
          <Checkbox
            checked={useCaptions}
            onCheckedChange={(on) => {
              setUseCaptions(on);
              if (!on && !isUnderstood(language)) setLanguage("");
            }}
            label={t("transcript.dialog.useCaptions")}
            description={t("transcript.dialog.useCaptionsHint")}
          />
        )}
        <p className={s.dialogNote}>{t("transcript.dialog.review")}</p>
        {error && <ErrorNotice code={error.code} detail={error.detail} />}
      </div>
    </Dialog>
  );
}
