// What is said over the stage of a room while the song does not go on: whose turn it is, who is
// waited for, and what it means to leave.
import { useId, type ReactNode } from "react";
import { Mic, MicVocal, Play, SkipForward } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { CommandError, RoomTurn, SingState } from "../../../ipc/types";
import { isClean, microphoneOf, useSinging } from "../../../store/singing";
import { Button, Icon, Switch, formatDuration } from "../../../ui";
import { useErrorFixes } from "../../shared/errorFixes";
import { RoomError } from "./RoomError";
import { MicLevel } from "../MicLevel";
import { formatPoints } from "../points";
import { Sheet } from "../Sheet";
import { useSeconds } from "./left";
import k from "../sing.module.css";
import s from "./singing.module.css";

/** What the last one did, to begin with. */
function useDid(before: RoomTurn | undefined): string | null {
  const { t } = useTranslation();
  if (!before?.score) return null;
  return t("karaoke.room.sing.did", {
    name: before.name,
    points: formatPoints(before.score.points),
  });
}

/** The own turn, before it begins. The microphone is open to look at it, as in **Antes de cantar**,
 * and nobody is heard yet. */
export function MyTurn({
  before,
  muted,
  warns,
  ready,
  onMute,
  onStart,
  onPass,
}: {
  before: RoomTurn | undefined;
  muted: boolean;
  /** it is the first time that somebody is going to hear them */
  warns: boolean;
  /** what it is sung with is here */
  ready: boolean;
  onMute: (muted: boolean) => void;
  onStart: () => void;
  onPass: () => void;
}) {
  const { t } = useTranslation();
  const microphone = useSinging(microphoneOf);
  const clean = useSinging(isClean);
  const did = useDid(before);
  const about = useId();
  const heard = warns ? "warning" : muted ? "unheard" : "heard";
  return (
    <Sheet title={t("karaoke.room.sing.yourTurn")} about={about}>
      <p id={about}>
        {did ?? t("karaoke.room.sing.first")} {t(`karaoke.room.sing.${heard}`)}
      </p>
      <div className={s.ready}>
        <div className={s.test}>
          <Icon icon={Mic} size={18} />
          <div>
            <MicLevel microphone={microphone} clean={clean} on onRetry={() => {}} />
          </div>
        </div>
        <Switch
          checked={muted}
          onChange={onMute}
          label={t("karaoke.room.voice.mute")}
          description={t("karaoke.room.voice.muteHint")}
        />
      </div>
      <div className={k.answers}>
        <Button
          data-autofocus
          variant="primary"
          leadingIcon={MicVocal}
          loading={!ready}
          onClick={onStart}
        >
          {t("karaoke.room.sing.start")}
        </Button>
        <Button onClick={onPass}>{t("karaoke.room.sing.pass")}</Button>
      </div>
    </Sheet>
  );
}

/** Only whoever opened the room can go on without somebody. */
function Skip({ children, onSkip }: { children: string; onSkip: (() => void) | null }) {
  if (!onSkip) return null;
  return (
    <div className={k.answers}>
      <Button data-autofocus leadingIcon={SkipForward} onClick={onSkip}>
        {children}
      </Button>
    </div>
  );
}

export function TheirTurn({
  turn,
  before,
  sung,
  onSkip,
}: {
  turn: RoomTurn;
  before: RoomTurn | undefined;
  /** They were singing when they lost the connection. Null when nobody here knows: what is said is
   * true of both. */
  sung: boolean | null;
  onSkip: (() => void) | null;
}) {
  const { t } = useTranslation();
  const { name } = turn;
  const did = useDid(before);
  return (
    <Sheet title={t("karaoke.room.sing.theirTurn", { name })}>
      <p>
        {sung ? (
          t("karaoke.room.sing.back", { name })
        ) : (
          <>
            {did} {t(`karaoke.room.sing.${sung === null ? "whenever" : "waits"}`, { name })}
          </>
        )}
      </p>
      <Skip onSkip={onSkip}>{t("karaoke.room.sing.skip")}</Skip>
    </Sheet>
  );
}

/** Whoever has the turn lost the connection. */
export function Gone({
  turn,
  until,
  next,
  me,
  onSkip,
}: {
  turn: RoomTurn;
  until: number;
  next: RoomTurn | undefined;
  me: number;
  onSkip: (() => void) | null;
}) {
  const { t } = useTranslation();
  const time = formatDuration(useSeconds(until) ?? 0);
  return (
    <Sheet title={t("karaoke.room.sing.gone", { name: turn.name })}>
      <p>{t("karaoke.room.sing.goneHint", { time })}</p>
      <Skip onSkip={onSkip}>
        {!next
          ? t("karaoke.room.sing.goOnToResults")
          : next.who === me
            ? t("karaoke.room.sing.goOnWithMe")
            : t("karaoke.room.sing.goOnWith", { name: next.name })}
      </Skip>
    </Sheet>
  );
}

/** Somebody else is in pause, or is not heard. */
export function TheirPause({
  name,
  why,
  onSkip,
}: {
  name: string;
  why: SingState["why"];
  onSkip: (() => void) | null;
}) {
  const { t } = useTranslation();
  return (
    <Sheet above title={t("karaoke.screen.paused")}>
      <p>{t(`karaoke.room.sing.${why === "waiting" ? "late" : "paused"}`, { name })}</p>
      <Skip onSkip={onSkip}>{t("karaoke.room.sing.skip")}</Skip>
    </Sheet>
  );
}

/** The own song stopped. The others wait. */
export function MyPause({
  why,
  host,
  onGoOn,
  onGiveUp,
  onLeave,
}: {
  /** `cut`: the connection was lost, and it is back */
  why: SingState["why"] | "cut";
  host: boolean;
  onGoOn: () => void;
  onGiveUp: () => void;
  onLeave: () => void;
}) {
  const { t } = useTranslation();
  const about = useId();
  const deaf = why === "microphone" || why === "permission";
  const says = {
    microphone: () => t("karaoke.room.sing.noMicrophone"),
    permission: () => t("karaoke.room.sing.noPermission"),
    output: () => t("karaoke.screen.why.output"),
    silence: () => t("karaoke.screen.why.silence"),
    waiting: () => t("karaoke.room.sing.waitFor"),
    asked: () => t("karaoke.room.sing.waitFor"),
    cut: () => t("karaoke.room.sing.cut"),
  }[why ?? "asked"]();
  return (
    <Sheet above title={t("karaoke.screen.paused")} about={about}>
      <p id={about}>{says}</p>
      <div className={k.answers}>
        <Button data-autofocus variant="primary" leadingIcon={deaf ? Mic : Play} onClick={onGoOn}>
          {t(`karaoke.screen.${deaf ? "retry" : "resume"}`)}
        </Button>
        <Button onClick={onGiveUp}>{t("karaoke.room.sing.giveUp")}</Button>
        <Button onClick={onLeave}>{t(`karaoke.room.${host ? "close" : "leave"}`)}</Button>
      </div>
    </Sheet>
  );
}

/** Leaving is said before: to come back, somebody has to open the door again, and without who opened
 * it there is no room. */
export function Leaving({
  host,
  onStay,
  onLeave,
}: {
  host: boolean;
  onStay: () => void;
  onLeave: () => void;
}) {
  const { t } = useTranslation();
  const about = useId();
  const what = host ? "closing" : "leaving";
  return (
    <Sheet above title={t(`karaoke.room.sing.${what}`)} about={about}>
      <p id={about}>{t(`karaoke.room.sing.${what}Hint`)}</p>
      <div className={k.answers}>
        <Button data-autofocus variant="primary" onClick={onStay}>
          {t("karaoke.room.sing.stay")}
        </Button>
        <Button onClick={onLeave}>{t(`karaoke.room.${host ? "close" : "leave"}`)}</Button>
      </div>
    </Sheet>
  );
}

/** The song can't be opened here, for the own turn or to hear somebody. */
export function Broken({
  error,
  onRetry,
  onGiveUp,
}: {
  error: CommandError;
  /** only for the own turn */
  onRetry?: () => void;
  onGiveUp?: () => void;
}): ReactNode {
  const { t } = useTranslation();
  const fixes = useErrorFixes();
  return (
    <div className={k.scrim}>
      <div className={k.failed}>
        <RoomError
          code={error.code}
          detail={error.detail || undefined}
          actions={[
            ...fixes(error.code, onRetry),
            ...(onGiveUp ? [{ label: t("karaoke.room.sing.giveUp"), onClick: onGiveUp }] : []),
          ]}
        />
      </div>
    </div>
  );
}
