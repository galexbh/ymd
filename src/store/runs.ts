// What the work on the entries of the catalog has in common: a transcript, a separation, a song that
// is being prepared and a file on its way to Telegram. Of each kind, an entry has one at most: the
// last that was asked for. One that ends well, or is canceled, leaves the list.
import { toCommandError } from "../ipc/commands";

export interface Run {
  runId: string;
  itemId: number;
  stage: string;
}

type Listener<R> = (run: R, prev: R | undefined) => void;

export interface Runs<R extends Run> {
  /** under way, waiting for an answer or failed, by catalog entry */
  byItem: Record<number, R>;
  apply: (run: R) => void;
  load: () => Promise<void>;
}

/** Those of the kinds that need an add-on. */
export interface WaitingRuns {
  /** runs that go on by themselves once what they need is installed, by catalog entry */
  waiting: Record<number, string>;
}

export function without<T>(of: Record<number, T>, itemId: number): Record<number, T> {
  const { [itemId]: _gone, ...rest } = of;
  return rest;
}

/** It ended well, or somebody canceled it. */
export const isOver = ({ stage }: Run) => stage === "done" || stage === "canceled";

export function makeRuns<R extends Run>({
  what,
  list,
  onUpdate,
}: {
  /** what they are, for the log */
  what: string;
  /** the ones that ymd has now */
  list: () => Promise<R[]>;
  /** What else its store does with each update, before anybody hears of it. `prev` is the same run as
   * it was. */
  onUpdate?: Listener<R>;
}) {
  const listeners = new Set<Listener<R>>();
  return {
    /** Called on every update, after the store has it. Returns the cleanup. */
    onChange(fn: Listener<R>): () => void {
      listeners.add(fn);
      return () => listeners.delete(fn);
    },

    /** Test helper: nobody listens any more. */
    reset: () => listeners.clear(),

    /** Its part of the store. */
    slice: (set: (now: Partial<Runs<R>>) => void, get: () => Runs<R>): Runs<R> => ({
      byItem: {},

      apply: (run) => {
        const { byItem } = get();
        const last: R | undefined = byItem[run.itemId];
        // An old one says nothing about the one that took its place.
        const prev = last?.runId === run.runId ? last : undefined;
        if (!isOver(run)) set({ byItem: { ...byItem, [run.itemId]: run } });
        else if (prev) set({ byItem: without(byItem, run.itemId) });
        onUpdate?.(run, prev);
        listeners.forEach((fn) => fn(run, prev));
      },

      load: async () => {
        try {
          const runs = await list();
          set({ byItem: Object.fromEntries(runs.map((run) => [run.itemId, run])) });
        } catch (e) {
          console.error(`ymd: could not read ${what}`, toCommandError(e).detail);
        }
      },
    }),
  };
}

/** Nobody waits for the one of this entry any more. */
export const stopWaiting = (
  itemId: number,
  { set, get }: { set: (now: WaitingRuns) => void; get: () => WaitingRuns },
) => set({ waiting: without(get().waiting, itemId) });

/** Has `run` waiting while `go` installs what it needs and starts it again. It may be given up,
 * dismissed or started again meanwhile: `wanted` tells `go` whether it still has to. */
export async function waitFor(
  { itemId, runId }: Run,
  store: {
    set: (now: WaitingRuns) => void;
    get: () => WaitingRuns & { byItem: Record<number, Run> };
  },
  go: (wanted: () => boolean) => Promise<void>,
): Promise<void> {
  const { set, get } = store;
  const waits = () => get().waiting[itemId] === runId;
  set({ waiting: { ...get().waiting, [itemId]: runId } });
  try {
    await go(() => waits() && get().byItem[itemId]?.runId === runId);
  } finally {
    if (waits()) stopWaiting(itemId, store);
  }
}
