import { useTranslation } from "react-i18next";
import { Music } from "lucide-react";
import type { KaraokeSong } from "../../../ipc/types";
import { useKaraoke } from "../../../store/karaoke";
import { Dialog, Thumb } from "../../../ui";
import { clock } from "./words";
import s from "./room.module.css";

/** The songs of Karaoke that can be sung in a room, and those that have nobody to compare who sings with. */
export function Picker({
  onChoose,
  onClose,
}: {
  onChoose: (itemId: number) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const songs = useKaraoke((st) => st.songs) ?? [];
  const fit = songs.filter((song) => song.hasVoice);
  const others = songs.filter((song) => !song.hasVoice);
  return (
    <Dialog open onClose={onClose} title={t("karaoke.room.pick.title")}>
      {songs.length === 0 && (
        <>
          <p>{t("karaoke.room.pick.none")}</p>
          <p className={s.quiet}>{t("karaoke.room.pick.noneHint")}</p>
        </>
      )}
      <ul className={s.picker}>
        {fit.map((song, i) => (
          <li key={song.itemId}>
            <button
              type="button"
              data-autofocus={i === 0 || undefined}
              onClick={() => onChoose(song.itemId)}
            >
              <Row song={song} says={clock(song.ms)} />
            </button>
          </li>
        ))}
        {others.map((song) => (
          <li key={song.itemId} data-unfit>
            <Row song={song} says={t("karaoke.room.pick.voiceless")} />
          </li>
        ))}
      </ul>
    </Dialog>
  );
}

const Row = ({ song, says }: { song: KaraokeSong; says: string }) => (
  <>
    <Thumb src={song.thumbnail} width="2.75rem" fallback={Music} className={s.cover} />
    <span className={s.songText}>
      <b>{song.title}</b>
      <span>{says}</span>
    </span>
  </>
);
