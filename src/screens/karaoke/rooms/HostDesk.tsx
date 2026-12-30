import { MicVocal, Music } from "lucide-react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import type { Room, RoomPerson, SingDifficulty } from "../../../ipc/types";
import { Button } from "../../../ui";
import { Difficulty, Says, SongRow } from "./desk";
import { isOpen, useIsRenewed } from "./invitation";
import { useSeconds } from "./left";
import { isComplete } from "./people";
import { missingIn, readyIn } from "./table";
import { useCover } from "./useCover";
import { clock, missingAloud, missingText } from "./words";

/** For whoever opened the room: the song, how hard it is, and when it begins. */
export function HostDesk({
  room,
  line,
  difficulty,
  starting,
  onPick,
  onDifficulty,
  onStart,
}: {
  room: Room;
  /** in the order in which they are going to sing */
  line: RoomPerson[];
  difficulty: SingDifficulty;
  starting: boolean;
  onPick: () => void;
  onDifficulty: (difficulty: SingDifficulty) => void;
  /** with everybody who sings, or only with those who can */
  onStart: (who: number[]) => void;
}) {
  const { t } = useTranslation();
  const { song, people } = room;
  const cover = useCover(song);
  // One button at a time stands out: with somebody at the door it is the one that lets them in, and
  // with a new invitation, the one that copies it.
  const renewed = useIsRenewed(room);
  const door = isOpen(room) && (room.knocks.length > 0 || renewed);
  const missing = missingIn(people);
  const ready = readyIn(line);
  const away = missing.length === 1 ? missing[0].awayUntil : null;
  const seconds = useSeconds(away);
  if (!song) {
    return (
      <>
        <SongRow title={t("karaoke.room.desk.noSong")} fact={t("karaoke.room.desk.noSongHost")}>
          <Button
            variant={people.length > 1 && !door ? "primary" : "secondary"}
            leadingIcon={Music}
            onClick={onPick}
          >
            {t("karaoke.room.desk.pick")}
          </Button>
        </SongRow>
        <Says>{t(`karaoke.room.desk.${people.length === 1 ? "alone" : "choosing"}`)}</Says>
      </>
    );
  }
  const complete = isComplete(room) && ready.length > 0;
  const start = () => onStart(ready.map((one) => one.id));
  return (
    <>
      <SongRow
        title={song.title}
        cover={cover}
        fact={t("karaoke.room.desk.yours", { time: clock(song.ms) })}
      >
        <Button size="sm" onClick={onPick}>
          {t("karaoke.room.desk.change")}
        </Button>
        <Difficulty value={difficulty} onChange={onDifficulty} />
        <Button
          variant={door ? "secondary" : "primary"}
          leadingIcon={MicVocal}
          disabled={!complete}
          loading={starting}
          onClick={start}
        >
          {t("karaoke.room.desk.start")}
        </Button>
      </SongRow>
      <Says
        aloud={people.length > 1 ? missingAloud(t, missing) : null}
        action={
          missing.length > 0 &&
          people.length - missing.length > 1 &&
          ready.length > 0 && (
            <Button size="sm" variant="ghost" disabled={starting} onClick={start}>
              {missing.length === 1
                ? t("karaoke.room.desk.without", { name: missing[0].name })
                : t("karaoke.room.desk.withoutMany", { count: missing.length })}
            </Button>
          )
        }
      >
        {people.length === 1
          ? t("karaoke.room.desk.alone")
          : missing.length > 0
            ? missingText(t, missing, seconds)
            : orderText(t, ready)}
      </Says>
    </>
  );
}

function orderText(t: TFunction, [first, second]: RoomPerson[]): string {
  if (!first) return t("karaoke.room.desk.nobody");
  if (!second) return t("karaoke.room.desk.solo", { name: first.name });
  return t("karaoke.room.desk.order", { first: first.name, second: second.name });
}
