// What a file for Telegram has to say when it arrives or can't: see `runNotice.ts`.
import i18n from "../i18n";
import type { TelegramSend } from "../ipc/types";
import { chatAddress, onTelegramSend, useTelegram } from "../store/telegram";
import { openExternal } from "../ipc/native";
import { tellRun, type RunNotice } from "./runNotice";

/** What a file tells, or null while there is nothing to tell. */
export function telegramNotice({ stage, title, error }: TelegramSend): RunNotice | null {
  if (stage === "done") {
    return { tone: "success", title: i18n.t("toast.telegramDone"), body: title };
  }
  if (stage !== "error") return null;
  return {
    tone: "error",
    title: i18n.t("toast.telegramFailed", { title }),
    body: i18n.t(`error.${error?.code ?? "telegram_failed"}.title`),
  };
}

function announce(send: TelegramSend, prev: TelegramSend | undefined) {
  const notice = telegramNotice(send);
  if (!notice || prev?.stage === send.stage) return;
  const bot = useTelegram.getState().status?.bot;
  const chat = () => void openExternal(chatAddress(bot!)).catch(() => {});
  tellRun(notice, send.stage, bot ? [{ label: i18n.t("telegram.openChat"), onClick: chat }] : []);
}

/** Wires the notices to the store. Returns the cleanup. */
export const connectTelegramNotice = () => onTelegramSend(announce);
