import { useEffect, useRef, useState } from "react";
import { CircleCheck, Download, LoaderCircle } from "lucide-react";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../../i18n";
import type { KaraokePrepStage, Room, RoomSong } from "../../../ipc/types";
import { useDeps } from "../../../store/deps";
import { useKaraoke } from "../../../store/karaoke";
import { useNav } from "../../../store/nav";
import { useRoomStage } from "../../../store/roomStage";
import {
  Button,
  ErrorNotice,
  Icon,
  ProgressBar,
  formatBytes,
  formatDuration,
  formatPercent,
} from "../../../ui";
import { AddonNotice } from "../../catalog/Notices";
import { useErrorFixes } from "../../shared/errorFixes";
import { formatPoints } from "../points";
import { Difficulty, Says, SongRow } from "./desk";
import { getSong, separatorSize } from "./getSong";
import { useSeconds } from "./left";
import { hostOf, isAway, isReady, personOf } from "./people";
import { nowIn } from "./table";
import { useCover } from "./useCover";
import { clock, listed, siteName } from "./words";
import s from "./room.module.css";

/** For whoever came: the song that was chosen, and how their copy goes. */
export function GuestDesk({ room, ask }: { room: Room; ask: (order: Promise<void>) => void }) {
  const { t } = useTranslation();
  const { song, difficulty } = room;
  const cover = useCover(song);
  const fixes = useErrorFixes();
  const host = hostOf(room);
  const name = host?.name ?? "";
  const mine = personOf(room, room.me);
  /** Without a copy that goes along, nobody is heard: what they do is told. */
  const turn =
    room.playing && mine?.copy.kind !== "ready" ? room.turns[nowIn(room.turns)] : undefined;
  /** who everybody waits for, if they lost the connection */
  const other = (turn && personOf(room, turn.who)) ?? host;
  const gone = other && isAway(other) ? other : null;
  const seconds = useSeconds(gone?.awayUntil ?? null);
  const bytes = useDeps((st) => separatorSize(st.report));
  const failed = useDeps((st) => !!st.errors.separator);
  const installing = useRoomStage((st) => st.installing);
  /** it was asked for here: an install that failed before is of no use to know */
  const [tried, setTried] = useState(false);
  const getter = useRef<HTMLButtonElement>(null);
  const toGetter = () => getter.current?.focus();
  /** What was pressed to stop goes away, and what it brings back is not there yet. */
  const stopped = useRef(false);
  useEffect(() => {
    if (installing || !stopped.current) return;
    stopped.current = false;
    getter.current?.focus();
  }, [installing]);
  if (!mine) return null;
  const { kind } = mine.copy;
  if (!song) {
    return (
      <>
        <SongRow
          title={t("karaoke.room.desk.noSong")}
          fact={t("karaoke.room.desk.noSongGuest", { name })}
        />
        <Says>{t("karaoke.room.guest.waiting", { name })}</Says>
      </>
    );
  }
  const get = () => {
    setTried(true);
    ask(getSong());
  };
  const known = song.itemId !== null;
  const gets = kind === "missing" && (known || song.gettable);
  const aloud = () => {
    if (gone) return t("karaoke.room.sing.gone", { name: gone.name });
    return turn?.state === "singing" ? t("karaoke.room.sing.sings", { name: turn.name }) : null;
  };
  const says = () => {
    if (gone) {
      return t(`karaoke.room.${gone === host ? "guest.hostAway" : "desk.away"}`, {
        name: gone.name,
        time: formatDuration(seconds ?? 0),
      });
    }
    if (turn) {
      return turn.state === "singing"
        ? t("karaoke.room.guest.singing", {
            name: turn.name,
            points: formatPoints(turn.score?.points ?? 0),
          })
        : t("karaoke.room.guest.begins", { name: turn.name });
    }
    switch (kind) {
      case "missing": {
        const [site, size] = [siteName(song.site), formatBytes(bytes ?? 0, currentLocale())];
        if (known)
          return t(`karaoke.room.guest.${bytes ? "prepareWith" : "prepareHint"}`, { size });
        if (!song.gettable) return t("karaoke.room.guest.byHand", { site });
        return t(`karaoke.room.guest.${bytes ? "getWith" : "getHint"}`, { site, size });
      }
      case "preparing":
      case "checking":
        return t(`karaoke.room.guest.${kind}`);
      case "other":
        return t("karaoke.room.guest.other", { name });
      case "ready": {
        const missing = room.people.filter((one) => !isReady(one)).map((one) => one.name);
        if (missing.length === 0) return t("karaoke.room.guest.ready", { name });
        const names = listed(missing);
        const which = missing.length === 1 ? "guest.missing" : "desk.many";
        return t("karaoke.room.guest.others", { missing: t(`karaoke.room.${which}`, { names }) });
      }
    }
  };
  return (
    <>
      <SongRow
        title={song.title}
        cover={cover}
        fact={t("karaoke.room.desk.chosenBy", { time: clock(song.ms), name })}
      >
        <Difficulty value={difficulty} />
        {gets && !installing && (
          <Button ref={getter} variant="primary" leadingIcon={Download} onClick={get}>
            {t(`karaoke.room.guest.${known ? "prepare" : "get"}`)}
          </Button>
        )}
        {kind === "other" && (
          <Button variant="primary" onClick={() => useNav.getState().navigate("catalog")}>
            {t("karaoke.room.guest.catalog")}
          </Button>
        )}
        {mine.copy.kind === "preparing" && <Preparing song={song} progress={mine.copy.progress} />}
        {(kind === "ready" || kind === "checking") && (
          <p className={s.got}>
            <Icon icon={kind === "ready" ? CircleCheck : LoaderCircle} size={16} />
            {t(`karaoke.room.state.${kind}`)}
          </p>
        )}
      </SongRow>
      {gets && bytes && (installing || (tried && failed)) ? (
        <AddonNotice
          id="separator"
          about={song.title}
          title={t("error.separator_missing.title")}
          working={installing ? t("karaoke.install.working") : null}
          ready={null}
          onInstall={get}
          onGiveUp={() => {
            stopped.current = true;
            ask(useDeps.getState().cancel("separator"));
          }}
          onDismiss={() => setTried(false)}
          backToRow={toGetter}
        >
          {null}
        </AddonNotice>
      ) : song.error && kind === "missing" ? (
        <ErrorNotice
          code={song.error.code}
          detail={song.error.detail || undefined}
          actions={fixes(song.error.code, get)}
        />
      ) : (
        <Says aloud={aloud()}>{says()}</Says>
      )}
    </>
  );
}

type LiveStage = Exclude<KaraokePrepStage, "done" | "error" | "canceled">;
const isLive = (stage: KaraokePrepStage): stage is LiveStage =>
  stage !== "done" && stage !== "error" && stage !== "canceled";

/** How the own copy goes. What it is doing now is known once it is in the catalog. */
function Preparing({ song, progress }: { song: RoomSong; progress: number | null }) {
  const { t } = useTranslation();
  const run = useKaraoke((st) => (song.itemId === null ? undefined : st.byItem[song.itemId]));
  const stage = run && isLive(run.stage) ? run.stage : null;
  const doing = stage ? t(`karaoke.stage.${stage}`) : t("karaoke.room.guest.downloading");
  return (
    <div className={s.mine}>
      <p>
        {doing}
        {progress !== null && ` · ${formatPercent(progress, currentLocale())}`}
      </p>
      <ProgressBar fraction={progress} label={t("karaoke.room.guest.progress")} />
    </div>
  );
}
