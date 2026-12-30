// The way into the room of somebody else: the invitation, and the door until the host answers.
import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { ClipboardPaste, DoorOpen } from "lucide-react";
import { Trans, useTranslation } from "react-i18next";
import { readClipboardText } from "../../../../app/native";
import type { ErrorCode, RoomOut } from "../../../../ipc/types";
import { useNav } from "../../../../store/nav";
import { placeOf, useRooms } from "../../../../store/rooms";
import { Button, TextField } from "../../../../ui";
import { QUIET, type Scene } from "../Wings";
import { useReading, type Reading } from "./invitation";
import { LimitScreen, RoomLimit } from "./LimitScreen";
import { MeField } from "./MeField";
import { HeardWarning, Moment, Page, RecordedWarning, Warnings } from "./parts";
import { useArrival } from "./useArrival";
import { useMe, type Me } from "./useMe";
import s from "./entry.module.css";

/** Why somebody is still outside, as the screen tells it. */
type Refusal = "refused" | "full" | "gone" | "unreachable" | "lost" | "failed";

const BY_ROOM: Partial<Record<RoomOut, Refusal>> = {
  refused: "refused",
  full: "full",
  over: "gone",
  lost: "lost",
};
const BY_ERROR: Partial<Record<ErrorCode, Refusal>> = {
  room_not_found: "gone",
  room_invitation: "gone",
  room_unreachable: "unreachable",
};

export function EnterScreen() {
  const { t } = useTranslation();
  const { room, entering, entryError, invited, leave } = useRooms();
  const me = useMe();
  const [text, setText] = useState("");
  const reading = useReading(text);
  const inside = placeOf(room) === "inside";
  useEffect(() => {
    if (inside) useNav.getState().openOnline("room");
  }, [inside]);

  const home = () => useNav.getState().navigate("karaoke");
  /** Nobody waits any more, or nobody needs to know why they could not come in. */
  const stop = () => void leave().catch(() => {});
  const stopAndGo = () => {
    stop();
    home();
  };
  const call = (how: "join" | "callAgain") => {
    const who = me.ask();
    const { join, callAgain } = useRooms.getState();
    // Why it could not be is in the store.
    if (who) void (how === "join" ? join(text.trim(), who) : callAgain(who)).catch(() => {});
  };

  if (entryError?.code === "room_limit") {
    const until = Date.parse(entryError.detail);
    return <LimitScreen host={false} until={until} me={me.who} onLeave={stopAndGo} />;
  }
  const phase = room?.phase;
  if (phase?.kind === "out" && phase.why === "limit") return <RoomLimit />;

  const refusal =
    phase?.kind === "out"
      ? (BY_ROOM[phase.why] ?? "failed")
      : entryError && (BY_ERROR[entryError.code] ?? "failed");
  const waits = !refusal && (entering === "join" || room !== null);
  const scene: Scene = {
    ...QUIET,
    view: "outside",
    outside: { lamp: waits || (!refusal && reading.kind === "good"), who: me.who },
  };
  return (
    <Page
      title={t("karaoke.online.enter")}
      // Whoever goes to look at something else still waits at the door.
      onBack={refusal ? stopAndGo : home}
      scene={scene}
    >
      {waits ? (
        <Moment key="waits" big waits title={t("karaoke.online.door.waiting")}>
          <p role="status">{t("karaoke.online.door.waitingHint")}</p>
          <div className={s.actions}>
            <Button onClick={stop}>{t("common.cancel")}</Button>
          </div>
        </Moment>
      ) : refusal ? (
        <Refused
          key="refused"
          why={refusal}
          onAgain={invited && refusal !== "gone" ? () => call("callAgain") : null}
          onOther={() => {
            setText("");
            stop();
          }}
          onHome={stopAndGo}
        />
      ) : (
        <Invitation
          key="invitation"
          me={me}
          text={text}
          reading={reading}
          onText={setText}
          onEnter={() => call("join")}
        />
      )}
    </Page>
  );
}

function Invitation({
  me,
  text,
  reading,
  onText,
  onEnter,
}: {
  me: Me;
  text: string;
  reading: Reading;
  onText: (text: string) => void;
  onEnter: () => void;
}) {
  const { t } = useTranslation();
  const id = useId();
  const [nothing, setNothing] = useState(false);
  const field = useRef<HTMLInputElement>(null);
  useArrival(field);
  const write = (value: string) => {
    setNothing(false);
    onText(value);
  };
  const paste = async () => {
    const copied = (await readClipboardText())?.trim();
    if (copied) write(copied);
    else setNothing(true);
  };
  const good = reading.kind === "good";
  const enter = (e: FormEvent) => {
    e.preventDefault();
    if (good) onEnter();
  };
  const wrong = nothing
    ? t("karaoke.online.paste.nothing")
    : reading.kind === "incomplete" || reading.kind === "wrong"
      ? t(`karaoke.online.paste.${reading.kind}`)
      : null;
  return (
    <form className={s.columns} onSubmit={enter}>
      <div className={s.main}>
        <div className={s.field}>
          <div className={s.paste}>
            <TextField
              ref={field}
              label={t("karaoke.online.paste.field")}
              // Whoever has it can call at the door: it is not for everybody who sees the screen.
              type="password"
              mono
              fieldClassName={s.grow}
              placeholder={t("karaoke.online.paste.placeholder")}
              value={text}
              spellCheck={false}
              autoComplete="off"
              aria-invalid={wrong ? true : undefined}
              aria-describedby={id}
              onChange={(e) => write(e.target.value)}
            />
            <Button leadingIcon={ClipboardPaste} onClick={() => void paste()}>
              {t("karaoke.online.paste.button")}
            </Button>
          </div>
          {wrong ? (
            <p id={id} className={s.wrong} role="alert">
              {wrong}
            </p>
          ) : (
            <p id={id} className={s.muted} role="status">
              {good ? (
                <Trans
                  i18nKey="karaoke.online.paste.server"
                  values={{ server: reading.server }}
                  components={{ address: <span className={s.address} /> }}
                />
              ) : (
                t("karaoke.online.paste.quiet")
              )}
            </p>
          )}
        </div>
        <MeField me={me} />
        <div className={s.actions}>
          <Button type="submit" variant="primary" leadingIcon={DoorOpen} disabled={!good}>
            {t("karaoke.online.paste.enter")}
          </Button>
        </div>
      </div>
      <aside className={s.aside}>
        <Warnings title={t("karaoke.online.ready.before")}>
          <HeardWarning />
          <RecordedWarning />
        </Warnings>
      </aside>
    </form>
  );
}

function Refused({
  why,
  onAgain,
  onOther,
  onHome,
}: {
  why: Refusal;
  /** null if the same invitation is of no more use */
  onAgain: (() => void) | null;
  onOther: () => void;
  onHome: () => void;
}) {
  const { t } = useTranslation();
  const [title, body] =
    why === "gone"
      ? [t("error.room_not_found.title"), t("error.room_not_found.action")]
      : why === "unreachable"
        ? [t("error.room_unreachable.title"), t("error.room_unreachable.action")]
        : [t(`karaoke.online.door.${why}`), t(`karaoke.online.door.${why}Hint`)];
  return (
    <Moment big title={title}>
      <p role="status">{body}</p>
      <div className={s.actions}>
        <Button variant="primary" onClick={onAgain ?? onOther}>
          {t(onAgain ? "karaoke.online.door.knock" : "karaoke.online.door.other")}
        </Button>
        <Button variant="ghost" onClick={onHome}>
          {t("karaoke.back")}
        </Button>
      </div>
    </Moment>
  );
}
