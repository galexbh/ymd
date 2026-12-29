import { useState } from "react";
import { api, toCommandError } from "../../ipc/commands";
import type { ErrorCode, KaraokeFound } from "../../ipc/types";
import { songName } from "./songName";

/** Looking for the lyrics of a song in LRCLIB. Nothing is sent until `search`. */
export function useFinder(item: { id: number; title: string }) {
  const [words, setWords] = useState(() => songName(item.title));
  const [found, setFound] = useState<KaraokeFound[] | null>(null);
  const [failed, setFailed] = useState<ErrorCode | null>(null);
  const [searching, setSearching] = useState(false);
  const [chosen, setChosen] = useState<number | null>(null);

  const search = async () => {
    setSearching(true);
    setFailed(null);
    try {
      const all = await api.karaokeFind(item.id, words);
      setFound(all);
      // One that lasts something else can be another version: only a person can tell.
      setChosen(all[0]?.likely ? all[0].id : null);
    } catch (e) {
      setFound(null);
      setChosen(null);
      setFailed(toCommandError(e).code);
    }
    setSearching(false);
  };
  return { words, setWords, found, failed, searching, search, chosen, setChosen };
}

export type Finder = ReturnType<typeof useFinder>;
