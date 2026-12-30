// Who can act on the stage of karaoke: the two that come with ymd, those that were downloaded, and
// the one of a folder that is being tried. The stage asks for them when somebody is going to sing,
// and the gallery is asked for only when somebody wants to see it. The drawing of each one is read
// once, the first time that it is seen.
import { create } from "zustand";
import amate from "../assets/stage/amate.json";
import amatePicture from "../assets/stage/amate.webp";
import kiri from "../assets/stage/kiri.json";
import kiriPicture from "../assets/stage/kiri.webp";
import { api, toCommandError } from "../ipc/commands";
import {
  TRIED,
  type CharacterData,
  type CharacterTrial,
  type CommandError,
  type GalleryCharacter,
  type GalleryState,
  type KaraokeCharacter,
} from "../ipc/types";

/** Somebody who can act, wherever they come from. */
export interface Performer {
  id: string;
  version: number;
  data: CharacterData;
  /** the address of its drawing, once it is here */
  drawing: () => Promise<string>;
}

const included = (id: string, data: CharacterData, picture: string): Performer => ({
  id,
  version: 0,
  data,
  drawing: () => Promise.resolve(picture),
});

/** They come with ymd: they are always there, and need no internet. */
export const INCLUDED: Performer[] = [
  included("kiri", kiri, kiriPicture),
  included("amate", amate, amatePicture),
];

interface CharactersState {
  /** downloaded, and the one that is being tried; null until they are read */
  mine: KaraokeCharacter[] | null;
  mineError: CommandError | null;
  /** the ones of `mine` whose drawing can't be read */
  damaged: string[];
  /** Everybody who can act: a character is the same object until it changes. */
  performers: Performer[];
  /** null until somebody wants to see it */
  gallery: GalleryCharacter[] | null;
  galleryError: CommandError | null;
  looking: boolean;
  /** the ones that are being downloaded */
  getting: string[];
  /** the folder that is being tried */
  trial: CharacterTrial | null;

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

/** The drawings that are in memory, by character. */
const drawings = new Map<string, Promise<string>>();

function drawingOf(id: string): Promise<string> {
  const known = drawings.get(id);
  if (known) return known;
  const drawing = api
    .karaokeCharacterSheet(id)
    .then((bytes) => URL.createObjectURL(new Blob([bytes], { type: "image/png" })));
  drawings.set(id, drawing);
  drawing.catch(() => {
    // It was changed on the disk, for example: whoever had it acts as one of ymd.
    if (drawings.get(id) !== drawing) return;
    drawings.delete(id);
    const { mine, damaged } = useCharacters.getState();
    settle(mine, [...damaged, id]);
  });
  return drawing;
}

/** Its drawing is another one, or nobody can choose it. */
function forgetDrawing(id: string): void {
  const drawing = drawings.get(id);
  drawings.delete(id);
  drawing?.then(URL.revokeObjectURL, () => {});
}

function performerOf({ id, version, data }: KaraokeCharacter, before: Performer[]): Performer {
  const same = before.find((one) => one.id === id && one.version === version);
  // The one of the folder changes without another version.
  return same && id !== TRIED ? same : { id, version, data, drawing: () => drawingOf(id) };
}

function settle(mine: KaraokeCharacter[] | null, damaged: string[]): void {
  const { performers: before } = useCharacters.getState();
  const whole = (mine ?? []).filter((one) => !damaged.includes(one.id));
  const performers = [...INCLUDED, ...whole.map((one) => performerOf(one, before))];
  useCharacters.setState({ mine, damaged, performers });
}

/** Only the last answer counts. */
let reads = 0;
let looks = 0;
let reading: Promise<void> | null = null;

const EMPTY = {
  mine: null,
  mineError: null,
  damaged: [],
  performers: INCLUDED,
  gallery: null,
  galleryError: null,
  looking: false,
  getting: [],
  trial: null,
};

export const useCharacters = create<CharactersState>((set, get) => {
  const read = async () => {
    const at = ++reads;
    try {
      const mine = await api.karaokeCharacters();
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
      gallery:
        get().gallery?.map((one) => (one.character.id === id ? { ...one, state } : one)) ?? null,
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
        const gallery = await api.karaokeGallery();
        if (at !== looks) return;
        set({ gallery, looking: false });
        // Some of the ones that are here may have left it.
        await read();
      } catch (e) {
        if (at === looks) set({ galleryError: toCommandError(e), looking: false });
      }
    },

    get: async (id) => {
      if (get().getting.includes(id)) return;
      set({ getting: [...get().getting, id] });
      try {
        const got = await api.karaokeCharacterGet(id);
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
      await api.karaokeCharacterRemove(id);
      reads++;
      settle(
        get().mine?.filter((one) => one.id !== id) ?? null,
        get().damaged.filter((one) => one !== id),
      );
      forgetDrawing(id);
      mark(id, "new");
    },

    tryOut: async (again) => {
      const trial = await api.karaokeCharacterTry(again);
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

export function resetCharactersStore() {
  reads++;
  looks++;
  reading = null;
  for (const id of [...drawings.keys()]) forgetDrawing(id);
  useCharacters.setState(EMPTY);
}
