// The albums of the catalog. Which one is open is in `history.ts`, with the rest of what filters.
import { create } from "zustand";
import { currentLocale } from "../i18n";
import { api } from "../ipc/commands";
import type { Album, AlbumItemsChange } from "../ipc/types";
import { useSelection } from "./selection";

/** Characters of a name: `NAME_CHARS` in Rust. */
export const ALBUM_NAME_CHARS = 60;

interface AlbumsState {
  /** in alphabetical order; null while they have not been asked for */
  albums: Album[] | null;
  load: () => Promise<void>;
  /** The album comes with the name that it got, and it is in the list already. */
  create: (name: string) => Promise<Album>;
  rename: (id: number, name: string) => Promise<void>;
  remove: (id: number) => Promise<void>;
  /** The list of the catalog is for who asks for it to refresh. */
  change: (change: AlbumItemsChange) => Promise<void>;
}

/** The one under way, and whether something changed since it began. */
let loading: Promise<void> | null = null;
let stale = false;
let life = 0;

async function read(set: (state: Pick<AlbumsState, "albums">) => void): Promise<void> {
  const mine = life;
  try {
    do {
      stale = false;
      // What changes an album, or takes an entry away, changes what is selected too.
      const [albums] = await Promise.all([api.albumsList(), useSelection.getState().check()]);
      if (mine !== life) return;
      const { compare } = new Intl.Collator(currentLocale(), { numeric: true });
      set({ albums: albums.sort((a, b) => compare(a.name, b.name)) });
    } while (stale);
  } catch (e) {
    // The page of the catalog shows it: it comes from the same place.
    console.error("ymd: could not list the albums", e);
  } finally {
    if (mine === life) loading = null;
  }
}

export const useAlbums = create<AlbumsState>((set, get) => ({
  albums: null,

  load: () => {
    // Many downloads can end at once: those that come while it asks share the next one.
    stale = true;
    return (loading ??= read(set));
  },

  create: async (name) => {
    const album = await api.albumCreate(name);
    await get().load();
    return album;
  },
  rename: async (id, name) => {
    await api.albumRename(id, name);
    await get().load();
  },
  remove: async (id) => {
    await api.albumDelete(id);
    void get().load();
  },
  change: async (change) => {
    await api.albumItemsChange(change);
    void get().load();
  },
}));

export function resetAlbumsStore() {
  life++;
  loading = null;
  stale = false;
  useAlbums.setState({ albums: null });
}
