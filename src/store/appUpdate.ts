// ymd's own updates (tauri-plugin-updater): check GitHub Releases' latest.json, download the
// signed installer, install it and relaunch. yt-dlp and friends are updated by the deps store.
import type { check as checkFn } from "@tauri-apps/plugin-updater";
import { create } from "zustand";

export type AppUpdateStatus =
  | "idle"
  | "checking"
  | "upToDate"
  /** GitHub has no published ymd release yet (latest.json is missing): not a failure. */
  | "noReleases"
  /** There is a newer version without an installer for this system: not a failure either. */
  | "noPackage"
  | "available"
  | "downloading"
  | "installing"
  | "error";

/** What went wrong, so the UI can explain it instead of echoing the plugin. */
export type AppUpdateErrorKind = "offline" | "other";

/** Map the updater plugin's English error text to something the UI can explain. */
export function classifyUpdateError(
  message: string,
): "noReleases" | "noPackage" | AppUpdateErrorKind {
  const m = message.toLowerCase();
  // latest.json is of a newer version, but this system is not in it: the Mac, sometimes.
  if (m.includes("found in the response `platforms` object")) return "noPackage";
  // 404 on releases/latest/download/latest.json: nothing has been published yet.
  if (m.includes("valid release json") || /\b404\b/.test(m)) return "noReleases";
  if (
    /error sending request|dns|resolve|connect|timed out|timeout|network|offline|unreachable/.test(
      m,
    )
  ) {
    return "offline";
  }
  return "other";
}

interface AppUpdateState {
  status: AppUpdateStatus;
  current: string | null;
  version: string | null;
  notes: string | null;
  downloaded: number;
  total: number | null;
  error: string | null;
  errorKind: AppUpdateErrorKind | null;
  /** Check for an update. `silent` keeps the status idle when nothing is found or it fails. */
  check: (silent?: boolean) => Promise<boolean>;
  /** Download + install the update found by `check`, then relaunch. */
  install: () => Promise<void>;
}

type Update = Awaited<ReturnType<typeof checkFn>> | null;

let pending: Update = null;

export function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

async function currentVersion(): Promise<string | null> {
  try {
    const { getVersion } = await import("@tauri-apps/api/app");
    return await getVersion();
  } catch {
    return null;
  }
}

export const useAppUpdate = create<AppUpdateState>((set, get) => ({
  status: "idle",
  current: null,
  version: null,
  notes: null,
  downloaded: 0,
  total: null,
  error: null,
  errorKind: null,

  check: async (silent = false) => {
    if (!inTauri() || get().status === "checking" || get().status === "downloading") return false;
    set({ status: silent ? get().status : "checking", error: null, errorKind: null });
    const current = get().current ?? (await currentVersion());
    try {
      const { check } = await import("@tauri-apps/plugin-updater");
      const update = await check();
      // the plugin's Update is a Rust-side resource: free the one a re-check replaces
      if (pending && pending !== update) {
        try {
          await pending.close();
        } catch {
          // already gone on the Rust side
        }
      }
      pending = update;
      if (update) {
        set({
          status: "available",
          current,
          version: update.version,
          notes: update.body?.trim() || null,
        });
        return true;
      }
      set({ status: silent ? "idle" : "upToDate", current });
      return false;
    } catch (e) {
      const error = e instanceof Error ? e.message : String(e);
      const kind = classifyUpdateError(error);
      if (silent) set({ status: "idle", current });
      else if (kind === "noReleases" || kind === "noPackage") set({ status: kind, current });
      else set({ status: "error", current, error, errorKind: kind });
      return false;
    }
  },

  install: async () => {
    if (!pending) return;
    set({ status: "downloading", downloaded: 0, total: null, error: null });
    try {
      await pending.downloadAndInstall((ev) => {
        if (ev.event === "Started") set({ total: ev.data.contentLength ?? null });
        else if (ev.event === "Progress")
          set({ downloaded: get().downloaded + ev.data.chunkLength });
        else set({ status: "installing" });
      });
      set({ status: "installing" });
      const { relaunch } = await import("@tauri-apps/plugin-process");
      await relaunch();
    } catch (e) {
      const error = e instanceof Error ? e.message : String(e);
      const kind = classifyUpdateError(error);
      set({ status: "error", error, errorKind: kind === "offline" ? "offline" : "other" });
    }
  },
}));

/** Test helper. */
export function resetAppUpdate() {
  pending = null;
  useAppUpdate.setState({
    status: "idle",
    current: null,
    version: null,
    notes: null,
    downloaded: 0,
    total: null,
    error: null,
    errorKind: null,
  });
}
