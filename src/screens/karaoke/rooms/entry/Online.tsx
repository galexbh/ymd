// Singing with others, from the list of songs: the way into a room, or back to the one there is.
import { useEffect, useMemo, useState } from "react";
import type { TFunction } from "i18next";
import { ChevronDown, DoorOpen, RefreshCw, Server, Trash2, UsersRound } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { Room, RoomOut } from "../../../../ipc/types";
import { useNav } from "../../../../store/nav";
import { placeOf, useRooms } from "../../../../store/rooms";
import { turnHere } from "../../../../store/roomStage";
import { Button, Dialog, MenuOf, cx } from "../../../../ui";
import { useCast } from "../../stage/characters";
import { Portrait } from "../../stage/Portrait";
import { endingOf, endingText } from "../ending";
import { hostOf, isIn } from "../people";
import { refusalOf, refusalText } from "./refusal";
import s from "./entry.module.css";

/** What ended before is no longer told: neither of the server nor of a room. */
function open(kind: "create" | "enter") {
  const { server, settle, cancelServer } = useRooms.getState();
  const working = server?.state.kind === "making";
  if (server?.state.kind === "failed") void cancelServer();
  if (!working) settle();
  useNav.getState().openOnline(kind);
}

/** Only while there is no room: somebody can be in one at a time. */
export function OnlineMenu() {
  const { t } = useTranslation();
  const inRoom = useRooms((st) => st.room !== null);
  const mine = useRooms((st) => st.server?.state);
  const [managing, setManaging] = useState(false);
  // It connects to nothing: ymd only looks at what it has kept.
  useEffect(() => void useRooms.getState().loadServer(), []);
  if (inRoom) return null;
  const label = t("karaoke.online.menu");
  return (
    <>
      <MenuOf
        label={label}
        items={[
          {
            label: t("karaoke.online.create"),
            icon: UsersRound,
            hint: t("karaoke.online.createHint"),
            onSelect: () => open("create"),
          },
          {
            label: t("karaoke.online.enter"),
            icon: DoorOpen,
            hint: t("karaoke.online.enterHint"),
            onSelect: () => open("enter"),
          },
          ...(mine?.kind === "ready"
            ? [
                {
                  label: t("karaoke.online.mine"),
                  icon: Server,
                  hint: t("karaoke.online.mineHint"),
                  onSelect: () => setManaging(true),
                },
              ]
            : []),
        ]}
      >
        {(trigger) => (
          <Button {...trigger} leadingIcon={UsersRound} trailingIcon={ChevronDown}>
            {label}
          </Button>
        )}
      </MenuOf>
      {managing && mine?.kind === "ready" && (
        <MyServer address={mine.name} outdated={mine.outdated} onClose={() => setManaging(false)} />
      )}
    </>
  );
}

function MyServer({
  address,
  outdated,
  onClose,
}: {
  address: string;
  outdated: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const start = (does: "updateServer" | "removeServer") => () => {
    onClose();
    open("create");
    void useRooms.getState()[does]();
  };
  return (
    <Dialog
      open
      onClose={onClose}
      title={t("karaoke.online.mine")}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("karaoke.online.server.close")}
          </Button>
          <Button leadingIcon={Trash2} onClick={start("removeServer")}>
            {t("karaoke.online.server.remove")}
          </Button>
          {outdated && (
            <Button
              variant="primary"
              leadingIcon={RefreshCw}
              data-autofocus
              onClick={start("updateServer")}
            >
              {t("karaoke.online.server.update")}
            </Button>
          )}
        </>
      }
    >
      <p>
        {t("karaoke.online.server.where")} <span className={s.address}>{address}</span>
      </p>
      <p>{t(outdated ? "karaoke.online.server.newer" : "karaoke.online.server.current")}</p>
      <p>{t("karaoke.online.server.wide")}</p>
      <p className={s.muted}>{t("karaoke.online.server.gone")}</p>
    </Dialog>
  );
}

/** Why there is no more room. */
function endOf(t: TFunction, room: Room, why: RoomOut): { title: string; body: string } {
  if (placeOf(room) === "door") return refusalText(t, refusalOf(why));
  if (why !== "limit") return endingText(t, room, endingOf(room, Date.now()));
  return { title: t("karaoke.online.limit.title"), body: t("karaoke.online.still.overHint") };
}

/** What happens in the room, in one line: first what waits for whoever reads it. */
function newsOf(t: TFunction, room: Room): string {
  const { phase, knocks, song, people, playing, turns } = room;
  if (placeOf(room) === "door") return t("karaoke.online.still.doorHint");
  if (phase.kind === "lost") return t("karaoke.online.still.lost");
  if (turnHere(room)) return t("karaoke.online.still.yourTurn");
  if (knocks.length > 0) {
    const names = knocks.map((knock) => knock.name).join(", ");
    return t("karaoke.online.still.knocks", { count: knocks.length, names });
  }
  const singing = playing && turns.find((turn) => turn.state === "singing");
  if (singing) return t("karaoke.online.still.singing", { name: singing.name });
  if (!song) return t("karaoke.online.still.noSong");
  const { title } = song;
  const missing = people.filter((one) => one.copy.kind !== "ready").map((one) => one.name);
  return missing.length > 0
    ? t("karaoke.online.still.missing", { count: missing.length, title, names: missing.join(", ") })
    : t("karaoke.online.still.ready", { title });
}

/** The room goes on while somebody looks at something else. */
export function StillThere() {
  const room = useRooms((st) => st.room);
  return room && <Still room={room} />;
}

function Still({ room }: { room: Room }) {
  const { t } = useTranslation();
  const { phase, host } = room;
  const people = useMemo(() => room.people.filter(isIn), [room.people]);
  const end = phase.kind === "out" ? endOf(t, room, phase.why) : null;
  const cast = useCast(useMemo(() => people.map((one) => one.character?.id), [people]));
  const title = end
    ? end.title
    : placeOf(room) === "door"
      ? t("karaoke.online.still.door")
      : host
        ? t("karaoke.online.still.host")
        : t("karaoke.online.still.guest", { name: hostOf(room)?.name });
  return (
    <section className={cx("card", s.still)} aria-label={t("karaoke.online.still.label")}>
      {people.length > 0 && (
        <ul className={s.faces}>
          {people.map((one, i) => (
            <li key={one.id}>
              <Portrait key={cast[i].id} character={cast[i]} size={34} />
              <span className="visually-hidden">{one.name}</span>
            </li>
          ))}
        </ul>
      )}
      <div className={s.stillText}>
        <h2>{title}</h2>
        <p role="status">{end ? end.body : newsOf(t, room)}</p>
      </div>
      <Button leadingIcon={DoorOpen} onClick={() => useNav.getState().openOnline("room")}>
        {t(`karaoke.online.still.${end ? "look" : "back"}`)}
      </Button>
    </section>
  );
}
