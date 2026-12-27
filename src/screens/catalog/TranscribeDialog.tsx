import { useId, useMemo, useState } from "react";
import { Captions } from "lucide-react";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../i18n";
import { toCommandError } from "../../ipc/commands";
import type { CommandError, HistoryItem } from "../../ipc/types";
import { useTranscripts } from "../../store/transcripts";
import { Button, Dialog, ErrorNotice, Select } from "../../ui";
import { languageOptions } from "./languages";
import s from "./catalog.module.css";

/** Asks for the spoken language and starts the transcript of a catalog entry. */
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
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<CommandError | null>(null);
  const options = useMemo(
    () => [{ value: "", label: t("transcript.dialog.detect") }, ...languageOptions(locale)],
    [t, locale],
  );

  const close = () => {
    setError(null);
    onClose();
  };
  const start = async () => {
    setStarting(true);
    try {
      await useTranscripts.getState().start(item.id, language || null);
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
          <p>{t(`transcript.dialog.${item.kind}`)}</p>
        </div>
        <Select
          label={t("transcript.dialog.language")}
          hint={t("transcript.dialog.languageHint")}
          options={options}
          value={language}
          onChange={(e) => setLanguage(e.target.value)}
        />
        <p className={s.dialogNote}>{t("transcript.dialog.review")}</p>
        {error && <ErrorNotice code={error.code} detail={error.detail} />}
      </div>
    </Dialog>
  );
}
