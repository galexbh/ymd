// Separations: the runs under way, waiting for an answer or failed, by catalog entry. A finished
// or canceled run leaves the list; what a file has already is asked for when its dialog opens.
import { create } from "zustand";
import { api } from "../ipc/commands";
import { events } from "../ipc/events";
import type { SeparateRequest, SeparationJob } from "../ipc/types";
import { useDeps } from "./deps";
import { settleListeners } from "./listen";
import { makeRuns, stopWaiting, waitFor, type Runs, type WaitingRuns } from "./runs";

interface SeparationsState extends Runs<SeparationJob>, WaitingRuns {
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

const runs = makeRuns<SeparationJob>({
  what: "the separations",
  list: () => api.separationsList(),
  onUpdate: goOn,
});
export const onSeparationChange = runs.onChange;

export const useSeparations = create<SeparationsState>((set, get) => ({
  ...runs.slice(set, get),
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

  installAndRetry: (run) =>
    waitFor(run, { set, get }, async (wanted) => {
      const { runId } = run;
      const ready = await useDeps.getState().installForRun("separator", { runId }, wanted);
      if (ready && wanted()) await get().retry(run);
    }),

  giveUp: async ({ itemId, runId }) => {
    stopWaiting(itemId, { set, get });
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
}));

export async function connectSeparations(): Promise<() => void> {
  const [off] = await settleListeners([
    events.onSeparationUpdate((job) => useSeparations.getState().apply(job)),
  ]);
  await useSeparations.getState().load();
  return off;
}

export function resetSeparationsStore() {
  runs.reset();
  agreed.clear();
  useSeparations.setState({ byItem: {}, waiting: {} });
}

/** Whether something uses the separator or may still need it: its files can't be changed. */
export const needsSeparator = (byItem: Record<number, SeparationJob>) =>
  Object.values(byItem).some((r) => ["queued", "audio", "separating"].includes(r.stage));
