// The names of the formats that only the bot of Telegram asks for.
import type { TFunction } from "i18next";
import { expect, it } from "vitest";
import { historyPresetName } from "../labels";

it.each([
  ["mp3-320", "MP3 320", "presets.builtin.mp3-320"],
  ["other-mp3-320", "MP3 320", "presets.builtin.mp3-320"],
  ["other-custom-1", "Para el carro", "Para el carro"],
  ["fit-480", "MP4 480p", "MP4 480p"],
  [null, "MP3", "MP3"],
])("a row of the catalog names the format of %s", (presetId, presetName, shown) => {
  const t = ((key: string) => key) as TFunction;
  const url = "https://example.com/";
  expect(historyPresetName(t, { url, presetId, presetName })).toBe(shown);
});

it("a file without a link has the format of nobody", () => {
  const t = ((key: string) => key) as TFunction;
  const own = { url: null, presetId: null, presetName: "" };
  expect(historyPresetName(t, own)).toBe("catalog.own");
});
