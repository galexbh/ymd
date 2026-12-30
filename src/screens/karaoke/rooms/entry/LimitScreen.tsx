import { useMemo } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../../../i18n";
import type { Performer } from "../../../../store/characters";
import { useNav } from "../../../../store/nav";
import { useRooms } from "../../../../store/rooms";
import { Button } from "../../../../ui";
import { QUIET, type Scene } from "../Wings";
import { Moment, Page } from "./parts";
import { useMe } from "./useMe";
import s from "./entry.module.css";

/** When there is more of what Cloudflare gives for free, by the clock of whoever reads it. */
function renewal(t: TFunction, until: number | null): string {
  const at = new Date(until ?? NaN);
  if (Number.isNaN(at.getTime())) return t("karaoke.online.limit.daily");
  const time = new Intl.DateTimeFormat(currentLocale(), { timeStyle: "short" }).format(at);
  const today = at.toDateString() === new Date().toDateString();
  // In Spanish, one o'clock is not like the others.
  const count = /^0?1\D/.test(time) ? 1 : 2;
  return t(today ? "karaoke.online.limit.today" : "karaoke.online.limit.tomorrow", { count, time });
}

/** There is no more room for today: that is a matter of the account where it is. */
export function LimitScreen({
  host,
  owner = null,
  until,
  me,
  onLeave,
}: {
  host: boolean;
  /** whose room it is, once somebody was in it */
  owner?: string | null;
  /** milliseconds since 1970 */
  until: number | null;
  me: Performer;
  onLeave: () => void;
}) {
  const { t } = useTranslation();
  const scene: Scene = { ...QUIET, view: "outside", outside: { lamp: false, who: me } };
  const title = host
    ? t("karaoke.online.limit.yours")
    : owner
      ? t("karaoke.online.limit.theirs", { name: owner })
      : t("karaoke.online.enter");
  const whose = host
    ? t("karaoke.online.limit.host")
    : owner
      ? t("karaoke.online.limit.guest", { name: owner })
      : t("karaoke.online.limit.someone");
  return (
    <Page title={title} onBack={onLeave} scene={scene}>
      <Moment big title={t("karaoke.online.limit.title")}>
        <p>
          {whose} {renewal(t, until)}
        </p>
        <div className={s.actions}>
          <Button variant="primary" onClick={onLeave}>
            {t("karaoke.back")}
          </Button>
        </div>
      </Moment>
    </Page>
  );
}

/** The same, for the room that there was. */
export function RoomLimit() {
  const room = useRooms((st) => st.room);
  const { who } = useMe();
  const owner = useMemo(() => room?.people.find((one) => one.id === 0)?.name ?? null, [room]);
  if (room?.phase.kind !== "out") return null;
  const leave = () => {
    void useRooms.getState().leave();
    useNav.getState().navigate("karaoke");
  };
  return (
    <LimitScreen host={room.host} owner={owner} until={room.phase.until} me={who} onLeave={leave} />
  );
}
