import { CircleCheck, Download, LoaderCircle } from "lucide-react";
import { useTranslation } from "react-i18next";
import { currentLocale } from "../../../i18n";
import { api } from "../../../ipc/commands";
import type { KaraokePrepStage, Room, RoomSong } from "../../../ipc/types";
import { useKaraoke } from "../../../store/karaoke";
import { useNav } from "../../../store/nav";
import { Button, ErrorNotice, Icon, ProgressBar, formatDuration, formatPercent } from "../../../ui";
import { useErrorFixes } from "../../shared/errorFixes";
import { formatPoints } from "../points";
import { Difficulty, Says, SongRow } from "./desk";
import { useSeconds } from "./left";
import { hostOf, isReady, personOf } from "./people";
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
  const seconds = useSeconds(host?.awayUntil ?? null);
  const name = host?.name ?? "";
  const mine = personOf(room, room.me);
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
  const get = () => ask(api.roomGetSong());
  const known = song.itemId !== null;
  const gets = kind === "missing" && (known || song.gettable);
  const turn = room.playing ? room.turns[nowIn(room.turns)] : undefined;
  const aloud = () => {
    if (turn && kind !== "ready") {
      return turn.state === "singing" ? t("karaoke.room.sing.sings", { name: turn.name }) : null;
    }
    return host && host.awayUntil !== null ? t("karaoke.room.sing.gone", { name }) : null;
  };
  const says = () => {
    // Without a copy that goes along, they are not heard: what they do is told.
    if (turn && kind !== "ready") {
      return turn.state === "singing"
        ? t("karaoke.room.guest.singing", {
            name: turn.name,
            points: formatPoints(turn.score?.points ?? 0),
          })
        : t("karaoke.room.guest.begins", { name: turn.name });
    }
    if (host && host.awayUntil !== null) {
      return t("karaoke.room.guest.hostAway", { name, time: formatDuration(seconds ?? 0) });
    }
    switch (kind) {
      case "missing":
        if (known) return t("karaoke.room.guest.prepareHint");
        return t(`karaoke.room.guest.${song.gettable ? "getHint" : "byHand"}`, {
          site: siteName(song.site),
        });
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
        {gets && (
          <Button variant="primary" leadingIcon={Download} onClick={get}>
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
      {song.error && kind === "missing" ? (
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
