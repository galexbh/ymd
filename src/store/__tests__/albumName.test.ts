import { describe, expect, it } from "vitest";
import { ALBUM_NAME_CHARS, albumNamed, cleanAlbumName } from "../albumName";

// The same cases as `history/albums/tests.rs`.
describe("the name of an album", () => {
  it.each([
    ["  Para \t cantar\n", "Para cantar"],
    ["Mix\u202e\u0000\r\n de\u2028\ufeff <b>Ana</b>\u001b[31m", "Mix de <b>Ana</b> [31m"],
    ["..\\..\\x --exec", "..\\..\\x --exec"],
    ["ñ".repeat(ALBUM_NAME_CHARS + 1), "ñ".repeat(ALBUM_NAME_CHARS)],
    // One of these is two units of a text, and it is not cut in half.
    ["🎵".repeat(ALBUM_NAME_CHARS + 1), "🎵".repeat(ALBUM_NAME_CHARS)],
    [`${"a".repeat(ALBUM_NAME_CHARS - 1)} b`, "a".repeat(ALBUM_NAME_CHARS - 1)],
    ["می\u200cخواهم", "می\u200cخواهم"],
    ["👩\u200d🍳 Cocina", "👩\u200d🍳 Cocina"],
  ])("is one short line: %j", (text, name) => {
    expect(cleanAlbumName(text)).toBe(name);
    // Rust cleans it again, and it has to be the one that the window said.
    expect(cleanAlbumName(name)).toBe(name);
  });

  it.each(["", " \n\t", "\u200b\u202e", "\u200d", "\u200c \u200d"])(
    "has something to read: %j",
    (text) => expect(cleanAlbumName(text)).toBeNull(),
  );

  it("is the same one with other capital letters", () => {
    const albums = [{ name: "Canción" }, { name: "Familia" }];
    expect(albumNamed(albums, "CANCIÓN")).toBe(albums[0]);
    expect(albumNamed(albums, "Cancion")).toBeUndefined();
  });
});
