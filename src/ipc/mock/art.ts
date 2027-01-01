// The drawings that come with Karaoke, for the fake backend: ymd gets them from `ymd-karaoke`, whose
// `assets/art` has the same files. Only what runs in the browser carries them, and never the app.
import type { IncludedArt } from "../types";

const files = import.meta.glob<string>("./art/*.webp", { query: "?inline", import: "default" });
const loaded = new Map<string, Promise<string>>();

function load(path: string): Promise<string> {
  const file = loaded.get(path) ?? files[path]();
  loaded.set(path, file);
  return file;
}

/** One of them, as an address with all of it inside. It is loaded when somebody asks for it. */
export const artOf = (art: IncludedArt): Promise<string> => load(`./art/${art}.webp`);

/** Loads all of them, for a test where time only goes when it is told to. */
export const loadArt = (): Promise<unknown> => Promise.all(Object.keys(files).map(load));
