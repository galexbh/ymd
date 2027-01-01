import { useSendWork } from "./useSendWork";
import { useSeparationWork } from "./useSeparationWork";
import { useSongWork } from "./useSongWork";
import { useTranscriptWork } from "./useTranscriptWork";
import { isGoing, type WorkRow } from "./work";

/** All that can be done with a file, in the order its row shows it. */
export function useWorks(row: WorkRow) {
  const transcript = useTranscriptWork(row);
  const separation = useSeparationWork(row);
  const song = useSongWork(row);
  const send = useSendWork(row);
  // The first of these at work is the one that the button of the row cancels.
  const going = [separation, transcript, song, send].filter(isGoing);
  return {
    works: [transcript, separation, song, send],
    /** Some can wait their turn: that button is not for them unless there are only those. */
    atWork: going.find((work) => !work.going.isQueued) ?? going[0] ?? null,
  };
}
