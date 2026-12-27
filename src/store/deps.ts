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

/** Add-ons with models of their own for each run. */
type RunAddon = "translator" | "separator";
interface WaitingRun {
  runId: string;
  /** the languages of a translation */
  pairs?: string[];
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
/** The runs whose models are being installed, and of what add-on. */
const installingFor = new Map<string, RunAddon>();

/** Follows an install to its end, which says whether what was asked for is there. */
function track(id: DepId, start: () => Promise<DepsReport>, models?: string[]): Promise<boolean> {
  const { setState: set, getState: get } = useDeps;
  const install = async () => {
    const { [id]: _e, ...errors } = get().errors;
    // Nor how the one before it ended.
    const { [id]: _p, ...progress } = get().progress;
    set({ busy: { ...get().busy, [id]: "install" }, errors, progress });
    try {
      const report = await start();
      set({ report });
      // Stopped from its card, it is no error, and the report doesn't tell about a missing model.
      if (get().progress[id]?.phase === "canceled") return false;
      return isReady(depById(report, id), models);
    } catch (e) {
      set({ errors: { ...get().errors, [id]: toCommandError(e) } });
      return false;
    } finally {
      installs.delete(id);
      const { [id]: _b, ...busy } = get().busy;
      set({ busy });
    }
  };
  const running = install();
  installs.set(id, running);
  return running;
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

  install: (id) => installs.get(id) ?? track(id, () => api.depsInstall(id)),

  installForRun: async (id, { runId, pairs }, wanted) => {
    // One started from its card brings no models, and another run needs others.
    while (installs.has(id)) await installs.get(id);
    if (!wanted()) return false;
    installingFor.set(runId, id);
    const start = id === "translator" ? api.translatorInstall : api.separatorInstall;
    return track(id, () => start(runId), pairs).finally(() => installingFor.delete(runId));
  },

  cancelForRun: async (runId) => {
    const id = installingFor.get(runId);
    if (id) await api.depsCancel(id);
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
export type AddonId = "transcriber" | "translator" | "separator";
export const isAddon = (id: DepId): id is AddonId =>
  id === "transcriber" || id === "translator" || id === "separator";

export const isPresent = (d: Pick<DepStatus, "state"> | undefined) =>
  !!d && (d.state === "installed" || d.state === "system");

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
