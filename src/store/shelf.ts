// What the characters and the stages of karaoke have in common. Of both there are some that come with
// it, those that were downloaded, and the one of a folder that is being tried. They are asked for when
// somebody is going to sing, and the gallery only when somebody wants to see it. The drawing of each
// one is read once, the first time that it is seen.
import { create } from "zustand";
import { toCommandError } from "../ipc/commands";
import { TRIED, type CommandError, type GalleryState } from "../ipc/types";

/** Something that somebody drew. */
export interface Drawn {
  id: string;
  version: number;
  author: string;
  license: string;
  /** it left the gallery, so it can't be downloaded again */
  withdrawn: boolean;
  data: { name: string };
}
/** One of the gallery. */
export interface Offered<T extends Drawn = Drawn> {
  one: T;
  /** what its sheet weighs */
  bytes: number;
  state: GalleryState;
}
/** A folder that somebody is painting. It has either a drawing or a fault. */
export interface Tried<T extends Drawn = Drawn> {
  folder: string;
  one: T | null;
  fault: string | null;
  piece: string | null;
}

export interface Shelf<
  T extends Drawn = Drawn,
  O extends Offered<T> = Offered<T>,
  R extends Tried<T> = Tried<T>,
> {
  /** downloaded, and the one that is being tried; null until they are read */
  mine: T[] | null;
  mineError: CommandError | null;
  /** the ones of `mine` whose drawing can't be read */
  damaged: string[];
  /** null until somebody wants to see it */
  gallery: O[] | null;
  galleryError: CommandError | null;
  looking: boolean;
  /** the ones that are being downloaded */
  getting: string[];
  /** the folder that is being tried */
  trial: R | null;

  /** Reads the ones that there are, unless it is done. */
  load: () => Promise<void>;
  /** Asks for the gallery, every time: what left it is no longer offered. */
  look: () => Promise<void>;
  /** downloads one, or its newer version */
  get: (id: string) => Promise<void>;
  remove: (id: string) => Promise<void>;
  /** Looks at a folder or, with `again`, at the same one. Whether somebody chose it. */
  tryOut: (again: boolean) => Promise<boolean>;
}

/** All that can be used: each one is the same object until it changes. */
interface Usable<U> {
  usable: U[];
}

export function makeShelf<
  T extends Drawn,
  O extends Offered<T>,
  R extends Tried<T>,
  D,
  U extends { id: string; version: number },
>({
  included,
  ask,
  read: readDrawing,
  free,
  make,
}: {
  /** they come with Karaoke: they are always there, and need no internet */
  included: U[];
  ask: {
    mine: () => Promise<T[]>;
    gallery: () => Promise<O[]>;
    get: (id: string) => Promise<T>;
    remove: (id: string) => Promise<void>;
    tryOut: (again: boolean) => Promise<R | null>;
  };
  /** the drawing of one that is on this computer */
  read: (one: T) => Promise<D>;
  /** nobody needs that drawing any more */
  free: (drawing: D) => void;
  make: (one: T, drawing: () => Promise<D>) => U;
}) {
  type State = Shelf<T, O, R> & Usable<U>;

  /** The drawings that are in memory. */
  const drawings = new Map<string, Promise<D>>();

  function drawingOf(one: T): Promise<D> {
    const { id } = one;
    const known = drawings.get(id);
    if (known) return known;
    const drawing = readDrawing(one);
    drawings.set(id, drawing);
    drawing.catch(() => {
      // It was changed on the disk, for example: one of Karaoke takes its place.
      if (drawings.get(id) !== drawing) return;
      drawings.delete(id);
      const { mine, damaged } = store.getState();
      settle(mine, [...damaged, id]);
    });
    return drawing;
  }

  /** Its drawing is another one, or nobody can choose it. */
  function forgetDrawing(id: string): void {
    const drawing = drawings.get(id);
    drawings.delete(id);
    drawing?.then(free, () => {});
  }

  function usableOf(one: T, before: U[]): U {
    const same = before.find(({ id, version }) => id === one.id && version === one.version);
    // The one of the folder changes without another version.
    return same && one.id !== TRIED ? same : make(one, () => drawingOf(one));
  }

  function settle(mine: T[] | null, damaged: string[]): void {
    const { usable: before } = store.getState();
    const whole = (mine ?? []).filter((one) => !damaged.includes(one.id));
    const usable = [...included, ...whole.map((one) => usableOf(one, before))];
    store.setState({ mine, damaged, usable });
  }

  /** Only the last answer counts. */
  let reads = 0;
  let looks = 0;
  let reading: Promise<void> | null = null;

  const EMPTY = {
    mine: null,
    mineError: null,
    damaged: [],
    usable: included,
    gallery: null,
    galleryError: null,
    looking: false,
    getting: [],
    trial: null,
  };

  const store = create<State>((set, get) => {
    const read = async () => {
      const at = ++reads;
      try {
        const mine = await ask.mine();
        if (at !== reads) return;
        set({ mineError: null });
        settle(mine, get().damaged);
      } catch (e) {
        if (at === reads) set({ mineError: toCommandError(e) });
      }
    };
    /** Where it is, for the gallery that is on screen. */
    const mark = (id: string, state: GalleryState) =>
      set({
        gallery: get().gallery?.map((it) => (it.one.id === id ? { ...it, state } : it)) ?? null,
      });
    return {
      ...EMPTY,

      load: () => {
        if (get().mine) return Promise.resolve();
        reading ??= read().finally(() => (reading = null));
        return reading;
      },

      look: async () => {
        const at = ++looks;
        set({ looking: true, galleryError: null });
        try {
          const gallery = await ask.gallery();
          if (at !== looks) return;
          set({ gallery, looking: false });
          // Some of the ones that are here may have left it.
          await read();
        } catch (e) {
          if (at !== looks) return;
          set({ galleryError: toCommandError(e), looking: false });
        }
      },

      get: async (id) => {
        if (get().getting.includes(id)) return;
        set({ getting: [...get().getting, id] });
        try {
          const got = await ask.get(id);
          // What was being read does not have it.
          reads++;
          forgetDrawing(id);
          const { mine } = get();
          const damaged = get().damaged.filter((one) => one !== id);
          if (!mine) await read();
          else if (mine.some((one) => one.id === id)) {
            settle(
              mine.map((one) => (one.id === id ? got : one)),
              damaged,
            );
          } else settle([...mine, got], damaged);
          mark(id, "here");
        } finally {
          set({ getting: get().getting.filter((one) => one !== id) });
        }
      },

      remove: async (id) => {
        await ask.remove(id);
        reads++;
        settle(
          get().mine?.filter((one) => one.id !== id) ?? null,
          get().damaged.filter((one) => one !== id),
        );
        forgetDrawing(id);
        mark(id, "new");
      },

      tryOut: async (again) => {
        const trial = await ask.tryOut(again);
        if (!trial) return false;
        forgetDrawing(TRIED);
        set({ damaged: get().damaged.filter((one) => one !== TRIED) });
        // Whether the one that there was can still be chosen is for ymd to say.
        await read();
        set({ trial });
        return true;
      },
    };
  });

  return {
    store,
    /** Only the drawing of this one stays in memory. Any other is read again when it is asked for. */
    keepOnly: (id: string | null) => {
      for (const one of [...drawings.keys()]) if (one !== id) forgetDrawing(one);
    },
    reset: () => {
      reads++;
      looks++;
      reading = null;
      for (const id of [...drawings.keys()]) forgetDrawing(id);
      store.setState(EMPTY);
    },
  };
}
