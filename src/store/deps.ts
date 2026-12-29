// Dependencies store: the managed toolchain report plus live install progress.
import { create } from "zustand";
import { api, toCommandError } from "../ipc/commands";
import { events } from "../ipc/events";
import { settleListeners } from "./listen";
import type {
  CommandError,
  DepId,
  DepPhase,
  DepProgress,
  DepsReport,
  DepStatus,
} from "../ipc/types";

export type DepBusy = "install" | "remove";

/** Add-ons that know what a run of theirs still needs. */
type RunAddon = "translator" | "separator" | "karaoke";
interface WaitingRun {
  runId: string;
  /** the languages of a translation */
  pairs?: string[];
  /** the add-ons it can't do without, when they are more than the one that asks */
  needs?: DepId[];
}

interface DepsState {
  report: DepsReport | null;
  loading: boolean;
  checking: boolean;
  installingAll: boolean;
  loadError: CommandError | null;
  allError: CommandError | null;
  progress: Partial<Record<DepId, DepProgress>>;
  busy: Partial<Record<DepId, DepBusy>>;
  errors: Partial<Record<DepId, CommandError>>;
  load: (checkLatest?: boolean) => Promise<void>;
  /** Resolves to whether it is there. Asked again while it is under way, joins it. */
  install: (id: DepId) => Promise<boolean>;
  /** An add-on and the models a run is waiting for, if it still is when its turn comes. */
  installForRun: (id: RunAddon, run: WaitingRun, wanted: () => boolean) => Promise<boolean>;
  /** Stops the install that is for that run, and no other. */
  cancelForRun: (runId: string) => Promise<void>;
  /** stops an install; `install` resolves then */
  cancel: (id: DepId) => Promise<void>;
  remove: (id: DepId) => Promise<void>;
  installRecommended: () => Promise<boolean>;
  setReport: (r: DepsReport) => void;
  onProgress: (p: DepProgress) => void;
}

/** Installs started from the window. */
const installs = new Map<DepId, Promise<boolean>>();
/** The runs that something is being installed for, and what. */
const installingFor = new Map<string, DepId[]>();

const INSTALL_FOR: Record<RunAddon, (runId: string) => Promise<DepsReport>> = {
  translator: api.translatorInstall,
  separator: api.separatorInstall,
  karaoke: api.karaokeInstall,
};

/** Without some of its tools. */
function without<T>(of: Partial<Record<DepId, T>>, ids: DepId[]): Partial<Record<DepId, T>> {
  const rest = { ...of };
  for (const id of ids) delete rest[id];
  return rest;
}

/** Follows an install to its end, which says whether what was asked for is there. */
function track(
  ids: DepId[],
  start: () => Promise<DepsReport>,
  models?: string[],
): Promise<boolean> {
  const { setState: set, getState: get } = useDeps;
  const phase = (id: DepId) => get().progress[id]?.phase;
  const install = async () => {
    const busy = Object.fromEntries(ids.map((id) => [id, "install" as const]));
    set({
      busy: { ...get().busy, ...busy },
      errors: without(get().errors, ids),
      // Nor how the one before it ended.
      progress: without(get().progress, ids),
    });
    try {
      const report = await start();
      set({ report });
      // Stopped from its card, it is no error, and the report doesn't tell about a missing model.
      if (ids.some((id) => phase(id) === "canceled")) return false;
      return ids.every((id) => isReady(depById(report, id), models));
    } catch (e) {
      const failed = ids.find((id) => phase(id) === "error") ?? ids[0];
      set({ errors: { ...get().errors, [failed]: toCommandError(e) } });
      return false;
    } finally {
      ids.forEach((id) => installs.delete(id));
      set({ busy: without(get().busy, ids) });
    }
  };
  const running = install();
  ids.forEach((id) => installs.set(id, running));
  return running;
}

/** What gets installed for a run. With all of its add-ons there, it is a model of the first. */
function lacking(needs: DepId[]): DepId[] {
  const { report } = useDeps.getState();
  const absent = needs.filter((need) => !isPresent(depById(report, need)));
  return absent.length > 0 ? absent : needs.slice(0, 1);
}

export const useDeps = create<DepsState>((set, get) => ({
  report: null,
  loading: false,
  checking: false,
  installingAll: false,
  loadError: null,
  allError: null,
  progress: {},
  busy: {},
  errors: {},

  load: async (checkLatest = false) => {
    set(checkLatest ? { checking: true } : { loading: true });
    try {
      const report = await api.depsReport(checkLatest);
      set({ report, loadError: null });
    } catch (e) {
      set({ loadError: toCommandError(e) });
    } finally {
      set({ loading: false, checking: false });
    }
  },

  install: (id) => installs.get(id) ?? track([id], () => api.depsInstall(id)),

  installForRun: async (id, { runId, pairs, needs = [id] }, wanted) => {
    // One started from its card brings no models, and another run needs others.
    const busy = () => lacking(needs).find((need) => installs.has(need));
    for (let need = busy(); need; need = busy()) await installs.get(need);
    if (!wanted()) return false;
    const ids = lacking(needs);
    installingFor.set(runId, ids);
    return track(ids, () => INSTALL_FOR[id](runId), pairs).finally(() =>
      installingFor.delete(runId),
    );
  },

  cancelForRun: async (runId) => {
    await Promise.all((installingFor.get(runId) ?? []).map((id) => api.depsCancel(id)));
  },

  cancel: (id) => api.depsCancel(id),

  remove: async (id) => {
    set({ busy: { ...get().busy, [id]: "remove" } });
    try {
      const report = await api.depsRemove(id);
      const { [id]: _p, ...progress } = get().progress;
      set({ report, progress });
    } catch (e) {
      set({ errors: { ...get().errors, [id]: toCommandError(e) } });
    } finally {
      const { [id]: _b, ...busy } = get().busy;
      set({ busy });
    }
  },

  installRecommended: async () => {
    set({ installingAll: true, allError: null, errors: {} });
    try {
      const report = await api.depsInstallRecommended();
      set({ report });
      return true;
    } catch (e) {
      set({ allError: toCommandError(e) });
      // the per-dep state comes back through deps://changed; refresh to be sure
      await get().load();
      return false;
    } finally {
      set({ installingAll: false });
    }
  },

  setReport: (report) => set({ report }),

  onProgress: (p) => {
    set({ progress: { ...get().progress, [p.id]: p } });
    if (p.phase === "error" && p.message) {
      set({ errors: { ...get().errors, [p.id]: { code: "unknown", detail: p.message } } });
    }
  },
}));

export async function connectDeps(): Promise<() => void> {
  const offs = await settleListeners([
    events.onDepsProgress((p) => useDeps.getState().onProgress(p)),
    events.onDepsChanged((r) => useDeps.getState().setReport(r)),
  ]);
  await useDeps.getState().load();
  return () => offs.forEach((f) => f());
}

export function resetDepsStore() {
  installs.clear();
  installingFor.clear();
  useDeps.setState({
    report: null,
    loading: false,
    checking: false,
    installingAll: false,
    loadError: null,
    allError: null,
    progress: {},
    busy: {},
    errors: {},
  });
}

// ───────────── selectors ─────────────

export function depById(r: DepsReport | null, id: DepId): DepStatus | undefined {
  return r?.deps.find((d) => d.id === id);
}

type LivePhase = Exclude<DepPhase, "done" | "canceled" | "error">;

/** Whether this is the progress of an install that is still going. */
export const isInstalling = (p: DepProgress | undefined): p is DepProgress & { phase: LivePhase } =>
  !!p && p.phase !== "done" && p.phase !== "canceled" && p.phase !== "error";

/** Tools that are a feature of their own: they live in Add-ons, not in Dependencias. */
const ADDONS = ["transcriber", "translator", "separator", "karaoke"] as const;
export type AddonId = (typeof ADDONS)[number];
export const isAddon = (id: DepId): id is AddonId => (ADDONS as readonly DepId[]).includes(id);

export const isPresent = (d: Pick<DepStatus, "state"> | undefined) =>
  !!d && (d.state === "installed" || d.state === "system");

/** Whether Karaoke has its section: also while it is being updated. */
export const hasKaraoke = (r: DepsReport | null): boolean => {
  const karaoke = depById(r, "karaoke");
  return isPresent(karaoke) || (karaoke?.state === "installing" && karaoke.version !== null);
};

/** Whether an add-on is there, with those models if it is the translator. */
export const isReady = (d: DepStatus | undefined, models: string[] = []) =>
  isPresent(d) && models.every((pair) => d!.languages.includes(pair));

/** Something required is missing or an update is waiting: the rail shows a badge. */
export function depsNeedAttention(r: DepsReport | null): boolean {
  if (!r) return false;
  return r.deps.some(
    (d) => !isAddon(d.id) && ((d.level === "required" && !isPresent(d)) || d.updateAvailable),
  );
}

/** An update of an add-on is waiting: the same badge, on its section. */
export const addonsNeedAttention = (r: DepsReport | null): boolean =>
  !!r?.deps.some((d) => isAddon(d.id) && d.updateAvailable);

export function requiredReady(r: DepsReport | null): boolean {
  if (!r) return false;
  return r.deps.filter((d) => d.level === "required").every(isPresent);
}

/** What "Instalar lo necesario" would install: required + Node.js when no JS runtime exists. */
export function recommendedMissing(r: DepsReport | null): DepStatus[] {
  if (!r) return [];
  return r.deps.filter(
    (d) =>
      (d.level === "required" ||
        (d.level === "recommended" && (d.id !== "node" || !r.jsRuntime))) &&
      (d.state === "missing" ||
        d.state === "error" ||
        // a system Node.js yt-dlp cannot use leaves no runtime: install the managed one
        (d.id === "node" && d.state === "system" && !r.jsRuntime)) &&
      d.canInstall,
  );
}
