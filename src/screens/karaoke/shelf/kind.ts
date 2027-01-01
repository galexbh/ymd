// The window to choose a character and the one to choose a stage are the same one. This is what each of
// them puts in it: its words, how its drawings look, and how the one of a folder is tried.
import type { ComponentType } from "react";
import type { TFunction } from "i18next";
import type { GalleryState } from "../../../ipc/types";
import type { Shelf, Tried } from "../../../store/shelf";

export interface PictureProps {
  id: string;
  /** the one on this computer, or the small one of the gallery */
  from?: "here" | "gallery";
  chosen: boolean;
  /** somebody looks at it */
  looked: boolean;
  /** it is alone in the view */
  large?: boolean;
}

export interface Kind {
  /** the part of the texts that is of its own */
  name: "characters" | "venues";
  use: { <A>(select: (st: Shelf) => A): A; getState: () => Shelf };
  /** the ones that come with Karaoke */
  included: { id: string; name: (t: TFunction) => string }[];
  template: () => Promise<string | null>;
  send: () => Promise<void>;
  report: (id: string) => Promise<void>;
  Picture: ComponentType<PictureProps>;
  /** The one of the folder sings, or somebody sings on it. */
  Trying: ComponentType<{ still: boolean }>;
  /** what has to be fixed, and in which piece */
  fault: (t: TFunction, trial: Tried) => { title: string; body: string };
  /** where the cards go, a picture alone with its facts, and the place of a picture */
  look: { grid: string; one: string; empty: string };
}

/** Where one of them is. One whose drawing can't be read has to be downloaded again. */
export const useWhere = (kind: Kind, id: string): GalleryState =>
  kind.use((st) => {
    if (st.damaged.includes(id)) return "new";
    return st.gallery?.find(({ one }) => one.id === id)?.state ?? "here";
  });
