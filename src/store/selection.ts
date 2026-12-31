// What is selected in the catalog. It goes on over its pages, its albums and what is looked for, until
// something is done with it or it is left.
import { create } from "zustand";
import { api } from "../ipc/commands";
import type { HistoryItem } from "../ipc/types";

/** How many entries change at once: `MOST` of the albums in Rust. */
export const SELECTED_MOST = 500;

/** The albums that each entry is in, by its id. */
export type Selected = ReadonlyMap<number, readonly number[]>;

interface SelectionState {
  /** null while nothing is being selected */
  items: Selected | null;
  begin: () => void;
  end: () => void;
  put: (item: Pick<HistoryItem, "id" | "albums">, isIn: boolean) => void;
  /** Asks what became of them: one that is gone is no longer selected. */
  check: () => Promise<void>;
}

export const useSelection = create<SelectionState>((set, get) => ({
  items: null,

  begin: () => set({ items: new Map() }),
  end: () => set({ items: null }),

  put: ({ id, albums }, isIn) => {
    const items = new Map(get().items);
    if (!isIn) items.delete(id);
    else if (items.size < SELECTED_MOST) items.set(id, albums);
    set({ items });
  },

  check: async () => {
    const asked = new Set(get().items?.keys());
    if (asked.size === 0) return;
    const there = new Map((await api.albumsOf([...asked])).map(({ id, albums }) => [id, albums]));
    // Others can be selected meanwhile.
    const { items } = get();
    if (!items) return;
    const known = [...items].flatMap(([id, albums]): [number, readonly number[]][] => {
      if (!asked.has(id)) return [[id, albums]];
      const now = there.get(id);
      return now ? [[id, now]] : [];
    });
    set({ items: new Map(known) });
  },
}));

export function resetSelectionStore() {
  useSelection.setState({ items: null });
}
