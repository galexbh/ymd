// Who can act on the stage of karaoke: the two that come with ymd, those that were downloaded, and
// the one of a folder that is being tried. How they are kept is in `shelf.ts`.
import amate from "../assets/stage/amate.json";
import amatePicture from "../assets/stage/amate.webp";
import kiri from "../assets/stage/kiri.json";
import kiriPicture from "../assets/stage/kiri.webp";
import { api } from "../ipc/commands";
import type { CharacterData, KaraokeCharacter } from "../ipc/types";
import { makeShelf, type Offered, type Tried } from "./shelf";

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

/** One of the gallery, with a small picture of it. */
type Small = Offered<KaraokeCharacter> & { small: string };

const shelf = makeShelf<KaraokeCharacter, Small, Tried<KaraokeCharacter>, string, Performer>({
  included: INCLUDED,
  ask: {
    mine: api.karaokeCharacters,
    gallery: async () =>
      (await api.karaokeGallery()).map(({ character: one, ...rest }) => ({ one, ...rest })),
    get: api.karaokeCharacterGet,
    remove: api.karaokeCharacterRemove,
    tryOut: async (again) => {
      const trial = await api.karaokeCharacterTry(again);
      if (!trial) return null;
      const { character: one, ...rest } = trial;
      return { one, ...rest };
    },
  },
  read: async ({ id }) =>
    URL.createObjectURL(new Blob([await api.karaokeCharacterSheet(id)], { type: "image/png" })),
  free: (address) => URL.revokeObjectURL(address),
  make: ({ id, version, data }, drawing) => ({ id, version, data, drawing }),
});

export const useCharacters = shelf.store;
export const resetCharactersStore = shelf.reset;
