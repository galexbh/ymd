// What the preparation of a song has to say when it ends: see `runNotice.ts`.
import i18n from "../i18n";
import type { KaraokePrep } from "../ipc/types";
import { onPrepChange, toReview, useKaraoke } from "../store/karaoke";
import { useNav } from "../store/nav";
import { tellRun } from "./runNotice";

function announce(run: KaraokePrep, prev: KaraokePrep | undefined) {
  if (prev?.stage === run.stage) return;
  if (run.stage === "done") void announceSong(run);
  if (run.stage !== "error") return;
  // It goes on by itself, with what was missing.
  if (useKaraoke.getState().waiting[run.itemId] === run.runId) return;
  const { title } = run;
  tellRun(
    {
      tone: "error",
      title: i18n.t("toast.karaokeFailed", { title }),
      body: i18n.t(`error.${run.error?.code ?? "karaoke_failed"}.title`),
    },
    run.stage,
    [],
    "karaoke",
  );
}

/** Whether it can be sung or its lyrics have to be looked at first, only the song knows. */
async function announceSong({ itemId, title: body }: KaraokePrep) {
  await useKaraoke.getState().loadSongs();
  const song = useKaraoke.getState().songs?.find((one) => one.itemId === itemId);
  // It was removed meanwhile.
  if (!song) return;
  const review = toReview(song);
  const kind = review ? "lyrics" : "before";
  tellRun(
    {
      tone: review ? "info" : "success",
      title: i18n.t(review ? "toast.karaokeReview" : "toast.karaokeDone"),
      body,
    },
    "done",
    [
      {
        label: i18n.t(review ? "karaoke.review" : "karaoke.sing"),
        onClick: () => useNav.getState().openSong(kind, itemId),
      },
    ],
    "karaoke",
  );
}

/** Wires the notices to the karaoke store. Returns the cleanup. */
export const connectKaraokeNotice = () => onPrepChange(announce);
