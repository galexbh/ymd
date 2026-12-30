// Opens a room and, before that, puts the server of the person where it goes. It is also where that
// server is brought up to date or taken away: it is the same way, with other words.
import { useEffect, useRef } from "react";
import { ExternalLink, UsersRound } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { RoomServer } from "../../../../ipc/types";
import { useNav } from "../../../../store/nav";
import { isOpen, useRooms } from "../../../../store/rooms";
import { Button, Notice, Skeleton } from "../../../../ui";
import { RoomError } from "../RoomError";
import { LAMPS } from "../plan";
import { QUIET, type Scene } from "../Wings";
import { Leftover } from "./Leftover";
import { LimitScreen } from "./LimitScreen";
import { Making } from "./Making";
import { MeField } from "./MeField";
import { Accounts, ByHand, InBrowser } from "./Permission";
import { HeardWarning, Moment, Page, Warnings, WideWarning } from "./parts";
import { lampsOf, stepsOf, type Step } from "./progress";
import { useMe, type Me } from "./useMe";
import s from "./entry.module.css";

const home = () => useNav.getState().navigate("karaoke");

export function CreateScreen() {
  const { t } = useTranslation();
  const { room, server, serverError, errand, reached, byHand, entering, entryError, loadServer } =
    useRooms();
  const me = useMe();
  useEffect(() => void loadServer(), [loadServer]);

  const there = isOpen(room);
  useEffect(() => {
    if (there) useNav.getState().openOnline("room");
  }, [there]);

  const enter = () => {
    const { open, entering: already } = useRooms.getState();
    if (already) return;
    const who = me.ask();
    // Without a name, or if the room does not open, it is asked for from the place that is ready.
    const back = () => useRooms.setState({ errand: null });
    if (who) open(who).catch(back);
    else back();
  };
  const state = server?.state;
  const isReady = state?.kind === "ready";
  // The room is what the server was for. If it does not open, somebody has to ask for it again.
  const goesOn =
    isReady && errand === "make" && !server!.leftover && !entering && !entryError && !there;
  const latest = useRef(enter);
  useEffect(() => void (latest.current = enter));
  useEffect(() => {
    if (goesOn) latest.current();
  }, [goesOn]);

  if (entryError?.code === "room_limit") {
    return <LimitScreen host until={Date.parse(entryError.detail)} me={me.who} onLeave={home} />;
  }

  const steps = server ? stepsOf(server, { errand, reached, byHand }) : [];
  const working = state?.kind === "making" || state?.kind === "failed";
  const lamps = working ? lampsOf(steps, errand === "remove") : isReady ? LAMPS : 0;
  const all = lamps === LAMPS;
  const scene: Scene = {
    ...QUIET,
    people: [{ id: 0, who: me.who, lit: true, bright: true, away: false }],
    lamps,
    curtain: all ? "open" : "shut",
    door: all ? "open" : "shut",
  };
  const title =
    errand === "remove"
      ? t("karaoke.online.server.remove")
      : errand === "update"
        ? t("karaoke.online.server.updating")
        : t("karaoke.online.create");
  return (
    <Page title={title} onBack={home} scene={scene}>
      {serverError && (
        <RoomError
          code={serverError.code}
          detail={serverError.detail}
          actions={
            server
              ? undefined
              : [{ label: t("common.retry"), primary: true, onClick: () => void loadServer() }]
          }
        />
      )}
      {server ? (
        <Stage server={server} steps={steps} me={me} onEnter={enter} />
      ) : (
        !serverError && <Skeleton count={3} />
      )}
    </Page>
  );
}

function cancel() {
  const { errand, cancelServer } = useRooms.getState();
  void cancelServer();
  // They came from the list of songs to do only this.
  if (errand === "update" || errand === "remove") home();
}

/** What there is to do now with the server, or in the place that is ready. */
function Stage({
  server,
  steps,
  me,
  onEnter,
}: {
  server: RoomServer;
  steps: Step[];
  me: Me;
  onEnter: () => void;
}) {
  const errand = useRooms((st) => st.errand);
  const { state, page, leftover, signsIn } = server;
  const isReady = state.kind === "ready";
  if (state.kind === "making") {
    if (state.step === "browser") return <InBrowser page={page} onCancel={cancel} />;
    if (state.step === "token") return <ByHand page={page} onCancel={cancel} />;
    if (state.step === "choice") return <Accounts server={server} onCancel={cancel} />;
  }
  const opens = isReady && errand === "make" && !leftover;
  if (state.kind === "making" || state.kind === "failed" || opens) {
    return <Making server={server} steps={steps} onCancel={cancel} />;
  }
  const aside = errand === "update" || errand === "remove" ? errand : null;
  if (leftover) return <Leftover server={server} onGo={isReady && !aside ? onEnter : null} />;
  // Neither of the two is done if it was canceled.
  if (aside === "update" && isReady && !state.outdated) return <Finished errand={aside} />;
  if (aside === "remove" && !isReady) return <Finished errand={aside} />;
  if (!isReady) return <Before me={me} signsIn={signsIn} />;
  return <Ready me={me} outdated={state.outdated} signsIn={signsIn} onEnter={onEnter} />;
}

/** The first time: what it is, what it needs, and what is being accepted. */
function Before({ me, signsIn }: { me: Me } & Pick<RoomServer, "signsIn">) {
  const { t } = useTranslation();
  const connect = (byHand: boolean) => () => {
    // The room opens by itself in the end, and they have to be somebody by then.
    if (me.ask()) void useRooms.getState().makeServer(null, byHand);
  };
  return (
    <Moment
      title={t("karaoke.online.before.title")}
      aside={
        <Warnings title={t("karaoke.online.before.accept")}>
          <WideWarning byHand={!signsIn} />
          <HeardWarning />
        </Warnings>
      }
    >
      <p>{t(signsIn ? "karaoke.online.before.body" : "karaoke.online.before.bodyByHand")}</p>
      <p className={s.muted}>{t("karaoke.online.before.account")}</p>
      <MeField me={me} />
      <div className={s.actions}>
        <Button
          variant="primary"
          trailingIcon={signsIn ? ExternalLink : undefined}
          onClick={connect(!signsIn)}
        >
          {t("karaoke.online.before.connect")}
        </Button>
        {signsIn && (
          <Button variant="ghost" onClick={connect(true)}>
            {t("karaoke.online.before.byHand")}
          </Button>
        )}
      </div>
    </Moment>
  );
}

/** There is a server: only who comes in is left to say. */
function Ready({
  me,
  outdated,
  signsIn,
  onEnter,
}: {
  me: Me;
  outdated: boolean;
  signsIn: boolean;
  onEnter: () => void;
}) {
  const { t } = useTranslation();
  const { entering, entryError: error, makeServer, updateServer } = useRooms();
  // Somebody took it away in Cloudflare: it is put there again, with another permission.
  const missing = error?.code === "room_server_missing";
  return (
    <Moment
      title={t("karaoke.online.ready.title")}
      aside={
        <>
          <Warnings title={t("karaoke.online.ready.before")}>
            {missing && <WideWarning byHand={!signsIn} />}
            <HeardWarning />
          </Warnings>
          {outdated && !error && (
            <Notice
              live={false}
              title={t("karaoke.online.outdated.title")}
              actions={[
                {
                  label: t("karaoke.online.outdated.action"),
                  variant: "secondary",
                  onClick: () => void updateServer(),
                },
              ]}
            >
              {t("karaoke.online.outdated.body")}
            </Notice>
          )}
        </>
      }
    >
      <p>{t("karaoke.online.ready.body")}</p>
      {error && (
        <RoomError
          code={error.code}
          detail={error.detail}
          actions={
            missing
              ? [
                  {
                    label: t("karaoke.online.before.connect"),
                    primary: true,
                    onClick: () => void makeServer(),
                  },
                ]
              : undefined
          }
        />
      )}
      <MeField me={me} />
      <div className={s.actions}>
        <Button
          variant="primary"
          leadingIcon={UsersRound}
          loading={entering !== null}
          onClick={onEnter}
        >
          {t("karaoke.online.create")}
        </Button>
      </div>
    </Moment>
  );
}

function Finished({ errand }: { errand: "update" | "remove" }) {
  const { t } = useTranslation();
  return (
    <Moment title={t(`karaoke.online.finished.${errand}`)}>
      <p>{t(`karaoke.online.finished.${errand}Hint`)}</p>
      <div className={s.actions}>
        <Button variant="primary" onClick={home}>
          {t("karaoke.back")}
        </Button>
      </div>
    </Moment>
  );
}
