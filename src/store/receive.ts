// The counter: the link being handed over, its probe, the playlist selection and the
// one-off options. Video passwords and 2FA codes live here only until the job is filed.
import { create } from "zustand";
import { api, toCommandError } from "../ipc/commands";
import type {
  AlbumChoice,
  CommandError,
  EnqueueRequest,
  HistoryItem,
  MediaKind,
  OwnedItem,
  ProbeResult,
} from "../ipc/types";
import { validateClip, type ClipCheck } from "../screens/receive/clip";

export type ProbeStatus = "idle" | "loading" | "ready" | "error";

/** Several links pasted at once, waiting to be filed together. */
export interface Batch {
  links: string[];
  invalid: string[];
  /** valid links past the batch cap, left out */
  overflow: number;
}

interface ReceiveState {
  url: string;
  kind: MediaKind;
  /** preset chosen per kind */
  presetByKind: Partial<Record<MediaKind, string>>;
  status: ProbeStatus;
  probe: ProbeResult | null;
  probeError: CommandError | null;
  /** catalog entries, of both kinds, that already hold what was probed */
  owned: OwnedItem[];
  /** selected 1-based playlist indexes; at first, the entries not in the catalog */
  selected: number[];
  /** the selection was changed by hand: switching video/audio leaves it alone */
  picked: boolean;
  /** anchor for shift-click ranges */
  anchor: number | null;
  videoPassword: string;
  twofactor: string;
  /** «Tramo» fields as typed (clock times); both empty = the whole video */
  clipStart: string;
  clipEnd: string;
  /** where this link goes; the next one begins without an album */
  album: AlbumChoice | null;
  enqueueing: boolean;
  enqueueError: CommandError | null;
  /** the multi-link panel; null when the counter holds a single link */
  batch: Batch | null;
  /** batch option: playlist links file every entry instead of only the linked video */
  wholePlaylists: boolean;
  setUrl: (url: string) => void;
  setKind: (kind: MediaKind) => void;
  setPreset: (kind: MediaKind, id: string) => void;
  runProbe: (url?: string) => Promise<ProbeResult | null>;
  toggle: (index: number, on: boolean, extend?: boolean) => void;
  selectAll: () => void;
  selectNone: () => void;
  selectMissing: () => void;
  selectRange: (from: number, to: number) => void;
  setSecret: (field: "videoPassword" | "twofactor", value: string) => void;
  setClip: (field: "clipStart" | "clipEnd", value: string) => void;
  setAlbum: (album: AlbumChoice | null) => void;
  reset: () => void;
  /** build the request for the current card; null when nothing is ready */
  request: (presetId: string, outputDir: string | null) => EnqueueRequest | null;
  setEnqueueing: (on: boolean, error?: CommandError | null) => void;
  /** open the multi-link panel, clearing whatever the counter held */
  openBatch: (batch: Batch) => void;
  setWholePlaylists: (on: boolean) => void;
  /** the requests for every link of the batch; empty when there is no batch */
  batchRequests: (presetId: string, outputDir: string | null) => EnqueueRequest[];
}

let probeToken = 0;

const blank = {
  url: "",
  status: "idle" as ProbeStatus,
  probe: null,
  probeError: null,
  owned: [] as OwnedItem[],
  selected: [] as number[],
  picked: false,
  anchor: null,
  videoPassword: "",
  twofactor: "",
  clipStart: "",
  clipEnd: "",
  album: null as AlbumChoice | null,
  enqueueing: false,
  enqueueError: null,
  batch: null as Batch | null,
  wholePlaylists: false,
};

export const looksLikeUrl = (s: string) => /^https?:\/\/\S+\.\S+/i.test(s.trim());

/** What the catalog already holds of a link. Not knowing never stops a download. */
async function findOwned(probe: ProbeResult): Promise<OwnedItem[]> {
  const videos = probe.kind === "playlist" ? probe.entries : [probe];
  const refs = videos.flatMap(({ id, site }) => (id ? [{ id, site }] : []));
  if (refs.length === 0) return [];
  try {
    return await api.historyOwned(refs);
  } catch (e) {
    console.error("ymd: could not check the catalog", e);
    return [];
  }
}

/** The catalog entry of each video, for one kind: an MP3 is not the video. */
export function ownedByVideo(owned: OwnedItem[], kind: MediaKind): Map<string, HistoryItem> {
  return new Map(owned.filter((o) => o.item.kind === kind).map((o) => [o.videoId, o.item]));
}

/** The probed video's catalog entry for the chosen kind; null for a playlist. */
export function ownedVideo(st: Pick<ReceiveState, "probe" | "owned" | "kind">): HistoryItem | null {
  if (st.probe?.kind !== "video" || !st.probe.id) return null;
  return ownedByVideo(st.owned, st.kind).get(st.probe.id) ?? null;
}

/** Indexes of the playlist entries that are not in the catalog. */
function missingEntries(st: Pick<ReceiveState, "probe" | "owned" | "kind">): number[] {
  const have = ownedByVideo(st.owned, st.kind);
  const entries = st.probe?.entries ?? [];
  return entries.filter((e) => !e.id || !have.has(e.id)).map((e) => e.index);
}

export const useReceive = create<ReceiveState>((set, get) => ({
  ...blank,
  kind: "video",
  presetByKind: {},

  setUrl: (url) => {
    const changed = url.trim() !== (get().probe?.url ?? get().url).trim();
    set({ url, enqueueError: null });
    if (changed && get().status !== "idle") {
      probeToken++;
      set({
        status: "idle",
        probe: null,
        probeError: null,
        owned: [],
        selected: [],
        picked: false,
        anchor: null,
        album: null,
      });
    }
  },

  setKind: (kind) => {
    const { probe, owned, picked, selected } = get();
    set({ kind, selected: picked ? selected : missingEntries({ probe, owned, kind }) });
  },
  setPreset: (kind, id) => set({ presetByKind: { ...get().presetByKind, [kind]: id } }),

  runProbe: async (input) => {
    const url = (input ?? get().url).trim();
    if (!url) return null;
    const token = ++probeToken;
    // a single link being checked takes over from a pending batch
    set({
      url,
      status: "loading",
      probe: null,
      probeError: null,
      owned: [],
      selected: [],
      picked: false,
      anchor: null,
      batch: null,
      clipStart: "",
      clipEnd: "",
      album: null,
    });
    try {
      const probe = await api.probe(url);
      const owned = await findOwned(probe);
      if (token !== probeToken) return null;
      set({
        status: "ready",
        probe,
        owned,
        selected: missingEntries({ probe, owned, kind: get().kind }),
      });
      return probe;
    } catch (e) {
      if (token !== probeToken) return null;
      set({ status: "error", probeError: toCommandError(e) });
      return null;
    }
  },

  toggle: (index, on, extend) => {
    const { selected, anchor } = get();
    if (extend && anchor !== null) {
      const [a, b] = anchor < index ? [anchor, index] : [index, anchor];
      const range = new Set(selected);
      for (let i = a; i <= b; i++) {
        if (on) range.add(i);
        else range.delete(i);
      }
      set({ selected: [...range].sort((x, y) => x - y), anchor: index, picked: true });
      return;
    }
    const next = on ? [...new Set([...selected, index])] : selected.filter((i) => i !== index);
    set({ selected: next.sort((x, y) => x - y), anchor: index, picked: true });
  },

  selectAll: () => set({ selected: get().probe?.entries.map((e) => e.index) ?? [], picked: true }),
  selectNone: () => set({ selected: [], anchor: null, picked: true }),
  selectMissing: () => set({ selected: missingEntries(get()), anchor: null, picked: false }),
  selectRange: (from, to) => {
    const entries = get().probe?.entries ?? [];
    const [a, b] = from <= to ? [from, to] : [to, from];
    set({
      selected: entries.map((e) => e.index).filter((i) => i >= a && i <= b),
      picked: true,
    });
  },

  setSecret: (field, value) => set({ [field]: value } as Pick<ReceiveState, typeof field>),
  setClip: (field, value) =>
    set({ [field]: value, enqueueError: null } as Pick<
      ReceiveState,
      typeof field | "enqueueError"
    >),

  setAlbum: (album) => set({ album, enqueueError: null }),

  reset: () => {
    probeToken++;
    set({ ...blank });
  },

  request: (presetId, outputDir) => {
    const { probe, selected, videoPassword, twofactor, album } = get();
    if (!probe) return null;
    let playlistItems: number[] | null = null;
    if (probe.kind === "playlist") {
      if (selected.length === 0) return null;
      playlistItems = selected.length === probe.entries.length ? [] : [...selected];
    }
    const range = clipCheck(get());
    if (range.error) return null;
    return {
      url: probe.url,
      presetId,
      playlistItems,
      outputDir,
      videoPassword: videoPassword || null,
      twofactor: twofactor || null,
      title: probe.title,
      thumbnail: probe.thumbnail,
      clip: range.clip,
      album,
    };
  },

  setEnqueueing: (on, error = null) => set({ enqueueing: on, enqueueError: error }),

  openBatch: (batch) => {
    probeToken++;
    set({ ...blank, batch });
  },

  setWholePlaylists: (on) => set({ wholePlaylists: on }),

  batchRequests: (presetId, outputDir) => {
    const { batch, wholePlaylists } = get();
    if (!batch) return [];
    // no probe per link: titles and thumbnails arrive with the job's metadata
    return batch.links.map((url) => ({
      url,
      presetId,
      playlistItems: wholePlaylists ? [] : null,
      outputDir,
      videoPassword: null,
      twofactor: null,
      title: null,
      thumbnail: null,
      clip: null,
      album: null,
    }));
  },
}));

export function resetReceiveStore() {
  probeToken++;
  useReceive.setState({ ...blank, kind: "video", presetByKind: {} });
}

/** Whether the card offers «Tramo»: a single video whose duration is known. */
export function clipAvailable(probe: ProbeResult | null): boolean {
  return probe?.kind === "video" && probe.duration !== null && probe.duration > 0;
}

/** The «Tramo» fields checked against the probed video; no range when it is not offered. */
export function clipCheck(st: Pick<ReceiveState, "probe" | "clipStart" | "clipEnd">): ClipCheck {
  if (!clipAvailable(st.probe)) return { clip: null, error: null, field: null };
  return validateClip(st.clipStart, st.clipEnd, st.probe!.duration);
}

/** Total seconds of the selected playlist entries. */
export function selectedDuration(probe: ProbeResult | null, selected: number[]): number {
  if (!probe) return 0;
  const set = new Set(selected);
  return probe.entries.reduce((s, e) => s + (set.has(e.index) ? (e.duration ?? 0) : 0), 0);
}
