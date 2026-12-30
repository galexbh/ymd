import { useEffect, useRef, useState } from "react";
import { Check, Copy } from "lucide-react";
import { useTranslation } from "react-i18next";
import { copyText } from "../../../app/native";
import type { RoomKnock } from "../../../ipc/types";
import { Button, cx } from "../../../ui";
import { Answers } from "./Answers";
import s from "./room.module.css";

/** How long it says that it was copied. */
const COPIED_MS = 6000;

/** Under the door: how somebody is invited or, when somebody calls, who it is. */
export function Door({
  invitation,
  knock,
  alone,
  renewed,
  onCopied,
  onAnswer,
}: {
  invitation: string;
  knock: RoomKnock | undefined;
  /** nobody else is here yet, so it is what comes next */
  alone: boolean;
  /** it is another invitation, and those who are to come need it: nothing comes before it */
  renewed: boolean;
  onCopied: () => void;
  onAnswer: (call: number, comesIn: boolean) => void;
}) {
  const { t } = useTranslation();
  /** the invitation that was copied: with another one, it has to be copied again */
  const [copied, setCopied] = useState<{ what: string; ok: boolean } | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);
  const ticket = useRef<HTMLDivElement>(null);
  /** The button that was pressed goes away, and the keyboard needs somewhere to be. */
  const answered = useRef(false);
  const call = knock?.call;
  useEffect(() => {
    if (!answered.current) return;
    answered.current = false;
    ticket.current?.querySelector("button")?.focus();
  }, [call]);
  useEffect(() => {
    // What it was changed with went away with the focus.
    const lost = document.activeElement === document.body;
    if (renewed && lost) ticket.current?.querySelector("button")?.focus();
  }, [renewed]);

  const copy = async () => {
    const ok = await copyText(invitation);
    setCopied({ what: invitation, ok });
    if (ok) onCopied();
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setCopied(null), COPIED_MS);
  };
  const answer = (call: number, comesIn: boolean) => {
    answered.current = true;
    onAnswer(call, comesIn);
  };
  const told = copied?.what === invitation ? copied : null;
  const asks = renewed ? "renewed" : alone ? "invite" : "anyone";
  const says = told ? (told.ok ? "copied" : "notCopied") : asks;
  const main = (alone || renewed) && !told?.ok;
  return (
    <div ref={ticket} className={s.ticket} data-knock={!!knock || undefined}>
      <p role="status">
        {knock
          ? t("karaoke.room.door.knock", { name: knock.name })
          : t(`karaoke.room.door.${says}`)}
      </p>
      {knock ? (
        <Answers knock={knock} onAnswer={answer} />
      ) : (
        <Button
          size="sm"
          variant={main ? "primary" : "secondary"}
          className={cx(!main && s.dark)}
          leadingIcon={told?.ok ? Check : Copy}
          onClick={() => void copy()}
        >
          {t("karaoke.room.door.copy")}
        </Button>
      )}
    </div>
  );
}
