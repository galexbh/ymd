// Karaoke: the songs that are ready, the preparations under way or failed (by catalog entry) and
// what was changed in the lyrics of each one without saving it. Singing is not here: it belongs to
// the screen that is open (`screens/karaoke/useSinger.ts`).
import { create } from "zustand";
import { api, toCommandError } from "../ipc/commands";
import { events } from "../ipc/events";
import type {
  CommandError,
  ErrorCode,
  KaraokeLyrics,
  KaraokePrep,
  KaraokePrepRequest,
  KaraokeSong,
  LyricLineEdit,
} from "../ipc/types";
import { useDeps, type AddonId } from "./deps";
import { settleListeners } from "./listen";

type PrepListener = (run: KaraokePrep, prev: KaraokePrep | undefined) => void;
const listeners = new Set<PrepListener>();

/** Called on every update, after the store has it. Returns the cleanup. */
export function onPrepChange(fn: PrepListener): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

/** A line under review. The key follows it while others come and go. */
export interface EditedLine extends LyricLineEdit {
  key: number;
}

interface KaraokeState {
  /** newest first; null until they are read */
  songs: KaraokeSong[] | null;
  songsError: CommandError | null;
  /** The album whose songs are shown, for as long as ymd is open; null for all of them. It always has
   * some song. */
  album: number | null;
  byItem: Record<number, KaraokePrep>;
  /** runs that go on by themselves once what they need is installed, by catalog entry */
  waiting: Record<number, string>;
  /** What each one was asked for with. It is in memory only: pasted lyrics are nobody else's. */
  asked: Record<number, KaraokePrepRequest>;
  /** lines that were changed and not saved, by catalog entry */
  edits: Record<number, EditedLine[]>;
  /** The key of the songs that were given another one since ymd is open, by catalog entry. It is
   * there before it is saved, and the list of songs can be older: see `keyOf`. */
  keys: Record<number, number>;
  /** from 0 to 1, for as long as ymd is open */
  volume: { music: number; voice: number };
  loadSongs: () => Promise<void>;
  setAlbum: (album: number | null) => void;
  /** The updates arrive as events. With `download`, what is missing is installed without asking
   * again: the dialog said how large it is. */
  prepare: (request: KaraokePrepRequest, download?: boolean) => Promise<void>;
  /** Installs what a run needs and goes on with it. */
  installAndRetry: (run: KaraokePrep) => Promise<void>;
  /** Stops waiting for it. */
  giveUp: (run: KaraokePrep) => Promise<void>;
  /** stops a run, or dismisses one that failed */
  cancel: (runId: string) => Promise<void>;
  saveLyrics: (itemId: number, lines: LyricLineEdit[]) => Promise<KaraokeLyrics>;
  pasteLyrics: (itemId: number, text: string) => Promise<KaraokeLyrics>;
  /** Deletes what was prepared. The song stays in the catalog. */
  remove: (itemId: number) => Promise<void>;
  setEdits: (itemId: number, lines: EditedLine[] | null) => void;
  /** Of several in a row, the last one is what stays. It rejects if that one can't be saved, and the
   * song has again the last one that was. */
  setKey: (song: Keyed, key: number) => Promise<void>;
  apply: (run: KaraokePrep) => void;
  load: () => Promise<void>;
}

type Keyed = Pick<KaraokeSong, "itemId" | "key">;

/** How many semitones lower or higher than the original a song sounds. */
export const keyOf =
  ({ itemId, key }: Keyed) =>
  ({ keys }: Pick<KaraokeState, "keys">) =>
    keys[itemId] ?? key;

/** The songs of an album, or all of them, in the order of the list. */
export const songsIn = (songs: KaraokeSong[], album: number | null) =>
  album === null ? songs : songs.filter((song) => song.albums.includes(album));

/** An album that has no song any more is not chosen: with another one, it would come back by itself. */
const chosen = (songs: KaraokeSong[], album: number | null) =>
  songsIn(songs, album).length > 0 ? album : null;

/** The song after `itemId` in the album that is chosen, without those that are not ready: their file
 * is not there, or they are being prepared again. Without an album there is no next one. */
export const nextAfter =
  (itemId: number) =>
  ({ songs, album, byItem }: Pick<KaraokeState, "songs" | "album" | "byItem">) => {
    if (!songs || album === null) return undefined;
    const list = songsIn(songs, album);
    const at = list.findIndex((song) => song.itemId === itemId);
    if (at < 0) return undefined;
    return list.slice(at + 1).find((song) => !song.missing && !isAtWork(byItem[song.itemId]));
  };

/** Catalog entries whose add-ons are installed without asking again. */
const agreed = new Set<number>();
/** Those whose key is being saved. */
const saving = new Set<number>();

const MISSING: ErrorCode[] = ["karaoke_missing", "separator_missing", "transcriber_missing"];
export const isMissing = (run: KaraokePrep) => !!run.error && MISSING.includes(run.error.code);

const NEEDS: AddonId[] = ["separator", "karaoke"];
/** The add-ons that it can't do without, in the order they are installed. */
export const needsOf = (run: KaraokePrep): AddonId[] =>
  run.error?.code === "transcriber_missing" ? [...NEEDS, "transcriber"] : NEEDS;

/** Goes on with one of `agreed` that ended because of it. */
function goOn(run: KaraokePrep) {
  if (run.stage === "queued") return;
  if (agreed.delete(run.itemId) && isMissing(run)) {
    void useKaraoke
      .getState()
      .installAndRetry(run)
      .catch(() => {});
  }
}

function without<T>(of: Record<number, T>, itemId: number): Record<number, T> {
  const { [itemId]: _gone, ...rest } = of;
  return rest;
}

/** Only the last answer counts. */
let reads = 0;

export const useKaraoke = create<KaraokeState>((set, get) => ({
  songs: null,
  songsError: null,
  album: null,
  byItem: {},
  waiting: {},
  asked: {},
  edits: {},
  keys: {},
  volume: { music: 0.8, voice: 0.2 },

  loadSongs: async () => {
    const read = ++reads;
    try {
      const songs = await api.karaokeSongs();
      if (read === reads) set({ songs, songsError: null, album: chosen(songs, get().album) });
    } catch (e) {
      if (read === reads) set({ songsError: toCommandError(e) });
    }
  },

  setAlbum: (album) => set({ album }),

  prepare: async (request, download = false) => {
    const { itemId } = request;
    // Before it starts: it can end before the answer arrives.
    if (download) agreed.add(itemId);
    set({ asked: { ...get().asked, [itemId]: request } });
    try {
      await api.karaokePrepare(request);
    } catch (e) {
      agreed.delete(itemId);
      throw e;
    }
  },

  installAndRetry: async (run) => {
    const { itemId, runId } = run;
    set({ waiting: { ...get().waiting, [itemId]: runId } });
    // It may be given up, dismissed, or started again, meanwhile.
    const wanted = () => get().waiting[itemId] === runId && get().byItem[itemId]?.runId === runId;
    const request = get().asked[itemId];
    try {
      const ready = await useDeps
        .getState()
        .installForRun("karaoke", { runId, needs: needsOf(run) }, wanted);
      if (ready && wanted() && request) await get().prepare(request);
    } finally {
      if (get().waiting[itemId] === runId) set({ waiting: without(get().waiting, itemId) });
    }
  },

  giveUp: async ({ itemId, runId }) => {
    set({ waiting: without(get().waiting, itemId) });
    await useDeps.getState().cancelForRun(runId);
  },

  cancel: (runId) => api.karaokeCancel(runId),

  saveLyrics: async (itemId, lines) => {
    const lyrics = await api.karaokeSaveLyrics(itemId, lines);
    get().setEdits(itemId, null);
    return lyrics;
  },

  pasteLyrics: async (itemId, text) => {
    const lyrics = await api.karaokePasteLyrics(itemId, text);
    get().setEdits(itemId, null);
    return lyrics;
  },

  remove: async (itemId) => {
    await api.karaokeRemove(itemId);
    const songs = get().songs?.filter((song) => song.itemId !== itemId) ?? null;
    set({
      songs,
      album: songs && chosen(songs, get().album),
      edits: without(get().edits, itemId),
      keys: without(get().keys, itemId),
    });
  },

  setEdits: (itemId, lines) => {
    const edits = without(get().edits, itemId);
    set({ edits: lines ? { ...edits, [itemId]: lines } : edits });
  },

  setKey: async (song, key) => {
    const { itemId } = song;
    const wanted = (): number | undefined => get().keys[itemId];
    const show = (shown: number) => set({ keys: { ...get().keys, [itemId]: shown } });
    let saved = keyOf(song)(get());
    show(key);
    // Whoever saves the one before goes on with this one: two at once could end up the other way round.
    if (saving.has(itemId)) return;
    saving.add(itemId);
    try {
      for (let next = wanted(); next !== undefined && next !== saved; next = wanted()) {
        try {
          await api.karaokeSetKey(itemId, next);
          saved = next;
        } catch (e) {
          if (wanted() !== next) continue;
          show(saved);
          throw e;
        }
      }
    } finally {
      saving.delete(itemId);
    }
  },

  apply: (run) => {
    const { itemId } = run;
    const prev = get().byItem[itemId];
    if (run.stage === "done" || run.stage === "canceled") {
      // An old one says nothing about the one that took its place.
      if (prev?.runId === run.runId) {
        set({ byItem: without(get().byItem, itemId), asked: without(get().asked, itemId) });
      }
      // Its lines are others now.
      if (run.stage === "done") get().setEdits(itemId, null);
    } else {
      set({ byItem: { ...get().byItem, [itemId]: run } });
    }
    goOn(run);
    listeners.forEach((fn) => fn(run, prev?.runId === run.runId ? prev : undefined));
  },

  load: async () => {
    try {
      const runs = await api.karaokePreps();
      set({ byItem: Object.fromEntries(runs.map((run) => [run.itemId, run])) });
    } catch (e) {
      console.error("ymd: could not read the songs being prepared", toCommandError(e).detail);
    }
  },
}));

export async function connectKaraoke(): Promise<() => void> {
  const offs = await settleListeners([
    events.onKaraokePrep((run) => useKaraoke.getState().apply(run)),
    events.onKaraokeSongs(() => void useKaraoke.getState().loadSongs()),
  ]);
  await Promise.all([useKaraoke.getState().load(), useKaraoke.getState().loadSongs()]);
  return () => offs.forEach((off) => off());
}

export function resetKaraokeStore() {
  listeners.clear();
  agreed.clear();
  saving.clear();
  reads++;
  useKaraoke.setState({
    songs: null,
    songsError: null,
    album: null,
    byItem: {},
    waiting: {},
    asked: {},
    edits: {},
    keys: {},
    volume: { music: 0.8, voice: 0.2 },
  });
}

/** Somebody has to look at its lyrics before singing it: ymd wrote them, or put a text in time. */
export const toReview = (song: Pick<KaraokeSong, "source" | "reviewed">) =>
  (song.source === "pasted" || song.source === "draft") && !song.reviewed;

const isAtWork = (run: KaraokePrep | undefined) => !!run && run.stage !== "error";

/** Whether a song is being prepared, or waits its turn: the files of its add-ons can't change. */
export const isPreparing = (byItem: Record<number, KaraokePrep>) =>
  Object.values(byItem).some(isAtWork);
