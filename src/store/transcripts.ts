// Transcripts: the runs under way, waiting for an answer or failed, by catalog entry. A finished
// or canceled run leaves the list; that a file has its text is in the catalog entry itself.
import { create } from "zustand";
import { api } from "../ipc/commands";
import { events } from "../ipc/events";
import type { TranscribeRequest, TranscriptJob } from "../ipc/types";
import { useDeps } from "./deps";
import { settleListeners } from "./listen";
import { makeRuns, stopWaiting, waitFor, type Runs, type WaitingRuns } from "./runs";

interface TranscriptsState extends Runs<TranscriptJob>, WaitingRuns {
  /** Resolves to the id of the run once the backend has it; the updates arrive as events. */
  start: (req: TranscribeRequest) => Promise<string>;
  /** The same again. What was going to be made on this computer doesn't ask the site twice. */
  retry: (run: TranscriptJob) => Promise<string>;
  /** Installs the add-on, or the languages, a run needs and goes on with it. */
  installAndRetry: (run: TranscriptJob) => Promise<void>;
  /** Stops waiting for it. What is being downloaded for another run goes on. */
  giveUp: (run: TranscriptJob) => Promise<void>;
  resolve: (runId: string, replace: boolean) => Promise<void>;
  /** stops a run, or dismisses one that failed */
  cancel: (runId: string) => Promise<void>;
}

/** Catalog entries whose languages are downloaded without asking again: the translator had to be
 * there to tell which ones they are. */
const agreed = new Set<number>();

const needsLanguages = (run: TranscriptJob) => run.error?.code === "translator_missing";

/** Goes on with one of `agreed` that ended because of them. */
function goOn(job: TranscriptJob) {
  if (!["done", "error", "canceled"].includes(job.stage)) return;
  if (agreed.delete(job.itemId) && needsLanguages(job) && job.missing?.pairs.length) {
    void useTranscripts
      .getState()
      .installAndRetry(job)
      .catch(() => {});
  }
}

const runs = makeRuns<TranscriptJob>({
  what: "the transcripts",
  list: () => api.transcriptsList(),
  onUpdate: goOn,
});
export const onTranscriptChange = runs.onChange;

export const useTranscripts = create<TranscriptsState>((set, get) => ({
  ...runs.slice(set, get),
  waiting: {},

  start: async (req) => {
    const { runId } = await api.transcriptStart(req);
    return runId;
  },

  retry: ({ itemId, language, source, translateTo, video }) =>
    get().start({ itemId, language, useCaptions: source !== "local", translateTo, video }),

  installAndRetry: (run) =>
    waitFor(run, { set, get }, async (wanted) => {
      const { itemId, runId } = run;
      const translator = needsLanguages(run);
      const deps = useDeps.getState();
      const install = () =>
        translator
          ? deps.installForRun("translator", { runId, pairs: run.missing?.pairs }, wanted)
          : deps.install("transcriber");
      try {
        if (!(await install()) || !wanted()) return;
        // Before it starts: it can end before its id arrives.
        if (translator && run.missing?.pairs.length === 0) agreed.add(itemId);
        await get().retry(run);
      } catch (e) {
        agreed.delete(itemId);
        throw e;
      }
    }),

  giveUp: async (run) => {
    stopWaiting(run.itemId, { set, get });
    const { waiting } = get();
    const deps = useDeps.getState();
    if (needsLanguages(run)) return deps.cancelForRun(run.runId);
    const others = Object.keys(waiting).map((id) => get().byItem[Number(id)]);
    if (!others.some((other) => other && !needsLanguages(other))) await deps.cancel("transcriber");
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
}));

export async function connectTranscripts(): Promise<() => void> {
  const [off] = await settleListeners([
    events.onTranscriptUpdate((job) => useTranscripts.getState().apply(job)),
  ]);
  await useTranscripts.getState().load();
  return off;
}

export function resetTranscriptsStore() {
  runs.reset();
  agreed.clear();
  useTranscripts.setState({ byItem: {}, waiting: {} });
}

/** Whether something uses the transcriber or may still need it: its files can't be changed. */
export const needsTranscriber = (byItem: Record<number, TranscriptJob>) =>
  Object.values(byItem).some(
    (r) => !r.onlyVideo && ["queued", "captions", "audio", "transcribing"].includes(r.stage),
  );

/** The same of the translator. */
export const needsTranslator = (byItem: Record<number, TranscriptJob>) =>
  Object.values(byItem).some(
    (r) =>
      r.translateTo !== null &&
      !r.onlyVideo &&
      ["queued", "captions", "audio", "transcribing", "translating"].includes(r.stage),
  );
