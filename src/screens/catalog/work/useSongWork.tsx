import { useState } from "react";
import { Clock, MicVocal } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { KaraokePrep, KaraokePrepStage } from "../../../ipc/types";
import { hasKaraoke, useDeps } from "../../../store/deps";
import { toReview, useKaraoke } from "../../../store/karaoke";
import { useNav } from "../../../store/nav";
import { formatEta } from "../../../ui";
import { PrepareDialog } from "../../karaoke/PrepareDialog";
import { PrepNotice } from "../../karaoke/PrepNotice";
import { RunStatus } from "./RunStatus";
import { isStopped, type Work, type WorkRow } from "./work";

type Going = Exclude<KaraokePrepStage, "done" | "error" | "canceled">;

/** A song that is prepared to be sung and, once it is, singing it. */
export function useSongWork({ item, backToRow }: WorkRow): Work {
  const { t } = useTranslation();
  const karaoke = useDeps((st) => hasKaraoke(st.report));
  const song = useKaraoke((st) => st.songs?.find((one) => one.itemId === item.id));
  const run = useKaraoke((st) => st.byItem[item.id]);
  const [asking, setAsking] = useState(false);

  /** How it is going, and how much is left. */
  const status = ({ title, stage, progress, eta }: KaraokePrep) => (
    <RunStatus
      title={title}
      icon={stage === "queued" ? Clock : MicVocal}
      stage={t(`karaoke.stage.${stage as Going}`)}
      progress={progress}
      label={t("karaoke.progressNamed", { title })}
    >
      {eta !== null && t("karaoke.left", { time: formatEta(eta) })}
    </RunStatus>
  );

  const going = run && !isStopped(run) ? run : null;
  return {
    id: "karaoke",
    name: "karaoke",
    going: going && {
      isQueued: going.stage === "queued",
      status: status(going),
      stop: () => void useKaraoke.getState().cancel(going.runId),
    },
    notice: isStopped(run) && (
      <PrepNotice
        run={run}
        url={item.url ?? undefined}
        onChooseLyrics={() => setAsking(true)}
        backToRow={backToRow}
      />
    ),
    start: karaoke &&
      // What was prepared can be sung without the file.
      (item.exists || !!song) && {
        label: t("karaoke.sing"),
        icon: MicVocal,
        onSelect: () => {
          if (song) useNav.getState().openSong(toReview(song) ? "lyrics" : "before", item.id);
          else setAsking(true);
        },
      },
    dialog: <PrepareDialog item={asking ? item : null} onClose={() => setAsking(false)} />,
  };
}
