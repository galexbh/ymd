// Separations: the runs under way, waiting for an answer or failed, by catalog entry. A finished
// or canceled run leaves the list; what a file has already is asked for when its dialog opens.
import { create } from "zustand";
import { api, toCommandError } from "../ipc/commands";
import { events } from "../ipc/events";
import type { SeparateRequest, SeparationJob } from "../ipc/types";
import { useDeps } from "./deps";
import { settleListeners } from "./listen";

type SeparationListener = (job: SeparationJob, prev: SeparationJob | undefined) => void;
const listeners = new Set<SeparationListener>();

/** Called on every update, after the store has it. Returns the cleanup. */
export function onSeparationChange(fn: SeparationListener): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

interface SeparationsState {
  byItem: Record<number, SeparationJob>;
  /** runs that go on by themselves once what they need is installed, by catalog entry */
  waiting: Record<number, string>;
  /** The updates arrive as events. With `download`, a model that is missing is downloaded without
   * asking again: the dialog said how large it is. */
  start: (req: SeparateRequest, download?: boolean) => Promise<void>;
  retry: (run: SeparationJob) => Promise<void>;
  /** Installs what a run needs and goes on with it. */
  installAndRetry: (run: SeparationJob) => Promise<void>;
  /** Stops waiting for it. What is being downloaded for another run goes on. */
  giveUp: (run: SeparationJob) => Promise<void>;
  resolve: (runId: string, replace: boolean) => Promise<void>;
  /** stops a run, or dismisses one that failed */
  cancel: (runId: string) => Promise<void>;
  apply: (job: SeparationJob) => void;
  load: () => Promise<void>;
}

/** Catalog entries whose model is downloaded without asking again. */
const agreed = new Set<number>();

/** Goes on with one of `agreed` that ended because of it. */
function goOn(job: SeparationJob) {
  if (["queued", "audio"].includes(job.stage)) return;
  if (agreed.delete(job.itemId) && job.error?.code === "separator_missing") {
    void useSeparations
      .getState()
      .installAndRetry(job)
      .catch(() => {});
  }
}

export const useSeparations = create<SeparationsState>((set, get) => ({
  byItem: {},
  waiting: {},

  start: async (req, download = false) => {
    // Before it starts: it can end before the answer arrives.
    if (download) agreed.add(req.itemId);
    try {
      await api.separationStart(req);
    } catch (e) {
      agreed.delete(req.itemId);
      throw e;
    }
  },

  retry: ({ itemId, outputs, quality }) => get().start({ itemId, outputs, quality }),

  installAndRetry: async (run) => {
    const { itemId, runId } = run;
    set({ waiting: { ...get().waiting, [itemId]: runId } });
    // It may be given up, dismissed, or started again, meanwhile.
    const wanted = () => get().waiting[itemId] === runId && get().byItem[itemId]?.runId === runId;
    try {
      const ready = await useDeps.getState().installForRun("separator", { runId }, wanted);
      if (ready && wanted()) await get().retry(run);
    } finally {
      const { [itemId]: done, ...waiting } = get().waiting;
      if (done === runId) set({ waiting });
    }
  },

  giveUp: async ({ itemId, runId }) => {
    const { [itemId]: _gone, ...waiting } = get().waiting;
    set({ waiting });
    await useDeps.getState().cancelForRun(runId);
  },

  resolve: async (runId, replace) => {
    try {
      await api.separationResolve(runId, replace);
    } catch {
      // it was answered or dropped meanwhile
      await get().load();
    }
  },

  cancel: (runId) => api.separationCancel(runId),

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
    goOn(job);
    listeners.forEach((fn) => fn(job, prev?.runId === job.runId ? prev : undefined));
  },

  load: async () => {
    try {
      const runs = await api.separationsList();
      set({ byItem: Object.fromEntries(runs.map((r) => [r.itemId, r])) });
    } catch (e) {
      console.error("ymd: could not read the separations", toCommandError(e).detail);
    }
  },
}));

export async function connectSeparations(): Promise<() => void> {
  const [off] = await settleListeners([
    events.onSeparationUpdate((job) => useSeparations.getState().apply(job)),
  ]);
  await useSeparations.getState().load();
  return off;
}

export function resetSeparationsStore() {
  listeners.clear();
  agreed.clear();
  useSeparations.setState({ byItem: {}, waiting: {} });
}

/** Whether something uses the separator or may still need it: its files can't be changed. */
export const needsSeparator = (byItem: Record<number, SeparationJob>) =>
  Object.values(byItem).some((r) => ["queued", "audio", "separating"].includes(r.stage));
