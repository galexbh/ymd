import { Clock, Send } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { TelegramSend, TelegramSendStage } from "../../../ipc/types";
import { API_LIMIT, useTelegram } from "../../../store/telegram";
import { limitSize } from "../../shared/labels";
import { TelegramNotice } from "../TelegramNotice";
import { RunStatus } from "./RunStatus";
import { isStopped, type Work, type WorkRow } from "./work";

type Going = Exclude<TelegramSendStage, "done" | "error" | "canceled">;

/** A file on its way to the chat of Telegram. */
export function useSendWork({ item, backToRow }: WorkRow): Work {
  const { t } = useTranslation();
  const telegram = useTelegram((st) => (st.status?.stage === "on" ? st.status : null));
  const run = useTelegram((st) => st.byItem[item.id]);
  const tooLarge = telegram && item.size !== null && item.size > telegram.fileLimit;

  /** How it is going, and in how many parts. */
  const status = ({ title, stage, progress, parts }: TelegramSend) => (
    <RunStatus
      title={title}
      icon={stage === "queued" || stage === "waiting" ? Clock : Send}
      stage={t(`telegram.send.stage.${stage as Going}`)}
      progress={progress}
      label={t("telegram.send.progressNamed", { title })}
    >
      {parts > 1 && t("telegram.send.parts", { count: parts })}
    </RunStatus>
  );

  const going = run && !isStopped(run) ? run : null;
  return {
    id: "send",
    name: "telegram.send",
    going: going && {
      isQueued: going.stage === "queued",
      status: status(going),
      stop: () => void useTelegram.getState().cancel(going.runId),
    },
    notice: isStopped(run) && <TelegramNotice run={run} backToRow={backToRow} />,
    start: telegram &&
      item.exists && {
        label: t("telegram.send.action"),
        icon: Send,
        // Telegram takes a long audio in parts, and a video has no use cut.
        disabled: tooLarge && item.kind === "video" ? true : undefined,
        hint: !tooLarge
          ? undefined
          : item.kind === "video"
            ? t(
                telegram.api !== "on" && item.size! <= API_LIMIT
                  ? "telegram.send.needsApi"
                  : "telegram.send.tooLarge",
                { size: limitSize(telegram.fileLimit) },
              )
            : t("telegram.send.parts", { count: Math.ceil(item.size! / telegram.partSize) }),
        onSelect: () =>
          void useTelegram
            .getState()
            .send(item.id)
            .catch(() => {}),
      },
  };
}
