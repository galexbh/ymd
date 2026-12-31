// The name of an album, as `history/albums.rs` keeps it.

/** Characters of a name: `NAME_CHARS` in Rust. */
export const ALBUM_NAME_CHARS = 60;

/**
 * One short line, with nothing in it that cannot be seen: whoever named a playlist does not decide
 * how the window looks. Null if there is nothing to read.
 */
export function cleanAlbumName(text: string): string | null {
  const seen = text.replace(/\p{Cc}/gu, " ").replace(/(?![\u200c\u200d])\p{Cf}/gu, "");
  // Those two join letters: alone they are no word.
  const words = seen.split(/\s+/).filter((word) => /[^\u200c\u200d]/.test(word));
  return [...words.join(" ")].slice(0, ALBUM_NAME_CHARS).join("").trimEnd() || null;
}

/** The album that has this name: capital letters do not make another one. */
export function albumNamed<A extends { name: string }>(albums: readonly A[], name: string) {
  return albums.find((a) => a.name.toLowerCase() === name.toLowerCase());
}
