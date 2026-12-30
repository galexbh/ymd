import { useTranslation } from "react-i18next";
import type { RoomKnock } from "../../../ipc/types";
import { Button } from "../../../ui";
import s from "./room.module.css";

/** Whether who calls at the door comes in, over the dark paper. */
export function Answers({
  knock,
  onAnswer,
}: {
  knock: RoomKnock;
  onAnswer: (call: number, comesIn: boolean) => void;
}) {
  const { t } = useTranslation();
  const { call, name } = knock;
  return (
    <div className={s.answers}>
      <Button
        size="sm"
        className={s.dark}
        aria-label={t("karaoke.room.door.noNamed", { name })}
        onClick={() => onAnswer(call, false)}
      >
        {t("karaoke.room.door.no")}
      </Button>
      <Button
        size="sm"
        variant="primary"
        aria-label={t("karaoke.room.door.yesNamed", { name })}
        onClick={() => onAnswer(call, true)}
      >
        {t("karaoke.room.door.yes")}
      </Button>
    </div>
  );
}
