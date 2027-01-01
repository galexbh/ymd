import { useTranslation } from "react-i18next";
import { openExternal } from "../../ipc/native";
import type { ErrorCode, TelegramSend } from "../../ipc/types";
import { chatAddress, useTelegram } from "../../store/telegram";
import { ErrorNotice } from "../../ui";
import { useErrorFixes } from "../shared/errorFixes";

/** Trying again changes nothing. */
const FINAL: ErrorCode[] = [
  "telegram_key",
  "telegram_busy",
  "telegram_too_large",
  "telegram_api",
  "file_changed",
];

/** A file that could not be sent: what happened and what to do. */
export function TelegramNotice({ run, backToRow }: { run: TelegramSend; backToRow: () => void }) {
  const { t } = useTranslation();
  const fixes = useErrorFixes();
  const bot = useTelegram((st) => st.status?.bot);
  const { send, cancel } = useTelegram.getState();
  if (!run.error) return null;
  const { code, detail } = run.error;
  const again = () => {
    // The notice goes with the failure.
    backToRow();
    void send(run.itemId).catch(() => {});
  };
  const actions = fixes(code, FINAL.includes(code) ? undefined : again);
  if (code === "telegram_blocked" && bot) {
    actions.forEach((action) => (action.primary = false));
    actions.unshift({
      label: t("telegram.openChat"),
      primary: true,
      onClick: () => void openExternal(chatAddress(bot)).catch(() => {}),
    });
  }
  return (
    <ErrorNotice
      code={code}
      about={run.title}
      detail={detail}
      actions={actions}
      onDismiss={() => {
        backToRow();
        void cancel(run.runId);
      }}
    />
  );
}
