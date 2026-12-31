import { ExternalLink } from "lucide-react";
import { Trans, useTranslation } from "react-i18next";
import { api } from "../../../../ipc/commands";
import type { RoomServer } from "../../../../ipc/types";
import { useRooms } from "../../../../store/rooms";
import { Button } from "../../../../ui";
import { openPage } from "./links";
import { Moment } from "./parts";
import s from "./entry.module.css";

const bold = { b: <b /> };
const forget = () => void api.roomServerForgetPermission().catch(() => {});

/** Everything went well, and the permission is still good: only the person can delete it. */
export function Leftover({
  server,
  onGo,
}: {
  server: RoomServer;
  /** to the room, if that is what all of this was for */
  onGo: (() => void) | null;
}) {
  const { t } = useTranslation();
  const errand = useRooms((st) => st.errand);
  const kind = server.byHand ? "copied" : "kept";
  const what = errand === null || errand === "cancel" ? (onGo ? "make" : "other") : errand;
  return (
    <Moment title={t(`karaoke.online.leftover.${kind}.${what}`)}>
      <p>
        <Trans i18nKey={`karaoke.online.leftover.${kind}.body`} components={bold} />
      </p>
      <div className={s.actions}>
        <Button variant="primary" trailingIcon={ExternalLink} onClick={() => openPage(server.page)}>
          {t("karaoke.online.leftover.list")}
        </Button>
        <Button
          onClick={() => {
            forget();
            onGo?.();
          }}
        >
          {t("karaoke.online.leftover.deleted")}
        </Button>
        {onGo && (
          <Button variant="ghost" onClick={onGo}>
            {t("karaoke.online.leftover.later")}
          </Button>
        )}
      </div>
    </Moment>
  );
}

/** The same, next to what failed: with another try it can still be of use. */
export function LeftoverNote({ page }: { page: string | null }) {
  const { t } = useTranslation();
  return (
    <>
      <p className={s.muted}>{t("karaoke.online.leftover.note")}</p>
      <div className={s.actions}>
        <Button size="sm" trailingIcon={ExternalLink} onClick={() => openPage(page)}>
          {t("karaoke.online.leftover.list")}
        </Button>
        <Button size="sm" variant="ghost" onClick={forget}>
          {t("karaoke.online.leftover.deleted")}
        </Button>
      </div>
    </>
  );
}
