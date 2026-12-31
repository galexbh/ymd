// Catalog store: one page of the download history at a time.
import { create } from "zustand";
import { api, toCommandError } from "../ipc/commands";
import type { CommandError, FilesAdded, HistoryItem, MediaKind } from "../ipc/types";
import { useAlbums } from "./albums";

export const PAGE_SIZE = 20;

/** Brings files of the person, and adds them to the catalog and to an album. */
export type AskFiles = (album: number | null) => Promise<FilesAdded | null>;

interface HistoryState {
  search: string;
  kind: MediaKind | null;
  /** the open album; null = the whole catalog */
  album: number | null;
  page: number;
  items: HistoryItem[];
  total: number;
  /** entries in the whole catalog whose file was moved or deleted */
  missing: number;
  status: "idle" | "loading" | "ready" | "error";
  error: CommandError | null;
  /** how many times the person is choosing files of theirs, or ymd is reading them: some can be
   * dropped while others are read */
  adding: number;
  setSearch: (s: string) => void;
  setKind: (k: MediaKind | null) => void;
  setAlbum: (id: number | null) => void;
  setPage: (p: number) => void;
  refresh: () => Promise<void>;
  remove: (id: number) => Promise<void>;
  clearAll: () => Promise<void>;
  clearMissing: () => Promise<void>;
  /** Adds the files of the person that `ask` brings, also to `album`, and shows them: null when they
   * choose none. */
  addFiles: (ask: AskFiles, album: number | null) => Promise<FilesAdded | null>;
}

let token = 0;

export const useHistory = create<HistoryState>((set, get) => ({
  search: "",
  kind: null,
  album: null,
  page: 0,
  items: [],
  total: 0,
  missing: 0,
  status: "idle",
  error: null,
  adding: 0,

  setSearch: (search) => {
    set({ search, page: 0 });
    void get().refresh();
  },
  setKind: (kind) => {
    set({ kind, page: 0 });
    void get().refresh();
  },
  setAlbum: (album) => {
    set({ album, page: 0 });
    void get().refresh();
  },
  setPage: (page) => {
    set({ page: Math.max(0, page) });
    void get().refresh();
  },

  refresh: async () => {
    const t = ++token;
    const { search, kind, album, page } = get();
    if (get().status !== "ready") set({ status: "loading" });
    try {
      const res = await api.historyQuery({
        search: search.trim() || null,
        kind,
        album,
        limit: PAGE_SIZE,
        offset: page * PAGE_SIZE,
      });
      if (t !== token) return;
      // a deletion can leave the current page empty: step back
      if (res.items.length === 0 && page > 0 && res.total > 0) {
        set({ page: Math.max(0, Math.ceil(res.total / PAGE_SIZE) - 1) });
        return get().refresh();
      }
      set({ items: res.items, total: res.total, status: "ready", error: null });
      // after the page, not with it: this one checks every file in the catalog
      const missing = await api.historyMissing();
      if (t === token) set({ missing });
    } catch (e) {
      if (t !== token) return;
      set({ status: "error", error: toCommandError(e) });
    }
  },

  remove: async (id) => {
    await api.historyDelete(id);
    void useAlbums.getState().load();
    await get().refresh();
  },

  clearAll: async () => {
    await api.historyClear();
    set({ page: 0 });
    void useAlbums.getState().load();
    await get().refresh();
  },

  clearMissing: async () => {
    await api.historyClearMissing();
    set({ page: 0 });
    void useAlbums.getState().load();
    await get().refresh();
  },

  addFiles: async (ask, into) => {
    set({ adding: get().adding + 1 });
    try {
      const added = await ask(into);
      if (!added) return null;
      const { items, already } = added;
      const [found, ...others] = already;
      // They are the first ones of the whole catalog too, if their album is not the open one now.
      const album = added.album === get().album ? added.album : null;
      const all = { kind: null, album, page: 0 };
      if (items.length > 0) set({ ...all, search: "" });
      else if (found && others.length === 0) set({ ...all, search: found.title });
      if (into !== null) void useAlbums.getState().load();
      void get().refresh();
      return added;
    } finally {
      set({ adding: get().adding - 1 });
    }
  },
}));

export function resetHistoryStore() {
  token++;
  useHistory.setState({
    search: "",
    kind: null,
    album: null,
    page: 0,
    items: [],
    total: 0,
    missing: 0,
    status: "idle",
    error: null,
    adding: 0,
  });
}
