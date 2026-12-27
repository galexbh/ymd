// Transcripts: the runs under way, waiting for an answer or failed, by catalog entry. A finished
// or canceled run leaves the list; that a file has its text is in the catalog entry itself.
import { create } from "zustand";
import { api, toCommandError } from "../ipc/commands";
import { events } from "../ipc/events";
import type { TranscriptJob } from "../ipc/types";
import { settleListeners } from "./listen";

type TranscriptListener = (job: TranscriptJob, prev: TranscriptJob | undefined) => void;
const listeners = new Set<TranscriptListener>();

/** Called on every update, after the store has it. Returns the cleanup. */
export function onTranscriptChange(fn: TranscriptListener): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

interface TranscriptsState {
  byItem: Record<number, TranscriptJob>;
  /** Resolves once the backend has it; the updates arrive as events. */
  start: (itemId: number, language: string | null) => Promise<void>;
  resolve: (runId: string, replace: boolean) => Promise<void>;
  /** stops a run, or dismisses one that failed */
  cancel: (runId: string) => Promise<void>;
  apply: (job: TranscriptJob) => void;
  load: () => Promise<void>;
}

export const useTranscripts = create<TranscriptsState>((set, get) => ({
  byItem: {},

  start: async (itemId, language) => {
    await api.transcriptStart({ itemId, language });
  },

  resolve: async (runId, replace) => {
    try {
      await api.transcriptResolve(runId, replace);
    } catch {
      // it was answered or dropped meanwhile
      await get().load();
    }
  },

  cancel: (runId) => api.transcriptCancel(runId),

  apply: (job) => {
    const { byItem } = get();
    const prev = byItem[job.itemId];
    if (job.stage === "done" || job.stage === "canceled") {
      if (prev?.runId === job.runId) {
        const { [job.itemId]: _gone, ...rest } = byItem;
        set({ byItem: rest });
      }
    } else {
      set({ byItem: { ...byItem, [job.itemId]: job } });
    }
    listeners.forEach((fn) => fn(job, prev?.runId === job.runId ? prev : undefined));
  },

  load: async () => {
    try {
      const runs = await api.transcriptsList();
      set({ byItem: Object.fromEntries(runs.map((r) => [r.itemId, r])) });
    } catch (e) {
      console.error("ymd: could not read the transcripts", toCommandError(e).detail);
    }
  },
}));

export async function connectTranscripts(): Promise<() => void> {
  const [off] = await settleListeners([
    events.onTranscriptUpdate((job) => useTranscripts.getState().apply(job)),
  ]);
  await useTranscripts.getState().load();
  return off;
}

export function resetTranscriptsStore() {
  listeners.clear();
  useTranscripts.setState({ byItem: {} });
}
