// What can be done with a file of the catalog. Each kind is described once, in a file next to this
// one: what starts it, what is said while it goes, what stops it and the notice it leaves. The row
// shows them all in the same way, and knows nothing of any of them.
import type { ReactNode } from "react";
import type { HistoryItem } from "../../../ipc/types";
import type { MenuItem } from "../../../ui";

interface Going {
  isQueued: boolean;
  /** what it is doing, in place of the path of the file */
  status: ReactNode;
  stop: () => void;
}

export interface Work {
  id: "transcript" | "separation" | "karaoke" | "send";
  /** its texts: `cancel` and `cancelNamed` */
  name: "transcript" | "transcript.captioned" | "separate" | "karaoke" | "telegram.send";
  /** null unless it is being done, or waits its turn */
  going: Going | null;
  /** it failed, or asks something: what happened and what to do. Or null. */
  notice: ReactNode;
  /** what it did before, for the menu of the row */
  made?: MenuItem | false;
  /** what starts it in that menu, if it can be started */
  start: MenuItem | false | null;
  /** what it asks before it starts */
  dialog?: ReactNode;
}

export const isGoing = (work: Work): work is Work & { going: Going } => work.going !== null;

/** Everything that a kind has to know of its row. */
export interface WorkRow {
  item: HistoryItem;
  /** Moves the focus to the entry, since answering a notice takes it away. */
  backToRow: () => void;
}

/** It failed or asks something: a notice under the row says it. */
export const isStopped = <T extends { stage: string }>(
  run: T | undefined,
): run is T & { stage: "error" | "conflict" } =>
  run?.stage === "error" || run?.stage === "conflict";
