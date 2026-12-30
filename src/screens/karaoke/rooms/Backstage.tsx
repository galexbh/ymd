// The room while nobody sings: those who are in it, in line in the wings, and under them one card
// with what comes next.
import { useEffect, useState } from "react";
import { ArrowLeft, Clock, LogOut, TriangleAlert } from "lucide-react";
import { useTranslation } from "react-i18next";
import { api, toCommandError } from "../../../ipc/commands";
import type { Room } from "../../../ipc/types";
import { useCharacters } from "../../../store/characters";
import { useNav } from "../../../store/nav";
import { useSinging } from "../../../store/singing";
import { Button, Dialog, Icon, cx, useToasts } from "../../../ui";
import { ScreenHeader } from "../../shared/ScreenHeader";
import { complain, leaveRoom, useAsk } from "./ask";
import { ChangeInvitation, Lost, Strangers } from "./desk";
import { Door } from "./Door";
import {
  answer,
  changeInvitation,
  invitationCopied,
  isOpen,
  putOut,
  useIsPestered,
  useIsRenewed,
} from "./invitation";
import { GuestDesk } from "./GuestDesk";
import { HostDesk } from "./HostDesk";
import { SOON_MINUTES, useMinutes } from "./left";
import { Line } from "./Line";
import { MyVoice } from "./MyVoice";
import { hostOf, lineOf, personOf, sceneOf, strangersOf } from "./people";
import { Picker } from "./Picker";
import { isPlanned, nowIn } from "./table";
import { Wings } from "./Wings";
import { leftText } from "./words";
import s from "./room.module.css";

export function Backstage({ room, picks }: { room: Room; picks: boolean }) {
  const { t } = useTranslation();
  const ask = useAsk();
  const { host, me, people, song } = room;
  const inside = room.phase.kind === "in";
  const hosts = host && inside;
  const [picking, setPicking] = useState(picks);
  const [closing, setClosing] = useState(false);
  const performers = useCharacters((st) => st.performers);

  // The order that was asked for, until the room has it; while somebody is dragged, nobody is told.
  const [order, setOrder] = useState<{ ids: number[]; dropped: boolean } | null>(null);
  const line = lineOf(people, order?.ids ?? room.turns.map((turn) => turn.who));
  const difficulty = useSinging((st) => st.difficulty);
  const [starting, setStarting] = useState(false);
  // Without the song at hand the screen stays, and the next one has to begin too.
  if (starting && room.playing) setStarting(false);
  const who = line.filter((one) => !one.listens).map((one) => one.id);
  const waits = hosts && !!song && !room.playing && !starting && order?.dropped !== false;
  const plan = waits && !isPlanned(room, who, difficulty) ? JSON.stringify(who) : null;
  useEffect(() => {
    // Somebody may have left meanwhile: then the room is another one, and there is another plan.
    if (plan) void api.roomTurns(JSON.parse(plan) as number[], difficulty).catch(() => {});
  }, [plan, difficulty]);
  const start = async (singers: number[]) => {
    setStarting(true);
    try {
      if (!isPlanned(room, singers, difficulty)) await api.roomTurns(singers, difficulty);
      await api.roomStart();
    } catch (e) {
      complain(t, e);
      setStarting(false);
    }
  };

  const owner = hostOf(room)?.name ?? "";
  const ticket = isOpen(room);
  const pestered = useIsPestered(room);
  const renewed = useIsRenewed(room);
  const strangers = inside ? strangersOf(people, performers) : [];
  const singing = room.playing ? room.turns[nowIn(room.turns)]?.who : undefined;
  return (
    <div className={s.room} data-testid="room" data-phase={room.phase.kind}>
      <ScreenHeader
        title={host ? t("karaoke.room.mine") : t("karaoke.room.of", { name: owner })}
        back={{
          label: t("karaoke.room.back"),
          onClick: () => useNav.getState().navigate("karaoke"),
        }}
        status={inside && <Left endsAt={room.endsAt} />}
        end={
          <Button
            variant="ghost"
            leadingIcon={LogOut}
            onClick={() => (host ? setClosing(true) : leaveRoom())}
          >
            {t(`karaoke.room.${host ? "close" : "leave"}`)}
          </Button>
        }
      />
      <Wings scene={sceneOf(room, line, performers)} ticket={ticket} className={s.band}>
        {(places) => (
          <>
            <p className={s.towards}>
              <Icon icon={ArrowLeft} size={14} />
              {t(`karaoke.room.line.${places.brief ? "order" : "towards"}`)}
            </p>
            <Line
              line={line}
              me={me}
              song={!!song}
              singing={singing ?? null}
              lost={!inside}
              plan={places}
              orders={
                hosts
                  ? {
                      onOrder: (ids, dropped) => setOrder({ ids, dropped }),
                      onListen: (listens) => ask(api.roomListen(listens)),
                      onPutOut: (id) => ask(putOut(id)),
                    }
                  : undefined
              }
            />
            {ticket && (
              <Door
                invitation={room.invitation ?? ""}
                knock={room.knocks[0]}
                alone={people.length === 1}
                renewed={renewed}
                onCopied={invitationCopied}
                onAnswer={(call, comesIn) => ask(answer(room, call, comesIn))}
              />
            )}
          </>
        )}
      </Wings>
      <section className={cx("card", s.desk)} aria-label={t("karaoke.room.desk.label")}>
        {!inside ? (
          <Lost />
        ) : (
          <>
            {host ? (
              <HostDesk
                room={room}
                line={line}
                difficulty={difficulty}
                starting={starting}
                onPick={() => setPicking(true)}
                onDifficulty={(value) => useSinging.getState().choose({ difficulty: value })}
                onStart={(singers) => void start(singers)}
              />
            ) : (
              <GuestDesk room={room} ask={ask} />
            )}
            {ticket && pestered && (
              <ChangeInvitation onChange={() => ask(changeInvitation(room))} />
            )}
            <Strangers people={strangers} />
            <MyVoice
              listens={personOf(room, me)?.listens ?? false}
              muted={room.muted}
              onListen={(listens) => ask(api.roomListen(listens))}
              onMute={(muted) => ask(api.roomMute(muted))}
            />
          </>
        )}
      </section>
      {picking && hosts && (
        <Picker
          onClose={() => setPicking(false)}
          onChoose={(itemId) => {
            setPicking(false);
            void api.roomSong(itemId).catch((e: unknown) => {
              if (toCommandError(e).code !== "unsupported_url") return complain(t, e);
              const [title, body] = [
                t("karaoke.room.pick.unknown"),
                t("karaoke.room.pick.unknownHint"),
              ];
              useToasts.getState().push({ tone: "error", title, body });
            });
          }}
        />
      )}
      <Dialog
        open={closing}
        onClose={() => setClosing(false)}
        title={t("karaoke.room.close")}
        footer={
          <>
            <Button variant="ghost" onClick={() => setClosing(false)}>
              {t("common.cancel")}
            </Button>
            <Button variant="danger" data-autofocus onClick={leaveRoom}>
              {t("karaoke.room.close")}
            </Button>
          </>
        }
      >
        <p>{t("karaoke.room.closeHint")}</p>
      </Dialog>
    </div>
  );
}

/** How long the room is going to last. */
function Left({ endsAt }: { endsAt: number }) {
  const { t } = useTranslation();
  const minutes = useMinutes(endsAt);
  if (minutes === null) return null;
  const soon = minutes < SOON_MINUTES;
  return (
    <span className={s.left} data-soon={soon || undefined}>
      <Icon icon={soon ? TriangleAlert : Clock} size={14} />
      {leftText(t, minutes)}
    </span>
  );
}
