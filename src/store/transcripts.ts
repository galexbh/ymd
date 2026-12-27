// Transcripts: the runs under way, waiting for an answer or failed, by catalog entry. A finished
// or canceled run leaves the list; that a file has its text is in the catalog entry itself.
import { create } from "zustand";
import { api, toCommandError } from "../ipc/commands";
import { events } from "../ipc/events";
import type { TranscribeRequest, TranscriptJob } from "../ipc/types";
import { useDeps } from "./deps";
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
  /** runs that go on by themselves once the transcriber is installed, by catalog entry */
  waiting: Record<number, string>;
  /** Resolves once the backend has it; the updates arrive as events. */
  start: (req: TranscribeRequest) => Promise<void>;
  /** The same again. What was going to be made on this computer doesn't ask the site twice. */
  retry: (run: TranscriptJob) => Promise<void>;
  /** Installs the transcriber a run needs, and goes on with it. */
  installAndRetry: (run: TranscriptJob) => Promise<void>;
  resolve: (runId: string, replace: boolean) => Promise<void>;
  /** stops a run, or dismisses one that failed */
  cancel: (runId: string) => Promise<void>;
  apply: (job: TranscriptJob) => void;
  load: () => Promise<void>;
}

export const useTranscripts = create<TranscriptsState>((set, get) => ({
  byItem: {},
  waiting: {},

  start: async (req) => {
    await api.transcriptStart(req);
  },

  retry: ({ itemId, language, source }) =>
    get().start({ itemId, language, useCaptions: source !== "local" }),

  installAndRetry: async (run) => {
    const { itemId, runId } = run;
    set({ waiting: { ...get().waiting, [itemId]: runId } });
    try {
      const ready = await useDeps.getState().install("transcriber");
      // It may have been dismissed, or started again, meanwhile.
      if (ready && get().byItem[itemId]?.runId === runId) await get().retry(run);
    } finally {
      const { [itemId]: _done, ...waiting } = get().waiting;
      set({ waiting });
    }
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
  useTranscripts.setState({ byItem: {}, waiting: {} });
}

/** Whether something uses the transcriber or may still need it: its files can't be changed. */
export const needsTranscriber = (byItem: Record<number, TranscriptJob>) =>
  Object.values(byItem).some((r) =>
    ["queued", "captions", "audio", "transcribing"].includes(r.stage),
  );
