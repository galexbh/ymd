import { describe, expect, it } from "vitest";
import { songName } from "../songName";

describe("songName", () => {
  it.each([
    ["Martes de Lluvia - Paraguas", "Martes de Lluvia - Paraguas"],
    ["Dos Manos - Grulla (video oficial)", "Dos Manos - Grulla"],
    ["Dos Manos - Grulla [Official Music Video] (4K)", "Dos Manos - Grulla"],
    ["Dos Manos - Grulla Official Lyric Video HD", "Dos Manos - Grulla"],
    ["Dos Manos - Grulla | Video Oficial", "Dos Manos - Grulla"],
    ["Dos Manos ft. Lado B - Grulla", "Dos Manos - Grulla"],
    ["Dos Manos - Grulla feat. Lado B", "Dos Manos - Grulla"],
    ["Dos Manos - Grulla (Letra/Lyrics)", "Dos Manos - Grulla"],
    ["Grulla - Letra", "Grulla"],
    ["【MV】折り鶴 - 二つの手", "折り鶴 - 二つの手"],
  ])("%s", (title, name) => expect(songName(title)).toBe(name));

  it("leaves alone what only looks like it", () => {
    // Words of the song, and one that would be left without a name.
    for (const title of ["Video Killed Nobody", "La letra pequeña", "Left Feature", "(Intro)"]) {
      expect(songName(title)).toBe(title);
    }
  });
});
